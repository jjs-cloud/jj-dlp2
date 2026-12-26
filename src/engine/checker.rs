//! Per-site checker: runs yt-dlp for all of a site's URLs and detects live streams.

use super::{broadcast, diagnose, exepath, hide_window, logfile, plugins, template, Internal};
use crate::api::{now_secs, CheckGroup, CheckOutput, CheckPriority, Quality, Site, StreamChecker, StreamerId};
use serde_json::Value;
use std::process::{Output, Stdio};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::Command;
use tokio::sync::{mpsc::UnboundedSender, watch};
use tokio::task::JoinHandle;

/// Longest a checker process may go without output before it is stopped.
pub const STALL_TIMEOUT: Duration = Duration::from_secs(120);
const GALLERY_TIMEOUT: Duration = Duration::from_secs(120);

/// Everything a worker needs for one check cycle.
#[derive(Debug, Clone, PartialEq)]
pub struct SiteSnapshot {
    pub site: Site,
    pub urls: Vec<String>,
    /// The priority of the priority check group whose streamers this worker checks together.
    pub priority: CheckPriority,
    /// True for the site's live lane, which checks live streamers at the live interval.
    pub live: bool,
}

impl SiteSnapshot {
    /// Seconds between this worker's checks.
    pub fn interval_secs(&self) -> u64 {
        match self.site.live_interval() {
            Some(secs) if self.live => secs,
            _ => self.site.interval_for(self.priority),
        }
    }

    /// The slot this worker's checks report under.
    pub fn slot(&self) -> Slot {
        if self.live { Slot::Live } else { Slot::Group(self.priority) }
    }
}

/// Which check a progress report belongs to: a priority check group, the live lane or a one-streamer quick check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Slot {
    Group(CheckPriority),
    Live,
    Quick,
}

/// A live stream reported by the checker.
#[derive(Debug, Clone)]
pub struct LiveEntry {
    pub candidates: Vec<String>,
    pub webpage_url: String,
    /// Resolution and frame rate of the format yt-dlp would record; `None` when the output has none.
    pub quality: Option<Quality>,
}

impl LiveEntry {
    pub fn matches(&self, streamer_url: &str) -> bool {
        let want = norm_url(streamer_url);
        self.candidates.iter().any(|c| !c.is_empty() && norm_url(c) == want)
    }
}

#[derive(Debug, Clone)]
pub struct CheckReport {
    pub entries: Vec<LiveEntry>,
    pub problem: Option<diagnose::Problem>,
    /// Each unexpected ERROR line on its own; empty when the run failed without one.
    pub errors: Vec<diagnose::Problem>,
    /// Set when the checker was stopped for going quiet before every streamer was checked.
    pub stall: Option<Stall>,
    /// Whether the TikTok live plugin announced itself, for a site that expects it.
    pub plugin: plugins::Seen,
}

/// A checker run stopped for going quiet.
#[derive(Debug, Clone)]
pub struct Stall {
    /// The streamer URL the checker was on when it stopped.
    pub url: String,
    /// The streamer URLs without a result, including `url`.
    pub unchecked: Vec<String>,
}

pub struct SiteWorker {
    pub tx: watch::Sender<SiteSnapshot>,
    pub handle: JoinHandle<()>,
}

pub fn spawn_worker(snap: SiteSnapshot, internal: UnboundedSender<Internal>, start: crate::delay::Start) -> SiteWorker {
    // The live lane never checks at once: its streamers were just checked when they were found live.
    let first_wait = if snap.live { Some(Duration::from_secs(snap.interval_secs())) } else { start.wait(snap.interval_secs()) };
    let (tx, rx) = watch::channel(snap);
    let handle = tokio::spawn(worker_loop(rx, internal, first_wait));
    SiteWorker { tx, handle }
}

/// Runs one check for a single streamer's URL and reports it as a quick `StreamerCheckResult`.
pub fn spawn_quick_check(snap: SiteSnapshot, streamer_id: StreamerId, internal: UnboundedSender<Internal>) {
    tokio::spawn(async move {
        let started = now_secs();
        let result = run_check(&snap, Slot::Quick, &internal).await;
        let msg = Internal::StreamerCheckResult { site_id: snap.site.id, streamer_id, started, at: now_secs(), result };
        let _ = internal.send(msg);
    });
}

async fn worker_loop(mut rx: watch::Receiver<SiteSnapshot>, internal: UnboundedSender<Internal>, first_wait: Option<Duration>) {
    // Waits out the first-check wait; the loop then uses the latest snapshot.
    if let Some(wait) = first_wait {
        tokio::time::sleep(wait).await;
    }
    loop {
        let snap = rx.borrow_and_update().clone();
        if !snap.urls.is_empty() && !snap.site.paused {
            // One check per website runs at a time; the snapshot is read again once the turn comes.
            let turn = crate::checkqueue::acquire(&snap.site.queue_key(), snap.priority, snap.interval_secs(), group_of(&snap).to_string(), waiting_notice(&internal, &snap)).await;
            let snap = rx.borrow_and_update().clone();
            if !snap.urls.is_empty() && !snap.site.paused {
                let started = now_secs();
                let result = run_check(&snap, snap.slot(), &internal).await;
                let (site_id, at) = (snap.site.id, now_secs());
                let msg = Internal::CheckResult { site_id, slot: snap.slot(), urls: snap.urls.clone(), started, at, result };
                if internal.send(msg).is_err() {
                    return;
                }
            }
            drop(turn);
        }
        // The interval starts once the checker process has exited.
        let wait = Duration::from_secs(snap.interval_secs());
        tokio::select! {
            _ = tokio::time::sleep(wait) => {}
            changed = rx.changed() => if changed.is_err() { return; }
        }
    }
}

/// The priority check group (or live lane) a worker's snapshot stands for.
fn group_of(snap: &SiteSnapshot) -> CheckGroup {
    if snap.live { CheckGroup::live(&snap.site.name) } else { CheckGroup::priority(&snap.site.name, snap.priority) }
}

/// Reports to the engine which group has the website's turn while the worker waits for it.
fn waiting_notice(internal: &UnboundedSender<Internal>, snap: &SiteSnapshot) -> impl Fn(Option<String>) + Send + Sync + 'static {
    let (internal, site_id, slot) = (internal.clone(), snap.site.id, snap.slot());
    move |holder| {
        let _ = internal.send(Internal::Waiting { site_id, slot, holder });
    }
}

async fn run_check(snap: &SiteSnapshot, slot: Slot, internal: &UnboundedSender<Internal>) -> Result<CheckReport, String> {
    if snap.site.tools.stream_checker == StreamChecker::GalleryDl {
        return run_gallery_check(snap, slot, internal).await;
    }
    let Some(kind) = CheckOutput::detect(snap.site.checker_or_default()) else {
        return Ok(CheckReport { entries: Vec::new(), problem: Some(diagnose::missing_output_flag()), errors: Vec::new(), stall: None, plugin: plugins::Seen::Unknown });
    };
    let run = exec_ytdlp(snap, slot, &snap.urls, &snap.urls, kind, internal).await?;
    let report = report_of(run.entries, &run.stderr, run.success, run.code, run.stall);
    let plugin = live_plugin_seen(&snap.site, &run.stderr, &report);
    Ok(CheckReport { plugin, ..report })
}

/// Whether the TikTok live plugin ran in a finished check; unknown when the check cannot tell.
fn live_plugin_seen(site: &Site, stderr: &[String], report: &CheckReport) -> plugins::Seen {
    if !plugins::live_expected(site) {
        return plugins::Seen::Unknown;
    }
    match plugins::seen_version(stderr, plugins::Plugin::TiktokLive) {
        Some(v) => plugins::Seen::Loaded(v),
        None if report.problem.is_none() && report.stall.is_none() => plugins::judge(None),
        None => plugins::Seen::Unknown,
    }
}

/// The Rates row of a livestream check made by `tool`.
fn live_key(snap: &SiteSnapshot, slot: Slot, tool: crate::engine::rates::Tool) -> crate::engine::rates::Key {
    let check = if slot == Slot::Quick { crate::engine::rates::Check::Quick } else { crate::engine::rates::Check::Normal };
    crate::engine::rates::Key { area: crate::engine::rates::Area::Live, site_id: snap.site.id, check, tool }
}

/// What one yt-dlp checker process reported.
struct YtdlpRun {
    entries: Vec<LiveEntry>,
    stderr: Vec<String>,
    /// Ids of the X broadcasts the output reports as over.
    finished: Vec<String>,
    /// True when the process exited cleanly or was stopped after going quiet.
    success: bool,
    code: Option<i32>,
    stall: Option<Stall>,
}

/// The report for a finished checker run.
fn report_of(entries: Vec<LiveEntry>, stderr: &[String], success: bool, code: Option<i32>, stall: Option<Stall>) -> CheckReport {
    let problem = diagnose::check_problem(stderr, success, code, !entries.is_empty());
    let errors = diagnose::error_problems(stderr);
    CheckReport { entries, problem, errors, stall, plugin: plugins::Seen::Unknown }
}

/// The checker log of a site.
fn checker_log(site: &Site) -> logfile::CmdLog {
    logfile::CmdLog::new(site.log_checker_stdout, site.log_checker_stderr, |k| logfile::checker_path(&site.name, k))
}

/// Tells the engine which streamer URL a check is on now; `None` when it is between steps.
fn report_progress(internal: &UnboundedSender<Internal>, snap: &SiteSnapshot, slot: Slot, url: Option<&str>) {
    let _ = internal.send(Internal::CheckProgress { site_id: snap.site.id, slot, url: url.map(str::to_string) });
}

/// Follows a yt-dlp run through its URLs, which it checks one at a time in order.
struct Sweep {
    urls: Vec<String>,
    /// The streamer URL to report for each entry of `urls`.
    shown: Vec<String>,
    done: Vec<bool>,
}

impl Sweep {
    fn new(urls: &[String], shown: &[String]) -> Self {
        Sweep { urls: urls.to_vec(), shown: shown.to_vec(), done: vec![false; urls.len()] }
    }

    /// Index of the URL being checked: the first one without a result yet.
    fn current(&self) -> Option<usize> {
        self.done.iter().position(|d| !d)
    }

    /// The streamer URL being checked now.
    fn owner(&self) -> Option<&str> {
        self.current().map(|i| self.shown[i].as_str())
    }

    /// The streamer URLs without a result yet.
    fn unchecked(&self) -> Vec<String> {
        self.shown.iter().zip(&self.done).filter(|(_, done)| !**done).map(|(url, _)| url.clone()).collect()
    }

    /// Marks the URL that one output line is the result for; stderr lines are errors, stdout lines are results.
    fn feed(&mut self, kind: CheckOutput, stderr: bool, line: &str) {
        let hit = if stderr { self.error_target(line) } else { self.stdout_target(kind, line) };
        if let Some(i) = hit {
            self.done[i] = true;
        }
    }

    fn pending(&self, mut matches: impl FnMut(&str) -> bool) -> Option<usize> {
        (0..self.urls.len()).find(|&i| !self.done[i] && matches(&self.urls[i]))
    }

    /// A live result belongs to the URL it matches, else to the URL being checked.
    fn stdout_target(&self, kind: CheckOutput, line: &str) -> Option<usize> {
        let current = self.current()?;
        let line = line.trim();
        let entry = match kind {
            CheckOutput::Json => line.starts_with('{').then(|| parse_json_line(line)),
            CheckOutput::Simulate => parse_simulate_line(line).map(Some),
        }?;
        Some(entry.and_then(|e| self.pending(|u| e.matches(u))).unwrap_or(current))
    }

    /// An error belongs to the URL whose name it gives, else to the URL being checked when it names some streamer.
    fn error_target(&self, line: &str) -> Option<usize> {
        let current = self.current()?;
        let subject = error_subject(line);
        if let Some(name) = &subject {
            if let Some(i) = self.pending(|u| url_name(u) == *name) {
                return Some(i);
            }
        }
        let low = line.to_lowercase();
        if !low.trim_start().starts_with("error:") {
            return None;
        }
        if let Some(i) = self.pending(|u| low.contains(&norm_url(u))) {
            return Some(i);
        }
        subject.map(|_| current)
    }
}

/// The name in an `ERROR: [extractor] name: reason` line, lowercased.
fn error_subject(line: &str) -> Option<String> {
    let rest = line.trim().strip_prefix("ERROR:")?.trim_start().strip_prefix('[')?;
    let (_, rest) = rest.split_once(']')?;
    let (name, _) = rest.split_once(':')?;
    Some(name.trim().trim_start_matches('@').to_lowercase())
}

/// The last path segment of a URL, lowercased and without a leading `@`.
fn url_name(url: &str) -> String {
    let norm = norm_url(url);
    norm.split('?').next().unwrap_or("").rsplit('/').next().unwrap_or("").trim_start_matches('@').to_string()
}

/// Lines of checker output that may wait to be read (ADR-004).
const OUTPUT_QUEUE_LINES: usize = 256;

/// Sends each line a pipe produces, as raw bytes, until the pipe closes.
async fn pump<R: AsyncRead + Unpin>(pipe: R, is_err: bool, tx: tokio::sync::mpsc::Sender<(bool, Vec<u8>)>) {
    let mut reader = BufReader::new(pipe);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf).await {
            Ok(0) | Err(_) => return,
            Ok(_) => {
                // A full queue pauses the reader, and so the checker, until the lines are taken.
                if tx.send((is_err, buf.clone())).await.is_err() {
                    return;
                }
            }
        }
    }
}

/// Runs the site's yt-dlp checker once on `urls`, reporting `shown[i]` while it works on `urls[i]`.
async fn exec_ytdlp(
    snap: &SiteSnapshot,
    slot: Slot,
    urls: &[String],
    shown: &[String],
    kind: CheckOutput,
    internal: &UnboundedSender<Internal>,
) -> Result<YtdlpRun, String> {
    let args = template::expand_yt_dlp_dir(template::expand(snap.site.checker_or_default(), "urls", urls));
    let track = crate::engine::rates::begin(live_key(snap, slot, crate::engine::rates::Tool::YtDlp), urls.len());
    let exe = exepath::resolve(snap.site.exe_or_default());
    if let Some(note) = exe.note {
        let _ = internal.send(Internal::Log(note));
    }
    let mut cmd = Command::new(&exe.exe);
    cmd.args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    hide_window(&mut cmd);
    let log = checker_log(&snap.site);
    let started = Instant::now();
    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(e) => {
            log.failure(&exe.exe, &args, &format!("failed to start: {e}"));
            return Err(format!("failed to start '{}': {e}", exe.exe));
        }
    };
    let (tx, mut rx) = tokio::sync::mpsc::channel::<(bool, Vec<u8>)>(OUTPUT_QUEUE_LINES);
    if let Some(pipe) = child.stdout.take() {
        tokio::spawn(pump(pipe, false, tx.clone()));
    }
    if let Some(pipe) = child.stderr.take() {
        tokio::spawn(pump(pipe, true, tx.clone()));
    }
    drop(tx);
    let mut sweep = Sweep::new(urls, shown);
    let mut last = sweep.owner().map(str::to_string);
    report_progress(internal, snap, slot, last.as_deref());
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let mut stalled = false;
    loop {
        let (is_err, bytes) = match tokio::time::timeout(STALL_TIMEOUT, rx.recv()).await {
            Ok(Some(chunk)) => chunk,
            Ok(None) => break,
            Err(_) => {
                stalled = true;
                break;
            }
        };
        let line = String::from_utf8_lossy(&bytes);
        if !crate::engine::verbose::is_verbose_line(&line) {
            sweep.feed(kind, is_err, &line);
        }
        let now = sweep.owner().map(str::to_string);
        if now != last {
            report_progress(internal, snap, slot, now.as_deref());
            last = now;
        }
        if is_err {
            err.extend_from_slice(&bytes);
        } else {
            out.extend_from_slice(&bytes);
        }
    }
    let unchecked = if stalled { sweep.unchecked() } else { Vec::new() };
    let stall = unchecked.first().cloned().map(|url| Stall { url, unchecked });
    if stalled {
        let _ = child.kill().await;
    }
    let status = match tokio::time::timeout(STALL_TIMEOUT, child.wait()).await {
        Ok(Ok(status)) => status,
        Ok(Err(e)) => {
            report_progress(internal, snap, slot, None);
            log.failure(&exe.exe, &args, &format!("failed to run: {e}"));
            return Err(format!("failed to run '{}': {e}", exe.exe));
        }
        Err(_) => {
            report_progress(internal, snap, slot, None);
            log.failure(&exe.exe, &args, &format!("did not exit within {}s", STALL_TIMEOUT.as_secs()));
            return Err(format!("checker did not exit within {}s", STALL_TIMEOUT.as_secs()));
        }
    };
    let output = Output { status, stdout: out, stderr: err };
    if stalled {
        log.failure(&exe.exe, &args, &format!("no output for {}s; stopped", STALL_TIMEOUT.as_secs()));
    }
    report_progress(internal, snap, slot, None);
    let tidy = crate::engine::verbose::tidy(crate::engine::rates::Tool::YtDlp, output);
    log.output(&exe.exe, &args, &tidy.raw, started.elapsed());
    track.finish(tidy.requests);
    let output = tidy.clean;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let entries = parse_output(kind, &stdout);
    let stderr: Vec<String> = String::from_utf8_lossy(&output.stderr).lines().map(str::to_string).collect();
    let finished = broadcast::finished_ids(&stdout);
    Ok(YtdlpRun { entries, stderr, finished, success: stalled || output.status.success(), code: output.status.code(), stall })
}

/// Lists a profile's newest posts with gallery-dl and returns the broadcast links in them, newest first.
async fn list_broadcasts(snap: &SiteSnapshot, slot: Slot, profile_url: &str, internal: &UnboundedSender<Internal>) -> Result<Vec<String>, String> {
    let user = broadcast::user_of(profile_url).ok_or("not an X profile URL")?;
    let profile = broadcast::profile_url(profile_url);
    let args: Vec<String> = template::tokenize(&snap.site.gallery_dl_args).into_iter().map(|t| t.replace("{url}", &profile)).collect();
    let track = crate::engine::rates::begin(live_key(snap, slot, crate::engine::rates::Tool::GalleryDl), 1);
    let exe = exepath::resolve(snap.site.gallery_dl_exe_or_default());
    if let Some(note) = exe.note {
        let _ = internal.send(Internal::Log(note));
    }
    let mut cmd = Command::new(&exe.exe);
    cmd.args(&args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    hide_window(&mut cmd);
    let log = checker_log(&snap.site);
    let started = Instant::now();
    let output = match tokio::time::timeout(GALLERY_TIMEOUT, cmd.output()).await {
        Ok(Ok(output)) => output,
        Ok(Err(e)) => {
            log.failure(&exe.exe, &args, &format!("failed to start: {e}"));
            return Err(format!("failed to start '{}': {e}", exe.exe));
        }
        Err(_) => {
            log.failure(&exe.exe, &args, &format!("timed out after {}s", GALLERY_TIMEOUT.as_secs()));
            return Err(format!("gallery-dl timed out after {}s", GALLERY_TIMEOUT.as_secs()));
        }
    };
    let tidy = crate::engine::verbose::tidy(crate::engine::rates::Tool::GalleryDl, output);
    log.output(&exe.exe, &args, &tidy.raw, started.elapsed());
    track.finish(tidy.requests);
    let output = tidy.clean;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    match broadcast::listing_links(&stdout, &user) {
        Ok(links) if !links.is_empty() || output.status.success() => Ok(links),
        Ok(_) => Err(broadcast::error_line(&stderr)
            .unwrap_or_else(|| format!("gallery-dl failed ({}) and printed no error", diagnose::describe_exit(output.status.code())))),
        Err(e) => Err(broadcast::error_line(&stderr).unwrap_or(e)),
    }
}

/// Checks a gallery-dl site: each streamer's newest posts are listed for broadcast links, and yt-dlp checks those links.
async fn run_gallery_check(snap: &SiteSnapshot, slot: Slot, internal: &UnboundedSender<Internal>) -> Result<CheckReport, String> {
    let Some(kind) = CheckOutput::detect(snap.site.checker_or_default()) else {
        return Ok(CheckReport { entries: Vec::new(), problem: Some(diagnose::missing_output_flag()), errors: Vec::new(), stall: None, plugin: plugins::Seen::Unknown });
    };
    let mut lines: Vec<String> = Vec::new();
    let (mut entries, mut success, mut code) = (Vec::new(), true, Some(0));
    let mut round_urls = snap.urls.clone();
    let mut stall = None;
    // A second round lists the profiles whose tracked broadcast just ended, so a new broadcast is found in the same check.
    for _ in 0..2 {
        let mut plan: Vec<(String, String, Vec<String>, bool)> = Vec::new();
        for url in &round_urls {
            let key = broadcast::key(url);
            let (links, tracked) = match broadcast::live_url(&key) {
                Some(live) => (vec![live], true),
                None => {
                    report_progress(internal, snap, slot, Some(url));
                    match list_broadcasts(snap, slot, url, internal).await {
                        Ok(listed) => (broadcast::unfinished(&key, listed), false),
                        Err(e) => {
                            lines.push(format!("ERROR: [gallery-dl] {url}: {e}"));
                            continue;
                        }
                    }
                }
            };
            if !links.is_empty() {
                plan.push((url.clone(), key, links, tracked));
            }
        }
        if plan.is_empty() {
            break;
        }
        let mut all: Vec<String> = Vec::new();
        for link in plan.iter().flat_map(|p| p.2.iter()) {
            if !all.contains(link) {
                all.push(link.clone());
            }
        }
        let shown: Vec<String> = all.iter().map(|link| plan.iter().find(|p| p.2.contains(link)).map_or_else(|| link.clone(), |p| p.0.clone())).collect();
        let run = exec_ytdlp(snap, slot, &all, &shown, kind, internal).await?;
        let mut ended = broadcast::ended_ids(&run.stderr);
        ended.extend(run.finished.iter().cloned());
        round_urls = Vec::new();
        for (url, key, links, tracked) in &plan {
            if run.stall.as_ref().is_some_and(|s| s.unchecked.contains(url)) {
                continue;
            }
            let live = run
                .entries
                .iter()
                .filter(|e| e.matches(url))
                .find_map(|e| links.iter().find(|l| broadcast::id_of(l).is_some_and(|id| e.webpage_url.contains(id))));
            let mut over: Vec<String> = links.iter().filter_map(|l| broadcast::id_of(l)).filter(|id| ended.iter().any(|e| e == id)).map(str::to_string).collect();
            if live.is_none() && run.success {
                over.extend(broadcast::live_url(key).and_then(|prev| broadcast::id_of(&prev).map(str::to_string)));
            }
            broadcast::record(key, live.map(String::as_str), &over);
            if *tracked && live.is_none() {
                round_urls.push(url.clone());
            }
        }
        entries.extend(run.entries.into_iter().filter(|e| snap.urls.iter().any(|u| e.matches(u))));
        lines.extend(run.stderr);
        success &= run.success;
        if !run.success {
            code = run.code;
        }
        if run.stall.is_some() {
            stall = run.stall;
            break;
        }
        if round_urls.is_empty() {
            break;
        }
    }
    Ok(report_of(entries, &lines, success, code, stall))
}

fn parse_output(kind: CheckOutput, stdout: &str) -> Vec<LiveEntry> {
    match kind {
        CheckOutput::Json => stdout.lines().filter_map(parse_json_line).collect(),
        CheckOutput::Simulate => stdout.lines().filter_map(parse_simulate_line).collect(),
    }
}

fn parse_json_line(line: &str) -> Option<LiveEntry> {
    let line = line.trim();
    if !line.starts_with('{') {
        return None;
    }
    let v: Value = serde_json::from_str(line).ok()?;
    let get = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let live = v.get("is_live").and_then(Value::as_bool).unwrap_or(false)
        || v.get("live_status").and_then(Value::as_str) == Some("is_live");
    if !live {
        return None;
    }
    let webpage_url = get("webpage_url");
    Some(LiveEntry {
        candidates: vec![get("original_url"), webpage_url.clone(), get("channel_url"), get("uploader_url")],
        webpage_url,
        quality: json_quality(&v),
    })
}

/// The selected format's resolution and frame rate: `width`/`height`, else the `resolution` text.
fn json_quality(v: &Value) -> Option<Quality> {
    let num = |k: &str| v.get(k).and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok());
    let (w, h) = match (num("width"), num("height")) {
        (Some(w), Some(h)) => (w, h),
        _ => parse_resolution(v.get("resolution")?.as_str()?)?,
    };
    (w > 0 && h > 0).then(|| Quality::new(w, h, v.get("fps").and_then(Value::as_f64)))
}

/// Parses `WIDTHxHEIGHT`.
fn parse_resolution(text: &str) -> Option<(u32, u32)> {
    let (w, h) = text.trim().split_once('x')?;
    Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
}

/// Expects `original_url|webpage_url`.
fn parse_simulate_line(line: &str) -> Option<LiveEntry> {
    let mut parts = line.trim().splitn(2, '|');
    let original = parts.next()?.trim();
    let webpage = parts.next()?.trim();
    if original.is_empty() && webpage.is_empty() {
        return None;
    }
    Some(LiveEntry {
        candidates: vec![original.to_string(), webpage.to_string()],
        webpage_url: webpage.to_string(),
        quality: None,
    })
}

/// True when an error line names the streamer behind `url`, by its address or its last path segment.
pub fn error_names(line: &str, url: &str) -> bool {
    let low = line.to_lowercase();
    let norm = norm_url(url);
    let name = norm.split('?').next().unwrap_or("").rsplit('/').next().unwrap_or("").trim_start_matches('@');
    low.contains(&norm) || (name.len() >= 3 && low.contains(name))
}

/// Lowercases and strips scheme, `www.`, fragments, trailing slashes and `/live`-style suffixes.
pub fn norm_url(u: &str) -> String {
    let mut s = u.trim().to_lowercase();
    for p in ["https://", "http://"] {
        if let Some(r) = s.strip_prefix(p) {
            s = r.to_string();
            break;
        }
    }
    for p in ["www.", "m."] {
        if let Some(r) = s.strip_prefix(p) {
            s = r.to_string();
            break;
        }
    }
    if let Some(i) = s.find('#') {
        s.truncate(i);
    }
    loop {
        let before = s.len();
        s = s.trim_end_matches('/').to_string();
        for suffix in ["/live", "/streams"] {
            if let Some(r) = s.strip_suffix(suffix) {
                s = r.to_string();
            }
        }
        if s.len() == before {
            return s;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_plugin_is_judged_from_its_marker() {
        use crate::sites::{new_site, Preset};
        let mut tiktok = new_site(Preset::Tiktok).into_site(1);
        tiktok.site_key = crate::api::SiteKey::Tiktok.slug().into();
        let marker = vec![r#"[jj-tiktoklive] {"plugin":1}"#.to_string()];
        let clean = report_of(Vec::new(), &[], true, Some(0), None);
        assert_eq!(live_plugin_seen(&tiktok, &marker, &clean), plugins::Seen::Loaded(1));
        assert_eq!(live_plugin_seen(&tiktok, &[], &clean), plugins::Seen::Absent);
        let failed = report_of(Vec::new(), &["ERROR: boom".to_string()], false, Some(1), None);
        assert_eq!(live_plugin_seen(&tiktok, &[], &failed), plugins::Seen::Unknown);
        let kick = new_site(Preset::Kick).into_site(2);
        assert_eq!(live_plugin_seen(&kick, &[], &clean), plugins::Seen::Unknown);
    }

    #[test]
    fn normalizes() {
        assert_eq!(norm_url("https://www.YouTube.com/@Foo/live/"), "youtube.com/@foo");
        assert_eq!(norm_url("http://twitch.tv/foo"), "twitch.tv/foo");
    }

    #[test]
    fn detects_live_json() {
        let l = r#"{"id":"abc","title":"t","is_live":true,"webpage_url":"https://youtube.com/watch?v=abc","uploader_url":"https://www.youtube.com/@foo"}"#;
        let e = parse_json_line(l).unwrap();
        assert!(e.matches("https://www.youtube.com/@foo/live"));
        assert!(parse_json_line(r#"{"id":"x","is_live":false}"#).is_none());
    }

    #[test]
    fn reads_quality_from_width_and_height() {
        let l = r#"{"is_live":true,"webpage_url":"https://kick.com/k","width":1920,"height":1080,"fps":60.039,"resolution":"1920x1080"}"#;
        assert_eq!(parse_json_line(l).unwrap().quality, Some(Quality::new(1920, 1080, Some(60.039))));
    }

    #[test]
    fn reads_quality_from_the_resolution_text_without_fps() {
        let l = r#"{"is_live":true,"webpage_url":"https://tiktok.com/@a/live","resolution":"640x1280"}"#;
        assert_eq!(parse_json_line(l).unwrap().quality, Some(Quality::new(640, 1280, None)));
    }

    #[test]
    fn no_quality_without_a_usable_resolution() {
        let audio = r#"{"is_live":true,"webpage_url":"https://x.test/a","resolution":"audio only"}"#;
        assert_eq!(parse_json_line(audio).unwrap().quality, None);
        let bare = r#"{"is_live":true,"webpage_url":"https://x.test/a"}"#;
        assert_eq!(parse_json_line(bare).unwrap().quality, None);
    }

    fn sweep(urls: &[&str]) -> Sweep {
        let urls: Vec<String> = urls.iter().map(|u| u.to_string()).collect();
        Sweep::new(&urls, &urls)
    }

    #[test]
    fn sweep_moves_on_after_each_error_line() {
        let mut s = sweep(&["https://twitch.tv/bonniealt", "https://twitch.tv/bonnie", "https://twitch.tv/emiru"]);
        assert_eq!(s.current(), Some(0));
        s.feed(CheckOutput::Json, true, "ERROR: [twitch:stream] bonniealt: The channel is not currently live\r\n");
        assert_eq!(s.current(), Some(1));
        s.feed(CheckOutput::Json, true, "ERROR: [Chaturbate] bonnie: Room is currently in a private show");
        assert_eq!(s.current(), Some(2));
    }

    #[test]
    fn sweep_marks_a_live_result_by_its_url() {
        let mut s = sweep(&["https://twitch.tv/a", "https://twitch.tv/emiru"]);
        let live = r#"{"is_live":true,"webpage_url":"https://twitch.tv/emiru","original_url":"https://twitch.tv/emiru"}"#;
        s.feed(CheckOutput::Json, false, live);
        assert_eq!(s.current(), Some(0));
        s.feed(CheckOutput::Json, true, "ERROR: [twitch:stream] a: The channel is not currently live");
        assert_eq!(s.current(), None);
    }

    #[test]
    fn sweep_falls_back_to_order_for_an_unknown_name_and_ignores_global_errors() {
        let mut s = sweep(&["https://youtube.com/@a", "https://youtube.com/@b"]);
        s.feed(CheckOutput::Json, true, "ERROR: Could not find firefox cookies database in /x");
        assert_eq!(s.current(), Some(0));
        s.feed(CheckOutput::Json, true, "ERROR: [youtube] abc123: Video unavailable");
        assert_eq!(s.current(), Some(1));
        assert_eq!(s.owner(), Some("https://youtube.com/@b"));
    }

    #[test]
    fn sweep_lists_the_urls_without_a_result() {
        let mut s = sweep(&["https://twitch.tv/a", "https://twitch.tv/b", "https://twitch.tv/c"]);
        s.feed(CheckOutput::Json, true, "ERROR: [twitch:stream] a: The channel is not currently live");
        assert_eq!(s.unchecked(), vec!["https://twitch.tv/b", "https://twitch.tv/c"]);
    }

    #[test]
    fn errors_name_their_streamer() {
        let line = "ERROR: [twitch:stream] typo123: typo123 does not exist";
        assert!(error_names(line, "https://www.twitch.tv/typo123"));
        assert!(error_names(line, "https://twitch.tv/TYPO123/"));
        assert!(!error_names(line, "https://www.twitch.tv/emiru"));
        assert!(error_names("ERROR: Unsupported URL: https://x.test/a?b=1", "https://x.test/a?b=1"));
    }
}
