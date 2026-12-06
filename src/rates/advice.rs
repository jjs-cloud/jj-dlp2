//! Builds the Rates rows from the configured sites and their history, and the findings and fixes shown with them.

use super::args::{self, Parsed, Tool};
use super::calibrate::ProbeSpec;
use super::cost::{self, Cost, CostCtx, Purpose, Risk, RiskKind, Sev};
use super::stats::*;
use super::store::{self, Area, Calibration, InflightView, Op, Pacing, RowKey, Snapshot};
use crate::engine::template;

/// Seconds a livestream check may run before it is stopped.
pub const LIVE_TIMEOUT_SECS: f64 = 300.0;
/// Seconds a posts listing may run before it is stopped.
pub const POSTS_TIMEOUT_SECS: f64 = 180.0;
/// Seconds one request is assumed to take until it is measured.
const DEFAULT_REQ_SECS: f64 = 0.8;
/// Streamers or accounts above which a burst of back-to-back requests is flagged.
const BURST_ITEMS: usize = 25;
/// Days without a post after which a TikTok account counts as dormant.
const DORMANT_DAYS: u64 = 21;

#[derive(Clone, Debug)]
pub struct LiveSiteIn {
    pub id: u64,
    pub name: String,
    pub site_key: String,
    pub url_template: String,
    pub exe: String,
    pub gallery_exe: String,
    pub checker_args: String,
    pub gallery_args: String,
    pub uses_gallery: bool,
    pub paused: bool,
    /// Check interval and enabled streamers of each group the site checks separately.
    pub groups: Vec<(u64, usize)>,
    pub sample_url: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ListerKind {
    YtDlp,
    Gallery,
    Other,
}

#[derive(Clone, Debug)]
pub struct AcctIn {
    pub name: String,
    pub last_post_at: Option<u64>,
}

#[derive(Clone, Debug)]
pub struct PostsSiteIn {
    pub id: u64,
    pub name: String,
    pub site_key: String,
    pub url_template: String,
    pub exe: String,
    pub gallery_exe: String,
    pub interval_secs: u64,
    pub lister: ListerKind,
    pub checker_args: String,
    pub gallery_args: String,
    pub gallery_fast_args: String,
    pub gallery_fast: bool,
    pub paused: bool,
    pub accounts: Vec<AcctIn>,
    pub sample_url: Option<String>,
    pub sample_gallery_url: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Inputs {
    pub live: Vec<LiveSiteIn>,
    pub posts: Vec<PostsSiteIn>,
    pub now: u64,
}

/// Which stored argument string an edit changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArgTarget {
    LiveChecker,
    LiveGallery,
    PostsChecker,
    PostsGallery,
    PostsGalleryFast,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Fix {
    SetPacing { area: Area, site_id: u64, pacing: Pacing },
    SetArgs { target: ArgTarget, site_id: u64, value: String },
    YoutubeVideosTab { site_id: u64 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub sev: Sev,
    pub title: String,
    pub detail: String,
    pub fix: Option<(String, Fix)>,
}

/// One option of a command with what it means and what it does here.
#[derive(Clone, Debug)]
pub struct OptNote {
    pub text: String,
    pub meaning: String,
    pub effect: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Status {
    Idle,
    Learning(usize),
    Ok,
    Slow,
    Large,
    TooMany,
    Timeout,
    Failing,
}

impl Status {
    pub fn label(self) -> String {
        match self {
            Status::Idle => "No runs yet".into(),
            Status::Learning(n) => format!("Learning ({n}/{MIN_SAMPLES})"),
            Status::Ok => "Normal".into(),
            Status::Slow => "Slower than baseline".into(),
            Status::Large => "Output larger than baseline".into(),
            Status::TooMany => "More entries than expected".into(),
            Status::Timeout => "Timed out".into(),
            Status::Failing => "Failing".into(),
        }
    }

    pub fn is_bad(self) -> bool {
        matches!(self, Status::Slow | Status::Large | Status::TooMany | Status::Timeout | Status::Failing)
    }
}

#[derive(Clone, Debug)]
pub struct RowStats {
    pub runs: usize,
    pub total: u64,
    pub failed: u64,
    pub timeouts: u64,
    pub avg_secs: Option<f64>,
    pub last: Option<RunRec>,
    pub secs: Baseline,
    pub bytes: Baseline,
    pub entries: Baseline,
    pub slowing: Option<f64>,
    pub status: Status,
    /// Requests per item of the newest measured run.
    pub meas_last: Option<f64>,
    /// The requests per item runs are judged against, and where it comes from.
    pub meas_base: Option<(f64, &'static str)>,
    /// Measured runs in a row above that baseline.
    pub streak: u32,
    /// Page script requests of the newest run that read them.
    pub scripts_last: u32,
    /// Runs that read page scripts in the last 24 hours.
    pub scripts_day: usize,
    /// Runs in 24 hours that may read page scripts before an alert is raised.
    pub scripts_limit: usize,
}

#[derive(Clone, Debug)]
pub struct Row {
    pub key: RowKey,
    pub site: String,
    pub platform: String,
    pub platform_label: String,
    pub check: String,
    pub per: &'static str,
    pub items: usize,
    pub interval_secs: u64,
    pub args: String,
    pub sample_url: String,
    pub tool: Tool,
    pub cost: Cost,
    pub opts: Vec<OptNote>,
    pub pacing: Pacing,
    pub stats: RowStats,
    pub running: Vec<InflightView>,
    pub per_item_secs: f64,
    pub per_request_secs: f64,
    pub run_secs: f64,
    pub period_secs: f64,
    pub req_per_run: (f64, f64),
    pub req_per_hour: (f64, f64),
    pub observed_per_hour: Option<f64>,
    pub findings: Vec<Finding>,
    pub calib: Option<Calibration>,
    pub calib_fresh: bool,
    pub probe: Option<ProbeSpec>,
}

impl Row {
    pub fn worst(&self) -> Option<Sev> {
        self.findings.iter().map(|f| f.sev).max()
    }
}

/// Per-option notes of a parsed command.
pub fn notes_for(parsed: &Parsed, cost: &Cost) -> Vec<OptNote> {
    let norm = |s: &str| s.replace("--option ", "-o ");
    parsed
        .opts
        .iter()
        .map(|o| {
            let text = o.text();
            let key = o.value.as_deref().and_then(|v| v.split_once('=')).map(|(k, _)| k.trim().to_string());
            let meaning = if o.flag == "-o" || o.flag == "--option" {
                key.as_deref().and_then(args::gdl_key_meaning).map(str::to_string)
            } else {
                args::meaning(parsed.tool, &o.flag).map(str::to_string)
            }
            .unwrap_or_else(|| "Not in the app's option catalog: its effect on requests is not counted.".into());
            let effect = cost.effects.iter().find(|(opt, _)| norm(opt) == norm(&text)).map(|(_, e)| e.clone());
            OptNote { text, meaning, effect }
        })
        .collect()
}

/// The cost and option notes of an arbitrary command, for the calculator.
pub fn calculate(tool: Tool, platform: &str, url: &str, text: &str, purpose: Purpose) -> (Cost, Vec<OptNote>) {
    let parsed = args::parse_str(tool, text);
    let cost = cost::estimate(&parsed, &CostCtx { platform: platform.to_string(), url: url.to_string(), purpose });
    let notes = notes_for(&parsed, &cost);
    (cost, notes)
}

fn expand(text: &str, url: &str) -> Vec<String> {
    template::tokenize(text).into_iter().map(|t| if t == "{urls}" { url.to_string() } else { t.replace("{url}", url) }).collect()
}

fn per_request(calib: Option<&Calibration>) -> f64 {
    match calib {
        Some(c) if c.error.is_none() && c.requests > 0 => ((c.secs - c.sleep_secs).max(0.05)) / c.requests as f64,
        _ => DEFAULT_REQ_SECS,
    }
}

fn stats_of(snap: &Snapshot, key: &RowKey, now: u64) -> (RowStats, Option<f64>) {
    let empty = Series::default();
    let s = snap.series.get(&key.id()).unwrap_or(&empty);
    let secs = s.baseline(Metric::Secs);
    let last = s.recs.back().cloned();
    let recent_flags = s.recs.iter().rev().take(3).fold(0u8, |a, r| a | r.flags);
    let (failed5, n5) = s.recent_failures(5);
    let status = if s.recs.is_empty() {
        Status::Idle
    } else if recent_flags & FLAG_TIMEOUT != 0 {
        Status::Timeout
    } else if recent_flags & FLAG_MANY != 0 {
        Status::TooMany
    } else if recent_flags & FLAG_BIG != 0 {
        Status::Large
    } else if recent_flags & FLAG_SLOW != 0 {
        Status::Slow
    } else if n5 >= 3 && failed5 * 5 >= n5 * 3 {
        Status::Failing
    } else if !secs.ready() {
        Status::Learning(secs.n)
    } else {
        Status::Ok
    };
    let (runs_hr, req_hr) = s.last_hour(now);
    let observed = (runs_hr > 0).then_some(req_hr);
    let stats = RowStats {
        runs: s.recs.len(),
        total: s.total_runs,
        failed: s.total_failed,
        timeouts: s.total_timeouts,
        avg_secs: s.avg_secs(),
        last,
        secs,
        bytes: s.baseline(Metric::Bytes),
        entries: s.baseline(Metric::Entries),
        slowing: s.slowing(),
        status,
        meas_last: s.last_measured(),
        meas_base: store::req_baseline(s, snap.calib.get(&key.id())),
        streak: s.streak,
        scripts_last: s.scripts_last,
        scripts_day: s.scripts_in_day(now),
        scripts_limit: snap.settings.script_runs_limit as usize,
    };
    (stats, observed)
}

/// What a row needs to be built.
struct Spec {
    key: RowKey,
    site: String,
    site_key: String,
    check: &'static str,
    per: &'static str,
    items: usize,
    args: String,
    target: ArgTarget,
    sample_url: String,
    purpose: Purpose,
    exe: String,
    paused: bool,
}

struct Core {
    spec: Spec,
    parsed: Parsed,
    cost: Cost,
    platform: String,
    platform_label: String,
    stats: RowStats,
    observed: Option<f64>,
    calib: Option<Calibration>,
    per_request: f64,
    per_item: f64,
}

fn core(spec: Spec, snap: &Snapshot, now: u64) -> Core {
    let parsed = args::parse_str(spec.key.op.tool(), &spec.args);
    let (platform, platform_label) = cost::platform_of(&spec.sample_url, &spec.site_key);
    let cost = cost::estimate(&parsed, &CostCtx { platform: platform.clone(), url: spec.sample_url.clone(), purpose: spec.purpose });
    let (stats, observed) = stats_of(snap, &spec.key, now);
    let calib = snap.calib.get(&spec.key.id()).cloned();
    let per_request = per_request(calib.as_ref());
    let per_item = stats.avg_secs.unwrap_or_else(|| cost.est_secs(per_request));
    Core { spec, parsed, cost, platform, platform_label, stats, observed, calib, per_request, per_item }
}

fn probe_for(c: &Core) -> Option<ProbeSpec> {
    if c.spec.items == 0 && c.spec.key.area == Area::Live && c.spec.key.op == Op::LiveBatch {
        return None;
    }
    let tool = c.spec.key.op.tool();
    let tokens = store::paced_args(c.spec.key.area, c.spec.key.site_id, tool, expand(&c.spec.args, &c.spec.sample_url));
    Some(ProbeSpec { key: c.spec.key, tool, exe: c.spec.exe.clone(), args: tokens, subject: c.spec.sample_url.clone(), args_hash: store::hash_text(&c.spec.args) })
}

#[allow(clippy::too_many_arguments)]
fn finish_row(c: Core, snap: &Snapshot, period_secs: f64, run_secs: f64, req_run: (f64, f64), req_hour: (f64, f64), accounts: &[AcctIn], interval: u64) -> Row {
    let pacing = snap.pacing.get(&format!("{}:{}", c.spec.key.area.slug(), c.spec.key.site_id)).cloned().unwrap_or_default();
    let running = snap.inflight.iter().filter(|i| i.key == c.spec.key).cloned().collect();
    let calib_fresh = c.calib.as_ref().is_some_and(|k| k.args_hash == store::hash_text(&c.spec.args));
    let probe = probe_for(&c);
    let opts = notes_for(&c.parsed, &c.cost);
    let mut row = Row {
        key: c.spec.key,
        site: c.spec.site.clone(),
        platform: c.platform,
        platform_label: c.platform_label,
        check: c.spec.check.to_string(),
        per: c.spec.per,
        items: c.spec.items,
        interval_secs: interval,
        args: c.spec.args.clone(),
        sample_url: c.spec.sample_url.clone(),
        tool: c.spec.key.op.tool(),
        cost: c.cost,
        opts,
        pacing,
        stats: c.stats,
        running,
        per_item_secs: c.per_item,
        per_request_secs: c.per_request,
        run_secs,
        period_secs,
        req_per_run: req_run,
        req_per_hour: req_hour,
        observed_per_hour: c.observed,
        findings: Vec::new(),
        calib: c.calib,
        calib_fresh,
        probe,
    };
    row.findings = findings(&row, &c.spec, accounts);
    row
}

/// Builds every row from the configuration and the learned history.
pub fn build_rows(inp: &Inputs, snap: &Snapshot) -> Vec<Row> {
    let mut rows = Vec::new();
    for site in &inp.live {
        rows.extend(live_rows(site, snap, inp.now));
    }
    for site in &inp.posts {
        rows.extend(posts_rows(site, snap, inp.now));
    }
    rows.sort_by(|a, b| a.platform_label.cmp(&b.platform_label).then(a.site.cmp(&b.site)).then(a.key.cmp(&b.key)));
    rows
}

fn sample_or(url: &Option<String>, template: &str) -> String {
    url.clone().unwrap_or_else(|| template.replace("{username}", "example"))
}

fn live_rows(site: &LiveSiteIn, snap: &Snapshot, now: u64) -> Vec<Row> {
    let items: usize = site.groups.iter().map(|g| g.1).sum();
    let sample = sample_or(&site.sample_url, &site.url_template);
    let main_interval = site.groups.iter().map(|g| g.0).max().unwrap_or(0);
    let mut out = Vec::new();
    let mut specs = Vec::new();
    if site.uses_gallery {
        specs.push((Op::LiveListing, site.gallery_args.clone(), ArgTarget::LiveGallery, Purpose::Listing, "Broadcast listing", items));
        specs.push((Op::LiveBatch, site.checker_args.clone(), ArgTarget::LiveChecker, Purpose::LiveCheck, "Broadcast check (only when a link is found)", 0));
    } else {
        specs.push((Op::LiveBatch, site.checker_args.clone(), ArgTarget::LiveChecker, Purpose::LiveCheck, "Livestream check", items));
    }
    for (op, args_text, target, purpose, check, n) in specs {
        let spec = Spec {
            key: RowKey { area: Area::Live, site_id: site.id, op },
            site: site.name.clone(),
            site_key: site.site_key.clone(),
            check,
            per: "streamer",
            items: n,
            args: args_text,
            target,
            sample_url: sample.clone(),
            purpose,
            exe: if op.tool() == Tool::GalleryDl { site.gallery_exe.clone() } else { site.exe.clone() },
            paused: site.paused,
        };
        let c = core(spec, snap, now);
        let (mut runs_hr, mut req_hr_mid, mut run_total, mut period_main) = (0.0, 0.0, 0.0, 0.0);
        for (interval, group_items) in &site.groups {
            let n = if c.spec.items == 0 { 0 } else { *group_items };
            let run = c.per_item * n as f64;
            let period = *interval as f64 + run;
            if n > 0 && period > 0.0 {
                runs_hr += 3600.0 / period;
                req_hr_mid += 3600.0 / period * n as f64;
            }
            if *interval == main_interval {
                period_main = period;
                run_total = run;
            }
        }
        let _ = runs_hr;
        let n = c.spec.items as f64;
        let req_run = (c.cost.lo as f64 * n, c.cost.hi as f64 * n);
        let req_hour = (req_hr_mid * c.cost.lo as f64, req_hr_mid * c.cost.hi as f64);
        out.push(finish_row(c, snap, period_main, run_total, req_run, req_hour, &[], main_interval));
    }
    out
}

fn posts_rows(site: &PostsSiteIn, snap: &Snapshot, now: u64) -> Vec<Row> {
    let n = site.accounts.len();
    if n == 0 || site.lister == ListerKind::Other {
        return Vec::new();
    }
    let template_url = site.url_template.replace("{username}", "example");
    let yt_url = sample_or(&site.sample_url, &template_url);
    let gdl_url = sample_or(&site.sample_gallery_url, &template_url);
    let mut specs: Vec<(Op, String, ArgTarget, String)> = Vec::new();
    match site.lister {
        ListerKind::YtDlp => specs.push((Op::PostsList, site.checker_args.clone(), ArgTarget::PostsChecker, yt_url)),
        ListerKind::Gallery => {
            if site.gallery_fast && !site.gallery_fast_args.trim().is_empty() {
                specs.push((Op::PostsFast, site.gallery_fast_args.clone(), ArgTarget::PostsGalleryFast, gdl_url.clone()));
            }
            specs.push((Op::PostsFull, site.gallery_args.clone(), ArgTarget::PostsGallery, gdl_url));
        }
        ListerKind::Other => {}
    }
    let has_fast = specs.iter().any(|s| s.0 == Op::PostsFast);
    let mut cores: Vec<(Core, f64)> = Vec::new();
    for (op, args_text, target, url) in specs {
        let spec = Spec {
            key: RowKey { area: Area::Posts, site_id: site.id, op },
            site: site.name.clone(),
            site_key: site.site_key.clone(),
            check: op.label(),
            per: "account",
            items: n,
            args: args_text,
            target,
            sample_url: url,
            purpose: Purpose::Listing,
            exe: if op.tool() == Tool::GalleryDl { site.gallery_exe.clone() } else { site.exe.clone() },
            paused: site.paused,
        };
        cores.push((core(spec, snap, now), 1.0));
    }
    if has_fast {
        let fast_total = cores.iter().find(|c| c.0.spec.key.op == Op::PostsFast).map_or(0, |c| c.0.stats.total);
        let full_total = cores.iter().find(|c| c.0.spec.key.op == Op::PostsFull).map_or(0, |c| c.0.stats.total);
        let freq = if fast_total >= 5 { (full_total as f64 / fast_total as f64).min(1.0) } else { 0.1 };
        for c in cores.iter_mut().filter(|c| c.0.spec.key.op == Op::PostsFull) {
            c.1 = freq;
        }
    }
    let gap = store::account_gap(site.id, site.interval_secs, n).as_secs_f64();
    let per_account: f64 = cores.iter().map(|(c, f)| c.per_item * f).sum();
    let cycle = per_account * n as f64 + gap * (n.saturating_sub(1)) as f64;
    let period = site.interval_secs as f64 + cycle;
    let cycles_hr = if period > 0.0 { 3600.0 / period } else { 0.0 };
    let mut out = Vec::new();
    for (c, freq) in cores {
        let runs = n as f64 * freq;
        let req_run = (c.cost.lo as f64 * runs, c.cost.hi as f64 * runs);
        let req_hour = (req_run.0 * cycles_hr, req_run.1 * cycles_hr);
        out.push(finish_row(c, snap, period, cycle, req_run, req_hour, &site.accounts, site.interval_secs));
    }
    out
}

// ---------------------------------------------------------------- findings

fn merge_pacing(base: &Pacing, f: impl FnOnce(&mut Pacing)) -> Pacing {
    let mut p = base.clone();
    f(&mut p);
    p
}

fn timeout_secs(row: &Row) -> f64 {
    if row.key.area == Area::Live { LIVE_TIMEOUT_SECS } else { POSTS_TIMEOUT_SECS }
}

fn findings(row: &Row, spec: &Spec, accounts: &[AcctIn]) -> Vec<Finding> {
    let mut out = Vec::new();
    let has_post_ignored = row.cost.risks.iter().any(|r| r.kind == RiskKind::PostRangeIgnored);
    for risk in &row.cost.risks {
        if has_post_ignored && risk.kind == RiskKind::Unbounded {
            continue;
        }
        out.push(risk_finding(risk, row, spec));
    }
    out.extend(measured_findings(row));
    out.extend(timing_findings(row));
    out.extend(pacing_findings(row, spec, accounts));
    if row.key.op == Op::PostsList && row.platform == "tiktok" {
        out.extend(dormant_finding(accounts));
    }
    out.extend(calibration_findings(row));
    if !row.cost.known {
        out.push(Finding { sev: Sev::Info, title: "No extractor model for this site".into(), detail: "The request counts here are assumptions. Run Calibrate to count the real requests.".into(), fix: None });
    }
    out.sort_by(|a, b| b.sev.cmp(&a.sev));
    out
}

fn risk_finding(risk: &Risk, row: &Row, spec: &Spec) -> Finding {
    let text = &spec.args;
    let site_id = row.key.site_id;
    let edit = |label: &str, value: String| Some((label.to_string(), Fix::SetArgs { target: spec.target, site_id, value }));
    let fast = spec.target == ArgTarget::PostsGalleryFast;
    let parsed = args::parse_str(row.tool, text);
    let (title, fix) = match risk.kind {
        RiskKind::Downloads => {
            let mut value = args::remove_option(text, &["--no-simulate"], false);
            if !args::parse_str(row.tool, &value).lists_only() {
                value = args::insert_before_target(&value, "--dump-json");
            }
            ("The command may download files", edit("Make it list only (--dump-json)", value))
        }
        RiskKind::Unbounded => match row.tool {
            Tool::GalleryDl => ("No limit on the listing", edit(if fast { "Limit to 1 file (--range 1-1)" } else { "Limit to 5 files (--range 1-5)" }, args::insert_before_target(text, if fast { "--range 1-1" } else { "--range 1-5" }))),
            Tool::YtDlp => ("No limit on the listing", None),
        },
        RiskKind::NoPlaylistEnd => ("No limit on the listing", edit("Limit to 5 entries (--playlist-end 5)", args::insert_before_target(text, "--playlist-end 5"))),
        RiskKind::PostRangeIgnored => {
            let v = parsed.value(&["--post-range"]).unwrap_or("1-5").to_string();
            let _ = v;
            ("--post-range does nothing on this site", edit("Use --range instead", args::replace_token(text, "--post-range", "--range")))
        }
        RiskKind::PostRangePartial => {
            let v = parsed.value(&["--post-range"]).unwrap_or("1-5").to_string();
            ("--post-range may not limit this site", edit("Also add --range", args::insert_before_target(text, &format!("--range {v}"))))
        }
        RiskKind::RangeLarge => ("Large range", None),
        RiskKind::SleepBelowDefault => ("Wait shorter than the built-in one", edit("Remove --sleep-request", args::remove_option(text, &["--sleep-request"], true))),
        RiskKind::IncludeBroad => {
            let rewritten: Vec<String> = template::tokenize(text).into_iter().map(|t| if t.starts_with("include=") { "include=posts".to_string() } else { t }).collect();
            let fix = if text.contains("include=") { edit("List posts only", args::join(&rewritten)) } else { None };
            ("Many Instagram parts are listed", fix)
        }
        RiskKind::ProfileTimelines => ("Two X timelines are read", edit("Use the /tweets timeline", args::replace_token(text, "{url}", "{url}/tweets"))),
        RiskKind::NotFlat => ("Every listed video is fully opened", edit("Add --flat-playlist", args::insert_before_target(text, "--flat-playlist"))),
        RiskKind::PlaylistEndLarge => ("Large playlist limit", None),
        RiskKind::WaitForVideo => ("The check waits for videos", edit("Remove --wait-for-video", args::remove_option(text, &["--wait-for-video"], true))),
        RiskKind::WriteExtras => (
            "Extra files are written",
            edit(
                "Remove the --write options",
                args::remove_option(text, &["--write-thumbnail", "--write-all-thumbnails", "--write-info-json", "--write-subs", "--write-auto-subs", "--write-comments", "--write-description"], false),
            ),
        ),
        RiskKind::RetriesHigh => ("Many retries", None),
        RiskKind::YoutubeRootTabs => ("The channel URL opens three tabs", Some(("Use the Videos tab (3 requests to 1)".to_string(), Fix::YoutubeVideosTab { site_id }))),
        RiskKind::Unknown => ("Option not counted", None),
    };
    Finding { sev: risk.sev, title: title.to_string(), detail: risk.text.clone(), fix }
}

fn measured_findings(row: &Row) -> Vec<Finding> {
    let mut out = Vec::new();
    let s = &row.stats;
    if let Some(last) = &s.last {
        if last.flags & FLAG_TIMEOUT != 0 {
            out.push(Finding { sev: Sev::High, title: "The last run timed out".into(), detail: format!("It was stopped after {}. {} timeouts so far.", store::fmt_secs(last.secs as f64), s.timeouts), fix: None });
        }
    }
    if s.status == Status::Failing {
        out.push(Finding { sev: Sev::Warn, title: "Most recent runs failed".into(), detail: "Repeated failures can mean the site is rate-limiting this IP or the login expired. Check the Log tab.".into(), fix: None });
    }
    if let Some(r) = s.slowing {
        if r >= 1.5 {
            out.push(Finding { sev: Sev::Warn, title: "Checks are getting slower".into(), detail: format!("The last 5 runs took {r:.1}x the older baseline ({} per item). A site that slows you down is often throttling you.", store::fmt_secs(s.secs.median)), fix: None });
        }
    }
    for run in &row.running {
        let expected = s.secs.limit * run.items.max(1) as f64;
        if s.secs.ready() && run.secs > expected {
            out.push(Finding { sev: Sev::Warn, title: "Running longer than the baseline allows".into(), detail: format!("{} has run for {}; the limit learned from earlier runs is {}.", run.subject, store::fmt_secs(run.secs), store::fmt_secs(expected)), fix: None });
        }
    }
    out
}

fn timing_findings(row: &Row) -> Vec<Finding> {
    let mut out = Vec::new();
    let limit = timeout_secs(row);
    let per_run = if row.key.area == Area::Live { row.per_item_secs * row.items as f64 } else { row.per_item_secs };
    if per_run >= limit * 0.9 {
        out.push(Finding { sev: Sev::High, title: "Runs are about to hit the time limit".into(), detail: format!("One run takes about {} and is stopped after {}.", store::fmt_secs(per_run), store::fmt_secs(limit)), fix: None });
    } else if per_run >= limit * 0.6 {
        out.push(Finding { sev: Sev::Warn, title: "Runs use most of the time limit".into(), detail: format!("One run takes about {} and is stopped after {}.", store::fmt_secs(per_run), store::fmt_secs(limit)), fix: None });
    }
    if row.key.area == Area::Posts && row.run_secs > row.interval_secs as f64 && row.interval_secs > 0 {
        out.push(Finding {
            sev: Sev::Info,
            title: "A full round takes longer than the interval".into(),
            detail: format!("Checking every account takes about {}, so each account is re-checked about every {}, not every {}.", store::fmt_secs(row.run_secs), store::fmt_secs(row.period_secs), store::fmt_secs(row.interval_secs as f64)),
            fix: None,
        });
    }
    out
}

fn pacing_findings(row: &Row, spec: &Spec, accounts: &[AcctIn]) -> Vec<Finding> {
    let mut out = Vec::new();
    let site_id = row.key.site_id;
    let area = row.key.area;
    let explicit = row.cost.sleep_lo > 0.0 || row.cost.sleep_hi > 0.0;
    let builtin = row.platform == "instagram" && row.tool == Tool::GalleryDl;
    if spec.paused || row.items == 0 {
        return out;
    }
    match (area, row.tool) {
        (Area::Live, Tool::YtDlp) if row.items >= BURST_ITEMS && !explicit && row.pacing.ytdlp_sleep.is_none() => {
            let per_item_req = row.cost.mid().max(1.0);
            let fits = |wait: f64| row.items as f64 * per_item_req * (row.per_request_secs + wait) <= LIVE_TIMEOUT_SECS * 0.8;
            let pick = [1.0, 0.5].into_iter().find(|w| fits(*w));
            match pick {
                Some(w) => out.push(Finding {
                    sev: Sev::Info,
                    title: format!("{} streamers are checked back to back", row.items),
                    detail: format!("They are sent with no pause between them. A {w} s wait between requests keeps the check within the time limit."),
                    fix: Some((format!("Wait {w} s between requests"), Fix::SetPacing { area, site_id, pacing: merge_pacing(&row.pacing, |p| p.ytdlp_sleep = Some(w)) })),
                }),
                None => out.push(Finding {
                    sev: Sev::Warn,
                    title: format!("{} streamers are checked back to back", row.items),
                    detail: "Any wait long enough to matter would push this check past its time limit. Give some streamers their own interval to split them into separate checks.".into(),
                    fix: None,
                }),
            }
        }
        (Area::Live, Tool::GalleryDl) | (Area::Posts, Tool::GalleryDl) if row.platform == "twitter" && row.items >= 5 && !explicit && row.pacing.gallery_sleep.is_none() && !builtin => {
            out.push(Finding {
                sev: Sev::Info,
                title: "X has no built-in wait between requests".into(),
                detail: format!("{} accounts are listed back to back. A short wait lowers the chance of a rate limit.", row.items),
                fix: Some(("Wait 1.5 s between requests".into(), Fix::SetPacing { area, site_id, pacing: merge_pacing(&row.pacing, |p| p.gallery_sleep = Some(1.5)) })),
            });
        }
        _ => {}
    }
    if area == Area::Posts && accounts.len() >= 3 && row.pacing.account_gap_secs.is_none() && !row.pacing.auto_gap {
        let burst = accounts.len() as f64 * row.cost.mid();
        if burst >= 12.0 && !builtin {
            let spread = row.interval_secs as f64 >= accounts.len() as f64 * 20.0;
            let (label, p) = if spread {
                ("Spread the accounts over the interval".to_string(), merge_pacing(&row.pacing, |p| p.auto_gap = true))
            } else {
                ("Wait 5 s between accounts".to_string(), merge_pacing(&row.pacing, |p| p.account_gap_secs = Some(5)))
            };
            out.push(Finding {
                sev: Sev::Info,
                title: format!("{} accounts are checked back to back", accounts.len()),
                detail: format!("About {burst:.0} requests go out in one burst each round with no pause between accounts."),
                fix: Some((label, Fix::SetPacing { area, site_id, pacing: p })),
            });
        }
    }
    out
}

fn dormant_finding(accounts: &[AcctIn]) -> Option<Finding> {
    let now = crate::api::now_secs();
    let mut old: Vec<(&str, u64)> = accounts.iter().filter_map(|a| a.last_post_at.map(|t| (a.name.as_str(), now.saturating_sub(t) / 86_400))).filter(|(_, d)| *d >= DORMANT_DAYS).collect();
    if old.is_empty() {
        return None;
    }
    old.sort_by(|a, b| b.1.cmp(&a.1));
    let extra: u64 = old.iter().map(|(_, d)| (d / 7).min(40)).sum();
    let names: Vec<String> = old.iter().take(5).map(|(n, d)| format!("@{n} ({d} days)")).collect();
    Some(Finding {
        sev: Sev::Warn,
        title: format!("{} TikTok account(s) have not posted for weeks", old.len()),
        detail: format!("TikTok is walked back one week per request until posts are found, so these cost about {extra} extra requests every check: {}. Consider disabling them or checking them less often.", names.join(", ")),
        fix: None,
    })
}

fn calibration_findings(row: &Row) -> Vec<Finding> {
    let mut out = Vec::new();
    let Some(k) = &row.calib else { return out };
    if let Some(e) = &k.error {
        out.push(Finding { sev: Sev::Warn, title: "The last calibration failed".into(), detail: e.clone(), fix: None });
        return out;
    }
    if !row.calib_fresh {
        out.push(Finding { sev: Sev::Info, title: "The options changed since the last calibration".into(), detail: "Calibrate again to measure the new options.".into(), fix: None });
        return out;
    }
    let (lo, hi) = (row.cost.lo as f64, row.cost.hi as f64);
    let measured = k.requests as f64;
    if !row.cost.unbounded && measured > hi * 2.0 + 2.0 {
        out.push(Finding {
            sev: Sev::High,
            title: "The command makes far more requests than its options should".into(),
            detail: format!("Calibration counted {} requests; the options account for {}-{}. A wrong or ignored option is the usual cause.", k.requests, row.cost.lo, row.cost.hi),
            fix: None,
        });
    } else if measured > hi + 1.0 {
        out.push(Finding { sev: Sev::Warn, title: "More requests than modelled".into(), detail: format!("Calibration counted {} requests; the model expected {}-{}.", k.requests, row.cost.lo, row.cost.hi), fix: None });
    } else if measured + 1.0 < lo {
        out.push(Finding { sev: Sev::Info, title: "Fewer requests than modelled".into(), detail: format!("Calibration counted {} requests; the model expected {}-{}.", k.requests, row.cost.lo, row.cost.hi), fix: None });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn posts_site(args: &str) -> PostsSiteIn {
        PostsSiteIn {
            id: 1,
            name: "Snapchat".into(),
            site_key: "snapchat".into(),
            url_template: "https://www.snapchat.com/@{username}".into(),
            exe: "yt-dlp".into(),
            gallery_exe: "gallery-dl".into(),
            interval_secs: 900,
            lister: ListerKind::Gallery,
            checker_args: String::new(),
            gallery_args: args.into(),
            gallery_fast_args: String::new(),
            gallery_fast: false,
            paused: false,
            accounts: vec![AcctIn { name: "a".into(), last_post_at: None }],
            sample_url: None,
            sample_gallery_url: Some("https://www.snapchat.com/@a".into()),
        }
    }

    #[test]
    fn wrong_range_option_is_a_problem_with_a_fix() {
        let inp = Inputs { live: vec![], posts: vec![posts_site("--cookies-from-browser firefox --dump-json --post-range 1-1 {url}")], now: 0 };
        let rows = build_rows(&inp, &Snapshot::default());
        assert_eq!(rows.len(), 1);
        let f = rows[0].findings.iter().find(|f| f.title.contains("--post-range")).expect("finding");
        assert_eq!(f.sev, Sev::High);
        match &f.fix {
            Some((_, Fix::SetArgs { value, .. })) => assert!(value.contains("--range 1-1") && !value.contains("--post-range")),
            other => panic!("unexpected fix {other:?}"),
        }
    }

    #[test]
    fn correct_options_have_no_problem() {
        let inp = Inputs { live: vec![], posts: vec![posts_site("--cookies-from-browser firefox --dump-json --range 1-1 {url}")], now: 0 };
        let rows = build_rows(&inp, &Snapshot::default());
        assert!(rows[0].findings.iter().all(|f| f.sev < Sev::High));
        assert_eq!(rows[0].cost.lo, 1);
    }
}
