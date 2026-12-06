//! The shared rates state: run tracking, learned baselines, alerts, pacing settings and calibrations.

use super::args::{self, Tool};
use super::cost::{self, CostCtx, Purpose, Sev};
use super::scan::Counts;
use super::stats::*;
use crate::api::now_secs;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

/// Output size at which a check is reported as large without any baseline.
const ABS_BIG_BYTES: u64 = 2 * 1024 * 1024;
/// Seconds before the same alert for the same check is raised again.
const ALERT_COOLDOWN: u64 = 1800;
/// Alerts kept.
const ALERT_KEEP: usize = 60;
/// Seconds between background saves.
const SAVE_EVERY: u64 = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Area {
    Live,
    Posts,
}

impl Area {
    pub fn slug(self) -> &'static str {
        match self {
            Area::Live => "live",
            Area::Posts => "posts",
        }
    }
}

/// The kind of process a run is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Op {
    LiveBatch,
    LiveListing,
    PostsList,
    PostsFast,
    PostsFull,
    PostsInfo,
    PostsDownGallery,
    PostsDownYtdlp,
    Other,
}

impl Op {
    pub fn slug(self) -> &'static str {
        match self {
            Op::LiveBatch => "live-batch",
            Op::LiveListing => "live-listing",
            Op::PostsList => "posts-list",
            Op::PostsFast => "posts-fast",
            Op::PostsFull => "posts-full",
            Op::PostsInfo => "posts-info",
            Op::PostsDownGallery => "posts-down-gallery",
            Op::PostsDownYtdlp => "posts-down-ytdlp",
            Op::Other => "other",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Op::LiveBatch => "Livestream check",
            Op::LiveListing => "Broadcast listing",
            Op::PostsList => "Posts listing",
            Op::PostsFast => "Fast check",
            Op::PostsFull => "Full listing",
            Op::PostsInfo => "Post info lookup",
            Op::PostsDownGallery => "gallery-dl download",
            Op::PostsDownYtdlp => "yt-dlp download",
            Op::Other => "Other",
        }
    }

    pub fn tool(self) -> Tool {
        match self {
            Op::LiveListing | Op::PostsFast | Op::PostsFull | Op::PostsDownGallery => Tool::GalleryDl,
            _ => Tool::YtDlp,
        }
    }

    /// Whether runs of this kind are recorded.
    pub fn recorded(self) -> bool {
        self != Op::Other
    }

    /// Whether this kind is a file download by gallery-dl or yt-dlp, whose time depends on the file.
    pub fn is_download(self) -> bool {
        matches!(self, Op::PostsDownGallery | Op::PostsDownYtdlp)
    }

    /// Whether a run of this kind has options the cost model can read; lookups and downloads do not.
    pub fn modelled(self) -> bool {
        !matches!(self, Op::PostsInfo | Op::PostsDownGallery | Op::PostsDownYtdlp)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RowKey {
    pub area: Area,
    pub site_id: u64,
    pub op: Op,
}

impl RowKey {
    pub fn id(&self) -> String {
        format!("{}|{}|{}", self.area.slug(), self.site_id, self.op.slug())
    }
}

/// Wait settings the app applies to a site's commands.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pacing {
    /// Seconds for yt-dlp's `--sleep-requests`.
    pub ytdlp_sleep: Option<f64>,
    /// Seconds for gallery-dl's `--sleep-request`.
    pub gallery_sleep: Option<f64>,
    /// Seconds to wait between accounts of a posts check.
    pub account_gap_secs: Option<u64>,
    /// Spread the accounts evenly over the check interval instead of a fixed gap.
    pub auto_gap: bool,
}

impl Pacing {
    pub fn is_default(&self) -> bool {
        *self == Pacing::default()
    }
}

/// How yt-dlp's requests are counted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum YtCount {
    /// From the "Downloading ..." notes of `--verbose`; approximate.
    #[default]
    Notes,
    /// From the HTTP traffic `--print-traffic` prints; exact.
    Traffic,
}

impl YtCount {
    /// Every choice, in dropdown order.
    pub const ALL: [YtCount; 2] = [YtCount::Notes, YtCount::Traffic];
}

impl std::fmt::Display for YtCount {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            YtCount::Notes => "\"Downloading ...\" notes",
            YtCount::Traffic => "--print-traffic",
        })
    }
}

/// Runs in a row above the baseline after which an alert is raised, unless set otherwise.
pub const DEFAULT_CREEP_RUNS: u32 = 5;

/// Settings of the request counting, saved with the history.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RatesSettings {
    /// Writes the verbose output to the log files too.
    pub unfiltered_logs: bool,
    /// How yt-dlp's requests are counted.
    pub ytdlp_count: YtCount,
    /// An alert is raised once more than this many runs in a row make extra requests.
    pub creep_runs: u32,
    /// An alert is raised once more than this many runs of a check read page scripts within 24 hours.
    pub script_runs_limit: u32,
}

impl Default for RatesSettings {
    fn default() -> Self {
        RatesSettings { unfiltered_logs: false, ytdlp_count: YtCount::Notes, creep_runs: DEFAULT_CREEP_RUNS, script_runs_limit: DEFAULT_SCRIPT_RUNS_LIMIT }
    }
}

/// When the downloads of one paced site finished.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DlLog {
    pub site: String,
    pub wait_secs: u64,
    pub times: VecDeque<u64>,
}

/// Downloads of a paced site in the Rates tab.
#[derive(Clone, Debug, PartialEq)]
pub struct DlView {
    pub site_id: u64,
    pub site: String,
    pub wait_secs: u64,
    pub last_hour: u32,
    pub last_day: u32,
    /// The most downloads an hour the site's wait allows; 0 when it has no wait.
    pub max_hour: u32,
}

/// Downloads kept per site, and how long.
const DL_KEEP: usize = 5000;
const DL_KEEP_SECS: u64 = 86_400;

/// A probe run that counted the real requests of a command.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Calibration {
    pub at: u64,
    pub args_hash: u64,
    pub subject: String,
    pub requests: u32,
    pub secs: f64,
    pub sleep_secs: f64,
    pub entries: u32,
    pub bytes: u64,
    pub active: bool,
    pub lines: Vec<String>,
    pub error: Option<String>,
    /// Page script requests of the probe, apart from `requests`.
    #[serde(default)]
    pub scripts: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Alert {
    pub at: u64,
    pub sev: Sev,
    pub row: String,
    pub site: String,
    pub subject: String,
    pub text: String,
}

struct Inflight {
    key: RowKey,
    subject: String,
    started: Instant,
    items: u32,
}

/// A process that is running now.
#[derive(Clone, Debug)]
pub struct InflightView {
    pub key: RowKey,
    pub subject: String,
    pub secs: f64,
    pub items: u32,
}

#[derive(Default)]
struct State {
    series: HashMap<String, Series>,
    pacing: HashMap<String, Pacing>,
    calib: HashMap<String, Calibration>,
    alerts: VecDeque<Alert>,
    /// Alerts raised before this unix second were shown in the Rates tab.
    alerts_seen: u64,
    inflight: HashMap<u64, Inflight>,
    cooldown: HashMap<String, u64>,
    settings: RatesSettings,
    downloads: HashMap<String, DlLog>,
    notes: Vec<String>,
    next_id: u64,
    dirty: bool,
    last_save: u64,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    series: HashMap<String, Series>,
    pacing: HashMap<String, Pacing>,
    calib: HashMap<String, Calibration>,
    alerts: Vec<Alert>,
    settings: RatesSettings,
    downloads: HashMap<String, DlLog>,
}

static STATE: OnceLock<Mutex<State>> = OnceLock::new();

fn state() -> MutexGuard<'static, State> {
    STATE.get_or_init(|| Mutex::new(State::default())).lock().unwrap_or_else(|e| e.into_inner())
}

fn file_path() -> PathBuf {
    crate::settings::config_dir().join("rates.json")
}

fn on() -> bool {
    crate::experimental::enabled()
}

/// Loads the saved history; does nothing unless `--experimental` is on.
pub fn init() {
    if !on() {
        return;
    }
    let saved: Saved = std::fs::read_to_string(file_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let mut st = state();
    st.series = saved.series;
    st.pacing = saved.pacing;
    st.calib = saved.calib;
    st.alerts = saved.alerts.into_iter().collect();
    st.settings = saved.settings;
    st.downloads = saved.downloads;
    st.alerts_seen = now_secs() + 1;
    st.last_save = now_secs();
}

fn save(st: &mut State) {
    let saved = Saved { series: st.series.clone(), pacing: st.pacing.clone(), calib: st.calib.clone(), alerts: st.alerts.iter().cloned().collect(), settings: st.settings.clone(), downloads: st.downloads.clone() };
    crate::persist::save_json(file_path(), saved, false);
    st.dirty = false;
    st.last_save = now_secs();
}

/// Saves the history when it changed and the last save is old enough.
pub fn tick() {
    if !on() {
        return;
    }
    let mut st = state();
    if st.dirty && now_secs() >= st.last_save + SAVE_EVERY {
        save(&mut st);
    }
}

/// Log lines about unusual runs, to be written to the app log.
pub fn take_notes() -> Vec<String> {
    if !on() {
        return Vec::new();
    }
    std::mem::take(&mut state().notes)
}

// ---------------------------------------------------------------- runs

/// What a command's options say its output should hold.
#[derive(Clone, Debug, Default)]
struct Expect {
    max_posts: Option<u32>,
    max_files: Option<u32>,
    max_entries: Option<u32>,
    req: f32,
    active_per_entry: f32,
}

/// A process being tracked; finish it to record the run.
pub struct Run {
    id: u64,
    key: RowKey,
    site: String,
    subject: String,
    items: u32,
    started: Instant,
    expect: Expect,
    /// Hash of the arguments without URLs, to tell when they change.
    ah: u64,
}

/// A hash of `args` without the URLs, so accounts of one site share a baseline.
fn args_hash(args: &[String]) -> u64 {
    let kept: Vec<&str> = args.iter().map(String::as_str).filter(|a| !a.contains("://") && !a.starts_with("tiktokuser:")).collect();
    hash_text(&kept.join(" "))
}

/// Starts tracking a checker process; `None` when experimental features are off.
pub fn begin(area: Area, site_id: u64, site: &str, op: Op, subject: &str, items: usize, args: &[String]) -> Option<Run> {
    if !on() || !op.recorded() {
        return None;
    }
    let items = items.max(1) as u32;
    let mut expect = Expect::default();
    if op.modelled() {
        let parsed = args::parse(op.tool(), args);
        let url = parsed.first_url().unwrap_or("").to_string();
        let (platform, _) = cost::platform_of(&url, "");
        let purpose = if op == Op::LiveBatch { Purpose::LiveCheck } else { Purpose::Listing };
        let c = cost::estimate(&parsed, &CostCtx { platform, url, purpose });
        expect.req = (c.mid() * items as f64) as f32;
        expect.active_per_entry = c.active_mid() as f32;
        expect.max_posts = c.max_posts;
        expect.max_files = c.max_files;
        expect.max_entries = c.max_entries.map(|m| m.saturating_mul(items));
    }
    let key = RowKey { area, site_id, op };
    let mut st = state();
    st.next_id += 1;
    let id = st.next_id;
    st.inflight.insert(id, Inflight { key, subject: subject.to_string(), started: Instant::now(), items });
    Some(Run { id, key, site: site.to_string(), subject: subject.to_string(), items, started: Instant::now(), expect, ah: args_hash(args) })
}

impl Run {
    /// Records the finished run and raises an alert when it is unusual.
    pub fn finish(self, ok: bool, timed_out: bool, counts: Counts) {
        record(&self, ok, timed_out, counts);
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        state().inflight.remove(&self.id);
    }
}

fn record(run: &Run, ok: bool, timed_out: bool, c: Counts) {
    let secs = run.started.elapsed().as_secs_f32();
    let now = now_secs();
    let items = run.items.max(1) as f64;
    let key = run.key.id();
    let mut st = state();
    let (creep_runs, script_limit, cal) = (st.settings.creep_runs, st.settings.script_runs_limit as usize, st.calib.get(&key).cloned());
    let (sb, bb, eb) = {
        let s = st.series.entry(key.clone()).or_default();
        (s.baseline(Metric::Secs), s.baseline(Metric::Bytes), s.baseline(Metric::Entries))
    };
    let mut flags = 0u8;
    let mut found: Vec<(&'static str, Sev, String)> = Vec::new();
    if timed_out {
        flags |= FLAG_TIMEOUT;
        found.push(("timeout", Sev::High, format!("{} timed out after {}.", run.key.op.label(), fmt_secs(secs as f64))));
    } else if !ok {
        flags |= FLAG_FAILED;
    }
    let e = &run.expect;
    let mut limit_hit = false;
    if c.bytes > 0 {
        if let Some(m) = e.max_files.filter(|m| c.files > m + 1) {
            limit_hit = true;
            found.push(("limit", Sev::High, format!("gallery-dl printed {} files but your --range allows {m}. A range option is wrong or ignored.", c.files)));
        } else if let Some(m) = e.max_posts.filter(|m| c.posts > m + 1) {
            limit_hit = true;
            found.push(("limit", Sev::High, format!("gallery-dl printed {} posts but your --post-range allows {m}. This site may ignore --post-range; use --range.", c.posts)));
        } else if let Some(m) = e.max_entries.filter(|m| !c.is_gallery() && c.json_lines > m + 2) {
            limit_hit = true;
            found.push(("limit", Sev::High, format!("yt-dlp listed {} entries but your options allow about {m}. Check --playlist-end and --flat-playlist.", c.json_lines)));
        }
        if limit_hit {
            flags |= FLAG_MANY;
        }
        let per_bytes = c.bytes as f64 / items;
        if !limit_hit && c.bytes >= ABS_BIG_BYTES {
            flags |= FLAG_BIG;
            found.push(("big", Sev::High, format!("printed {}; a check normally prints a few KB. The command may be listing far more than intended.", fmt_bytes(c.bytes))));
        } else if !limit_hit && bb.exceeds(per_bytes) {
            flags |= FLAG_BIG;
            found.push(("big", Sev::Warn, format!("printed {} per item; the usual is {}.", fmt_bytes(per_bytes as u64), fmt_bytes(bb.median as u64))));
        }
        let per_entries = c.entries() as f64 / items;
        if !limit_hit && eb.exceeds(per_entries) {
            flags |= FLAG_MANY;
            found.push(("many", Sev::Warn, format!("returned {:.0} entries per item; the usual is {:.0}.", per_entries, eb.median)));
        }
    }
    if ok && !timed_out && !run.key.op.is_download() && sb.exceeds(secs as f64 / items) {
        flags |= FLAG_SLOW;
        found.push(("slow", Sev::Warn, format!("took {} per item; the usual is {}.", fmt_secs(secs as f64 / items), fmt_secs(sb.median))));
    }
    let req = e.req + e.active_per_entry * c.entries().min(run.items) as f32;
    {
        let s = st.series.entry(key.clone()).or_default();
        s.track_args(run.ah, now);
        if c.scripts > 0 {
            let typical = s.scripts_typ;
            let in_day = s.note_scripts(now, c.scripts);
            if in_day > script_limit {
                found.push(("scripts", Sev::Warn, format!("{in_day} runs in the last 24 hours read the page scripts ({} requests in the latest); gallery-dl is expected to do this about once a day. Its cache may be turned off, not writable or cleared.", c.scripts)));
            }
            if typical > 0 && c.scripts > typical.saturating_mul(2) {
                found.push(("scripts-size", Sev::Info, format!("reading the page scripts took {} requests, where it took {typical} before. The site may have changed its scripts.", c.scripts)));
            }
            s.scripts_typ = c.scripts;
        }
        if let (Some(made), true) = (c.requests, ok && !timed_out) {
            if let Some((base, source)) = req_baseline(s, cal.as_ref()) {
                let (made_f, expected) = (f64::from(made), base * items);
                s.streak = if made_f > expected + 0.5 { s.streak + 1 } else { 0 };
                if made_f > expected * 1.25 && made_f >= expected + 2.0 {
                    found.push(("spike", Sev::Warn, format!("made {made} requests; the {source} baseline is {expected:.0}.")));
                }
                if s.streak > creep_runs {
                    found.push(("creep", Sev::Warn, format!("the last {} runs in a row each made more requests than the {source} baseline of {expected:.0} (latest: {made}). Something may have changed upstream.", s.streak)));
                }
            }
            s.learn(f64::from(made) / items);
        }
    }
    let rec = RunRec { at: now, secs, bytes: c.bytes, entries: c.entries(), items: run.items, ok, timed_out, req, flags, subject: run.subject.chars().take(40).collect(), meas: c.requests, ah: run.ah, scripts: c.scripts };
    st.series.entry(key.clone()).or_default().push(rec);
    for (kind, sev, text) in found {
        raise(&mut st, &key, &run.site, &run.subject, kind, sev, text, now);
    }
    st.dirty = true;
    if now >= st.last_save + SAVE_EVERY {
        save(&mut st);
    }
}

#[allow(clippy::too_many_arguments)]
fn raise(st: &mut State, row: &str, site: &str, subject: &str, kind: &str, sev: Sev, text: String, now: u64) {
    let ck = format!("{row}|{kind}|{subject}");
    if st.cooldown.get(&ck).is_some_and(|t| now < *t + ALERT_COOLDOWN) {
        return;
    }
    st.cooldown.insert(ck, now);
    let who = if subject.is_empty() { site.to_string() } else { format!("{site} @{subject}") };
    st.notes.push(format!("Rates: {who}: {text}"));
    st.alerts.push_back(Alert { at: now, sev, row: row.to_string(), site: site.to_string(), subject: subject.to_string(), text });
    while st.alerts.len() > ALERT_KEEP {
        st.alerts.pop_front();
    }
}

/// The requests per item a run is judged against and where it comes from: a calibration made since the arguments last changed, else the learned one.
pub fn req_baseline(s: &Series, cal: Option<&Calibration>) -> Option<(f64, &'static str)> {
    if let Some(k) = cal.filter(|k| k.error.is_none() && k.requests > 0 && k.at >= s.since) {
        return Some((f64::from(k.requests), "calibrated"));
    }
    s.learned.map(|v| (f64::from(v), "learned"))
}

// ---------------------------------------------------------------- settings and downloads

/// The saved settings; the defaults when experimental features are off.
pub fn settings() -> RatesSettings {
    if !on() {
        return RatesSettings::default();
    }
    state().settings.clone()
}

pub fn set_settings(settings: RatesSettings) {
    let mut st = state();
    st.settings = settings;
    save(&mut st);
}

/// Records a finished download of a paced site and raises an alert when more happen than its wait allows.
pub fn note_download(site_id: u64, site: &str, wait_secs: u64) {
    if !on() {
        return;
    }
    let now = now_secs();
    let mut st = state();
    let log = st.downloads.entry(site_id.to_string()).or_default();
    log.site = site.to_string();
    log.wait_secs = wait_secs;
    log.times.push_back(now);
    while log.times.len() > DL_KEEP || log.times.front().is_some_and(|t| *t + DL_KEEP_SECS < now) {
        log.times.pop_front();
    }
    let hour = log.times.iter().filter(|t| **t + 3600 >= now).count() as u64;
    let allowed = if wait_secs == 0 { u64::MAX } else { 3600 / wait_secs };
    if hour > allowed.saturating_add(2) {
        let text = format!("{hour} downloads in the last hour, but a wait of {wait_secs} s allows about {allowed}.");
        raise(&mut st, &format!("posts|{site_id}|downloads"), site, "", "pace", Sev::High, text, now);
    }
    st.dirty = true;
}

// ---------------------------------------------------------------- pacing

fn pkey(area: Area, site_id: u64) -> String {
    format!("{}:{}", area.slug(), site_id)
}

/// The wait settings of a site; the default when experimental features are off.
pub fn pacing(area: Area, site_id: u64) -> Pacing {
    if !on() {
        return Pacing::default();
    }
    state().pacing.get(&pkey(area, site_id)).cloned().unwrap_or_default()
}

pub fn set_pacing(area: Area, site_id: u64, p: Pacing) {
    let mut st = state();
    if p.is_default() {
        st.pacing.remove(&pkey(area, site_id));
    } else {
        st.pacing.insert(pkey(area, site_id), p);
    }
    save(&mut st);
}

fn num(v: f64) -> String {
    if (v - v.round()).abs() < f64::EPSILON { format!("{}", v as i64) } else { format!("{v}") }
}

/// `args` with the site's wait option added when one is set and the command has none.
pub fn paced_args(area: Area, site_id: u64, tool: Tool, mut args: Vec<String>) -> Vec<String> {
    if !on() {
        return args;
    }
    let p = pacing(area, site_id);
    let add: Option<[String; 2]> = match tool {
        Tool::YtDlp => p
            .ytdlp_sleep
            .filter(|s| *s > 0.0)
            .filter(|_| !args.iter().any(|a| a == "--sleep-requests" || a.starts_with("--sleep-requests=")))
            .map(|s| ["--sleep-requests".to_string(), num(s)]),
        Tool::GalleryDl => {
            let instagram = args.iter().any(|a| a.contains("instagram.com"));
            p.gallery_sleep
                .filter(|s| *s > 0.0 && (!instagram || *s >= cost::IG_SLEEP.0))
                .filter(|_| !args.iter().any(|a| a == "--sleep-request" || a.starts_with("--sleep-request=") || a.starts_with("sleep-request=")))
                .map(|s| ["--sleep-request".to_string(), num(s)])
        }
    };
    if let Some(pair) = add {
        for (i, a) in pair.into_iter().enumerate() {
            args.insert(i, a);
        }
    }
    args
}

/// The wait between two accounts of a posts check.
pub fn account_gap(site_id: u64, interval_secs: u64, accounts: usize) -> Duration {
    if !on() {
        return Duration::ZERO;
    }
    let st = state();
    let Some(p) = st.pacing.get(&pkey(Area::Posts, site_id)) else { return Duration::ZERO };
    if p.auto_gap {
        let per = interval_secs as f64 / accounts.max(1) as f64;
        let avg = [Op::PostsList, Op::PostsFast, Op::PostsFull]
            .iter()
            .filter_map(|op| st.series.get(&RowKey { area: Area::Posts, site_id, op: *op }.id()).and_then(Series::avg_secs))
            .fold(0.0, f64::max);
        return Duration::from_secs_f64((per - avg).clamp(0.0, 300.0));
    }
    Duration::from_secs(p.account_gap_secs.unwrap_or(0).min(3600))
}

// ---------------------------------------------------------------- reading and calibration

/// A copy of everything the Rates tab shows.
#[derive(Clone, Default)]
pub struct Snapshot {
    pub series: HashMap<String, Series>,
    pub pacing: HashMap<String, Pacing>,
    pub calib: HashMap<String, Calibration>,
    pub alerts: Vec<Alert>,
    pub inflight: Vec<InflightView>,
    pub downloads: Vec<DlView>,
    pub settings: RatesSettings,
}

pub fn snapshot() -> Snapshot {
    if !on() {
        return Snapshot::default();
    }
    let st = state();
    Snapshot {
        series: st.series.clone(),
        pacing: st.pacing.clone(),
        calib: st.calib.clone(),
        alerts: st.alerts.iter().cloned().collect(),
        inflight: st.inflight.values().map(|i| InflightView { key: i.key, subject: i.subject.clone(), secs: i.started.elapsed().as_secs_f64(), items: i.items }).collect(),
        downloads: download_views(&st),
        settings: st.settings.clone(),
    }
}

fn download_views(st: &State) -> Vec<DlView> {
    let now = now_secs();
    let mut views: Vec<DlView> = st
        .downloads
        .iter()
        .filter_map(|(id, log)| {
            let site_id = id.parse().ok()?;
            let count = |secs: u64| log.times.iter().filter(|t| **t + secs >= now).count() as u32;
            let max_hour = if log.wait_secs == 0 { 0 } else { (3600 / log.wait_secs) as u32 };
            Some(DlView { site_id, site: log.site.clone(), wait_secs: log.wait_secs, last_hour: count(3600), last_day: count(DL_KEEP_SECS), max_hour })
        })
        .collect();
    views.sort_by(|a, b| a.site.cmp(&b.site));
    views
}

pub fn set_calibration(key: &RowKey, c: Calibration) {
    let mut st = state();
    st.calib.insert(key.id(), c);
    save(&mut st);
}

/// Alerts raised since the Rates tab was last open.
pub fn unseen_alerts() -> usize {
    if !on() {
        return 0;
    }
    let st = state();
    st.alerts.iter().filter(|a| a.at >= st.alerts_seen).count()
}

/// Marks every alert so far as seen.
pub fn mark_alerts_seen() {
    if on() {
        state().alerts_seen = now_secs() + 1;
    }
}

pub fn clear_alerts() {
    let mut st = state();
    st.alerts.clear();
    st.dirty = true;
}

/// Forgets the learned history of one check.
pub fn clear_history(key: &RowKey) {
    let mut st = state();
    st.series.remove(&key.id());
    st.dirty = true;
}

/// A stable hash of a command's text, to tell when a calibration is out of date.
pub fn hash_text(text: &str) -> u64 {
    text.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

pub fn fmt_secs(s: f64) -> String {
    if s < 1.0 {
        format!("{:.0} ms", s * 1000.0)
    } else if s < 90.0 {
        format!("{s:.1} s")
    } else {
        format!("{:.1} min", s / 60.0)
    }
}

pub fn fmt_bytes(b: u64) -> String {
    let b = b as f64;
    if b < 1024.0 {
        format!("{b:.0} B")
    } else if b < 1024.0 * 1024.0 {
        format!("{:.1} KB", b / 1024.0)
    } else {
        format!("{:.1} MB", b / 1024.0 / 1024.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_changes_with_text() {
        assert_ne!(hash_text("--range 1-1"), hash_text("--post-range 1-1"));
        assert_eq!(hash_text("a"), hash_text("a"));
    }

    #[test]
    fn formats_sizes_and_times() {
        assert_eq!(fmt_bytes(512), "512 B");
        assert_eq!(fmt_bytes(2048), "2.0 KB");
        assert_eq!(fmt_secs(0.25), "250 ms");
        assert_eq!(fmt_secs(120.0), "2.0 min");
    }
}
