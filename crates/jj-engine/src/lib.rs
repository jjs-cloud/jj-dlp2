//! The engine: runs per-site checker workers and recorder processes for the settings it is handed.

// The names the modules below use for what comes from the lower crates.
use jj_core::{checkqueue, delay, procs};
use jj_foundation::{disabled, logfile, persist, settings, template};
#[cfg(test)]
use jj_foundation::sites;
#[cfg(all(test, unix))]
use jj_foundation::testutil;
use jj_model as api;

mod checker;
mod diagnose;
mod matcher;
pub mod exepath;
mod links;
pub mod pidfile;
pub mod plugins;
mod preflight;
pub mod rates;
mod recorder;
mod sampler;
pub mod verbose;

pub use matcher::Matcher;
pub use sampler::kill_tree;

use crate::api::*;
use crate::disabled::SettingsSwitch;
use checker::{CheckReport, LiveEntry, SiteSnapshot, SiteWorker, Slot};
use diagnose::Problem;
#[cfg(windows)]
pub use recorder::send_ctrl_c;
use recorder::{RecorderHandle, RecorderSpec, SharedTracked, Tracked};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
mod checks;
mod recording;
mod setup;

/// How long a recorder must run before its streamer's recording problem is cleared.
const HEALTHY_AFTER: std::time::Duration = std::time::Duration::from_secs(30);

/// Messages from engine background tasks back to the engine loop.
pub(crate) enum Internal {
    /// The result of a batched check of the site's streamers at one priority.
    CheckResult { site_id: SiteId, slot: Slot, urls: Vec<String>, started: u64, at: u64, result: Result<CheckReport, String> },
    /// The result of a `Command::QuickCheck` for one streamer.
    StreamerCheckResult { site_id: SiteId, streamer_id: StreamerId, started: u64, at: u64, result: Result<CheckReport, String> },
    /// A recorder's output said the stream is over and YouTube is processing it.
    PostLive { streamer_id: StreamerId, recorder: RecorderId },
    /// The streamer URL a running check is on now; `None` when it is between steps.
    CheckProgress { site_id: SiteId, slot: Slot, url: Option<String> },
    /// The group that has the website's turn while a worker waits for it; `None` when it stops waiting.
    Waiting { site_id: SiteId, slot: Slot, holder: Option<String> },
    RecorderGone(RecorderId),
    Log(String),
    /// An informational line from a recorder, logged once per live session.
    Note { streamer_id: StreamerId, text: String },
    /// A recorder has pattern matches waiting; sent once until they are taken.
    Matched(RecorderId),
    /// Output lines are waiting in the tail; sent once until they are taken.
    OutputReady,
    Preflight { report: preflight::Report, manual: bool },
}

/// True when a worker must run at once: its site settings or priority changed, not just its URLs.
fn needs_wake(cur: &SiteSnapshot, new: &SiteSnapshot) -> bool {
    cur.site != new.site || cur.priority != new.priority
}

/// Streamers in both lists that were unpaused and are not paused now.
fn streamers_to_recheck<'a>(old: &[Streamer], new: &'a [Streamer]) -> Vec<&'a Streamer> {
    new.iter()
        .filter(|n| !n.options.pause_checking)
        .filter(|n| old.iter().find(|o| o.id == n.id).is_some_and(|o| o.options.pause_checking))
        .collect()
}

/// Prevents a console window from flashing up on Windows.
pub fn hide_window(cmd: &mut tokio::process::Command) {
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000 | 0x0000_0200);
    #[cfg(not(windows))]
    let _ = cmd;
}

pub struct EngineParts {
    pub client: EngineClient,
    pub events: UnboundedReceiver<Event>,
    pub thread: std::thread::JoinHandle<()>,
}

/// Starts the engine on its own thread and runtime.
pub fn start(control: Control, settings: Settings, rules: SiteRules, tool_needs: ToolNeedsSource) -> EngineParts {
    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
    let (ev_tx, ev_rx) = mpsc::unbounded_channel();
    let thread = std::thread::Builder::new()
        .name("engine".into())
        .spawn(move || {
            let rt = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .expect("tokio runtime");
            rt.block_on(Engine::new(ev_tx, control, settings, rules, tool_needs).run(cmd_rx));
        })
        .expect("spawn engine thread");
    EngineParts { client: EngineClient::new(cmd_tx), events: ev_rx, thread }
}

/// Streamers whose check can't be trusted: all of them after a site-wide failure, else those an error line names.
fn failed_checks(report: &CheckReport, streamers: &[Streamer]) -> HashSet<StreamerId> {
    let all = || streamers.iter().map(|s| s.id).collect();
    if report.problem.is_some() && report.errors.is_empty() {
        return all();
    }
    let mut failed = HashSet::new();
    for e in &report.errors {
        let named: Vec<StreamerId> = match e.hint {
            Some(_) => Vec::new(),
            None => streamers.iter().filter(|s| checker::error_names(&e.line, &s.url)).map(|s| s.id).collect(),
        };
        if named.is_empty() {
            return all();
        }
        failed.extend(named);
    }
    failed
}

#[derive(Default)]
struct StreamState {
    live: bool,
    last_checked: Option<u64>,
    /// When the check that produced this state began; an older check never overwrites a newer one.
    checked_start: Option<u64>,
    entry: Option<LiveEntry>,
    /// The latest check could not be trusted for this streamer.
    check_failed: bool,
}

/// Recording health of one streamer during the current live session.
#[derive(Default)]
struct Health {
    issue: Option<String>,
    last_exit: Option<String>,
}

struct Engine {
    control: Control,
    /// Where the setup checks learn what the workloads outside the engine need.
    tool_needs: ToolNeedsSource,
    settings: Settings,
    checks: checker::Checks,
    /// Plugin states already logged.
    plugin_states: plugins::Reported,
    events: UnboundedSender<Event>,
    internal_tx: UnboundedSender<Internal>,
    internal_rx: Option<UnboundedReceiver<Internal>>,
    /// One worker per priority check group of a site, checking its streamers together.
    workers: HashMap<(SiteId, CheckPriority), SiteWorker>,
    /// One live-lane worker per site that has a live check interval, checking its live streamers.
    live_workers: HashMap<SiteId, SiteWorker>,
    recorders: HashMap<RecorderId, RecorderHandle>,
    states: HashMap<StreamerId, StreamState>,
    tracked: SharedTracked,
    output: OutputTail,
    shutting_down: bool,
    next_recorder_id: RecorderId,
    checker_overrides: HashMap<SiteId, String>,
    recorder_overrides: HashMap<StreamerId, String>,
    health: HashMap<StreamerId, Health>,
    site_problems: HashMap<SiteId, String>,
    session_notes: HashSet<(StreamerId, String)>,
    notices: Vec<Notice>,
    plugin_lines: Vec<String>,
    plugin_notices: HashMap<SiteId, Notice>,
    quick_queue: HashMap<SiteId, VecDeque<StreamerId>>,
    quick_running: HashSet<SiteId>,
    /// Streamers with a live probe waiting in the quick queue.
    probe_wanted: HashSet<StreamerId>,
    /// Streamers whose running quick check is a live probe.
    probe_running: HashSet<StreamerId>,
    /// The streamer each running check is on now.
    checking: HashMap<(SiteId, Slot), StreamerId>,
    /// The group that has the website's turn, for each priority check group that is waiting for it.
    waiting: HashMap<(SiteId, CheckPriority), String>,
    /// The priority check groups that have finished a check since they were created; others are not reported as waiting.
    started: HashSet<(SiteId, CheckPriority)>,
    /// How workers spawned by the current `sync_workers` time their first check.
    first_start: crate::delay::Start,
}

impl Engine {
    fn new(events: UnboundedSender<Event>, control: Control, mut settings: Settings, rules: SiteRules, tool_needs: ToolNeedsSource) -> Self {
        settings.strip_disabled();
        let (internal_tx, internal_rx) = mpsc::unbounded_channel();
        Self {
            control,
            tool_needs,
            settings,
            checks: checker::Checks { rules, links: Default::default() },
            plugin_states: Default::default(),
            events,
            internal_tx,
            internal_rx: Some(internal_rx),
            workers: HashMap::new(),
            live_workers: HashMap::new(),
            recorders: HashMap::new(),
            states: HashMap::new(),
            tracked: Arc::new(Mutex::new(HashMap::new())),
            output: OutputTail::default(),
            shutting_down: false,
            next_recorder_id: 1,
            checker_overrides: HashMap::new(),
            recorder_overrides: HashMap::new(),
            health: HashMap::new(),
            site_problems: HashMap::new(),
            session_notes: HashSet::new(),
            notices: Vec::new(),
            plugin_lines: Vec::new(),
            plugin_notices: HashMap::new(),
            quick_queue: HashMap::new(),
            quick_running: HashSet::new(),
            probe_wanted: HashSet::new(),
            probe_running: HashSet::new(),
            checking: HashMap::new(),
            waiting: HashMap::new(),
            started: HashSet::new(),
            first_start: crate::delay::Start::Now,
        }
    }

    async fn run(mut self, mut cmd_rx: UnboundedReceiver<Command>) {
        let mut internal_rx = self.internal_rx.take().expect("internal rx");
        sampler::spawn_sampler(self.tracked.clone(), self.events.clone(), self.internal_tx.clone());
        self.first_start = crate::delay::Start::at_launch(self.settings.startup_delay.live);
        self.sync_workers();
        self.first_start = crate::delay::Start::Now;
        self.start_preflight(false, None);
        let mut cmds_open = true;
        loop {
            tokio::select! {
                cmd = cmd_rx.recv(), if cmds_open => match cmd {
                    Some(c) => self.handle_command(c),
                    None => {
                        cmds_open = false;
                        self.begin_shutdown();
                    }
                },
                Some(msg) = internal_rx.recv() => self.handle_internal(msg),
                else => break,
            }
            if self.shutting_down && self.recorders.is_empty() {
                break;
            }
        }
        for (_, w) in self.workers.drain() {
            w.handle.abort();
        }
        for (_, w) in self.live_workers.drain() {
            w.handle.abort();
        }
        if self.recorders.is_empty() {
            pidfile::clear();
        }
    }

    fn emit(&self, ev: Event) {
        let _ = self.events.send(ev);
    }

    fn log(&self, msg: impl Into<String>) {
        self.emit(Event::Log(msg.into()));
    }

    fn alloc_recorder_id(&mut self) -> RecorderId {
        let id = self.next_recorder_id;
        self.next_recorder_id += 1;
        id
    }

    fn begin_shutdown(&mut self) {
        self.shutting_down = true;
        let ids: Vec<RecorderId> = self.recorders.keys().copied().collect();
        for id in ids {
            self.stop_recorder(id);
        }
    }

    fn handle_command(&mut self, cmd: Command) {
        match cmd {
            Command::Reload(settings) => self.reload(*settings),
            Command::ToolNeedsChanged(needs) => self.start_preflight(false, Some(needs)),
            Command::StartRecording { id } => self.start_recording(id, false),
            Command::StartSegment { id } => self.start_recording(id, true),
            Command::StopSegment { id } => self.stop_recorder(id),
            Command::StopRecording { id } => self.stop_streamer_recorders(id),
            Command::QuickCheck { id } => self.queue_quick_check(id),
            Command::LiveProbe { id } => {
                self.probe_wanted.insert(id);
                self.queue_quick_check(id);
            }
            Command::SetCheckerOverride { site_id, args } => {
                if !self.settings.sites.iter().any(|s| s.id == site_id) {
                    self.log(format!("checker override ignored: unknown site {site_id}"));
                    return;
                }
                set_or_clear(&mut self.checker_overrides, site_id, args);
                self.sync_workers();
            }
            Command::SetRecorderOverride { streamer_id, args } => {
                if !self.settings.streamers.iter().any(|s| s.id == streamer_id) {
                    self.log(format!("recorder override ignored: unknown streamer {streamer_id}"));
                    return;
                }
                set_or_clear(&mut self.recorder_overrides, streamer_id, args);
            }
            Command::Recheck => {
                let ids: Vec<StreamerId> = self.health.keys().copied().collect();
                for id in ids {
                    if let Some(h) = self.health.get_mut(&id) {
                        h.last_exit = None;
                        if h.issue.take().is_some() {
                            self.emit(Event::StreamerIssue { id, issue: None });
                        }
                    }
                }
                self.start_preflight(true, None);
            }
            Command::Shutdown => self.begin_shutdown(),
        }
    }

    /// Applies new settings: stops recorders for removed or disabled streamers and resyncs checkers.
    fn reload(&mut self, mut new: Settings) {
        new.strip_disabled();
        let kept: HashSet<StreamerId> = new
            .streamers
            .iter()
            .filter(|s| new.sites.iter().any(|x| x.id == s.site_id))
            .map(|s| s.id)
            .collect();
        let dropped: Vec<StreamerId> =
            self.settings.streamers.iter().map(|s| s.id).filter(|id| !kept.contains(id)).collect();
        for id in dropped {
            self.stop_streamer_recorders(id);
            self.states.remove(&id);
            self.health.remove(&id);
            self.session_notes.retain(|(sid, _)| *sid != id);
        }
        let known: HashSet<StreamerId> = self.settings.streamers.iter().map(|s| s.id).collect();
        let added: Vec<Streamer> = new.streamers.iter().filter(|s| kept.contains(&s.id) && !known.contains(&s.id)).cloned().collect();
        // A streamer whose worker does not exist yet is checked by that worker's first run instead.
        let first_run: HashSet<StreamerId> = added.iter().filter(|s| !self.has_worker(s)).map(|s| s.id).collect();
        // Unpaused or re-timed streamers get a one-streamer check, unless a new worker's first run covers them.
        let rechecks: Vec<StreamerId> =
            streamers_to_recheck(&self.settings.streamers, &new.streamers).into_iter().filter(|s| self.has_worker(s)).map(|s| s.id).collect();
        self.settings = new;
        self.checker_overrides.retain(|id, _| self.settings.sites.iter().any(|s| s.id == *id));
        self.recorder_overrides.retain(|id, _| self.settings.streamers.iter().any(|s| s.id == *id));
        self.site_problems.retain(|id, _| self.settings.sites.iter().any(|s| s.id == *id));
        self.sync_workers();
        self.clear_paused_states();
        self.sync_live_lanes();
        self.start_preflight(false, None);
        let streamers = self.settings.streamers.clone();
        for s in streamers.iter().filter(|s| kept.contains(&s.id)) {
            self.apply_recorder_options(s);
            self.follow_enabled(s.id);
            self.emit_status(s.id);
        }
        for s in added.iter().filter(|s| !first_run.contains(&s.id)) {
            self.queue_quick_check(s.id);
        }
        for id in rechecks {
            self.queue_quick_check(id);
        }
    }

    /// True when the worker that checks this streamer already exists.
    fn has_worker(&self, s: &Streamer) -> bool {
        self.workers.contains_key(&(s.site_id, s.options.priority))
    }

    /// Points a streamer's running recorders at the log files its options ask for, and at its site's
    /// current patterns.
    fn apply_recorder_options(&self, streamer: &Streamer) {
        let Some(site) = self.settings.sites.iter().find(|s| s.id == streamer.site_id) else { return };
        let path = |on: bool, kind: &str| on.then(|| logfile::stream_path(&site.name, &streamer.name, kind));
        let matcher = Arc::new(Matcher::of(site));
        for t in self.tracked.lock().unwrap().values_mut().filter(|t| t.streamer_id == streamer.id) {
            t.matcher = matcher.clone();
            *t.log_stdout.lock().unwrap() = path(streamer.options.log_stdout, "stdout");
            *t.log_stderr.lock().unwrap() = path(streamer.options.log_stderr, "stderr");
        }
    }

    fn handle_internal(&mut self, msg: Internal) {
        match msg {
            Internal::CheckResult { site_id, slot, urls, started, at, result } => {
                self.clear_checking(site_id, slot);
                if let Slot::Group(priority) = slot {
                    self.started.insert((site_id, priority));
                }
                self.on_check_result(site_id, &urls, started, at, result);
                self.sync_live_lanes();
            }
            Internal::CheckProgress { site_id, slot, url } => self.on_check_progress(site_id, slot, url),
            Internal::Waiting { site_id, slot, holder } => self.on_waiting(site_id, slot, holder),
            Internal::StreamerCheckResult { site_id, streamer_id, started, at, result } => {
                self.clear_checking(site_id, Slot::Quick);
                if self.probe_running.remove(&streamer_id) {
                    self.on_probe_result(streamer_id, started, at, result);
                } else {
                    self.on_streamer_check_result(streamer_id, started, at, result, "quick check");
                }
                self.sync_live_lanes();
                self.quick_running.remove(&site_id);
                self.pump_quick_checks(site_id);
            }
            Internal::PostLive { streamer_id, recorder } => self.on_post_live(streamer_id, recorder),
            Internal::Log(msg) => self.log(msg),
            Internal::Note { streamer_id, text } => {
                if self.session_notes.insert((streamer_id, text.clone())) {
                    let name = self.settings.streamers.iter().find(|s| s.id == streamer_id).map(|s| s.name.clone());
                    self.log(format!("{}: {text}", name.unwrap_or_default()));
                }
            }
            Internal::Matched(recorder) => {
                let waiting = self.tracked.lock().unwrap().get_mut(&recorder).map(|t| (t.streamer_id, std::mem::take(&mut t.matches)));
                self.emit_matches(recorder, waiting);
            }
            Internal::OutputReady => self.emit(Event::Output(self.output.clone())),
            Internal::Preflight { report, manual } => self.on_preflight(report, manual),
            Internal::RecorderGone(id) => {
                let streamer = self.recorders.remove(&id).map(|h| h.streamer_id);
                let done = self.tracked.lock().unwrap().remove(&id);
                let stopped = done.as_ref().is_some_and(|t| t.stopping);
                self.emit_matches(id, done.as_ref().map(|t| (t.streamer_id, t.matches.clone())));
                self.output.close(id);
                self.emit(Event::ProcessRemoved(id));
                if let (Some(sid), Some(t)) = (streamer, done) {
                    self.on_recorder_exit(sid, t);
                }
                if let Some(sid) = streamer {
                    if !stopped {
                        if let Some(st) = self.states.get_mut(&sid) {
                            st.live = false;
                        }
                    }
                    self.emit_status(sid);
                    if !self.recording(sid) {
                        self.emit(Event::RecordingEnded { id: sid });
                    }
                    self.sync_live_lanes();
                }
            }
        }
    }

    fn emit_matches(&self, recorder: RecorderId, waiting: Option<(StreamerId, Matches)>) {
        if let Some((id, matches)) = waiting.filter(|(_, m)| !m.is_empty()) {
            self.emit(Event::Matched { id, recorder, matches });
        }
    }

    fn site_name(&self, id: SiteId) -> String {
        self.settings.sites.iter().find(|s| s.id == id).map(|s| s.name.clone()).unwrap_or_default()
    }
}

fn set_or_clear<K: std::hash::Hash + Eq>(map: &mut HashMap<K, String>, key: K, value: Option<String>) {
    match value {
        Some(v) => {
            map.insert(key, v);
        }
        None => {
            map.remove(&key);
        }
    }
}

#[cfg(all(test, unix))]
mod e2e;
