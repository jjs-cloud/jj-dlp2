//! The engine: owns settings, per-site checker workers and recorder processes.

mod broadcast;
mod checker;
mod diagnose;
pub(crate) mod exepath;
pub(crate) mod logfile;
pub(crate) mod pidfile;
pub(crate) mod plugins;
mod preflight;
pub(crate) mod rates;
mod recorder;
mod sampler;
pub(crate) mod template;
pub(crate) mod verbose;

use crate::api::*;
use crate::settings;
use checker::{CheckReport, LiveEntry, SiteSnapshot, SiteWorker, Slot};
use diagnose::Problem;
#[cfg(windows)]
pub(crate) use recorder::send_ctrl_c;
use recorder::{RecorderHandle, RecorderSpec, SharedTracked, Tracked};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};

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
    /// One line of a recorder's output, sent only when the site has output forwarding on.
    Line { streamer_id: StreamerId, recorder: RecorderId, text: String, _slot: recorder::QueueSlot },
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
pub(crate) fn hide_window(cmd: &mut tokio::process::Command) {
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
pub fn start(control: Control, tool_needs: ToolNeedsSource) -> EngineParts {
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
            rt.block_on(Engine::new(ev_tx, control, tool_needs).run(cmd_rx));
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
    fn new(events: UnboundedSender<Event>, control: Control, tool_needs: ToolNeedsSource) -> Self {
        let (internal_tx, internal_rx) = mpsc::unbounded_channel();
        Self {
            control,
            tool_needs,
            settings: {
                let mut s = settings::load();
                s.strip_disabled();
                s
            },
            events,
            internal_tx,
            internal_rx: Some(internal_rx),
            workers: HashMap::new(),
            live_workers: HashMap::new(),
            recorders: HashMap::new(),
            states: HashMap::new(),
            tracked: Arc::new(Mutex::new(HashMap::new())),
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
            pidfile::update(std::iter::empty());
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
            Command::Reload => self.reload(),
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

    /// Applies the config files: stops recorders for removed or disabled streamers and resyncs checkers.
    fn reload(&mut self) {
        let new = match settings::try_load() {
            Ok(mut s) => {
                s.strip_disabled();
                s
            }
            Err(e) => {
                self.log(format!("reload failed, keeping current settings: {e}"));
                return;
            }
        };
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
            self.apply_log_options(s);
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

    /// Points a streamer's running recorders at the log files its options currently ask for.
    fn apply_log_options(&self, streamer: &Streamer) {
        let Some(site) = self.settings.sites.iter().find(|s| s.id == streamer.site_id) else { return };
        let path = |on: bool, kind: &str| on.then(|| logfile::stream_path(&site.name, &streamer.name, kind));
        for t in self.tracked.lock().unwrap().values().filter(|t| t.streamer_id == streamer.id) {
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
            Internal::Line { streamer_id, recorder, text, .. } => self.emit(Event::Output { id: streamer_id, recorder, line: text }),
            Internal::Preflight { report, manual } => self.on_preflight(report, manual),
            Internal::RecorderGone(id) => {
                let streamer = self.recorders.remove(&id).map(|h| h.streamer_id);
                let done = self.tracked.lock().unwrap().remove(&id);
                let stopped = done.as_ref().is_some_and(|t| t.stopping);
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
                    self.sync_live_lanes();
                }
            }
        }
    }

    /// Marks streamers with paused checking that are not recording as offline, so a stale live state cannot start a recording.
    fn clear_paused_states(&mut self) {
        let paused: Vec<StreamerId> = self.settings.streamers.iter().filter(|s| s.options.pause_checking).map(|s| s.id).collect();
        for id in paused {
            let recording = self.recording(id);
            let Some(st) = self.states.get_mut(&id).filter(|st| st.live && !recording) else { continue };
            st.live = false;
            st.entry = None;
            self.emit_status(id);
        }
    }

    /// Creates, updates and removes the per-site, per-priority workers to match the settings.
    fn sync_workers(&mut self) {
        let wanted: HashSet<(SiteId, CheckPriority)> = self
            .settings
            .sites
            .iter()
            .flat_map(|site| CheckPriority::ALL.into_iter().map(move |p| (site.id, p)))
            .filter(|(site_id, p)| self.settings.streamers.iter().any(|s| s.site_id == *site_id && s.options.priority == *p))
            .collect();
        let before = self.checking.len();
        self.checking.retain(|(site_id, _), _| self.settings.sites.iter().any(|s| s.id == *site_id));
        if self.checking.len() != before {
            self.emit_checking();
        }
        self.started.retain(|key| wanted.contains(key));
        let before = self.waiting.len();
        self.waiting.retain(|key, _| wanted.contains(key));
        if self.waiting.len() != before {
            self.emit_waiting();
        }
        let stale: Vec<(SiteId, CheckPriority)> = self.workers.keys().copied().filter(|k| !wanted.contains(k)).collect();
        for key in stale {
            if let Some(w) = self.workers.remove(&key) {
                w.handle.abort();
            }
            self.clear_checking(key.0, Slot::Group(key.1));
        }
        for (site_id, priority) in wanted {
            let Some(site) = self.settings.sites.iter().find(|x| x.id == site_id) else { continue };
            let snap = self.snapshot_for(site, Slot::Group(priority));
            Self::sync_worker(&mut self.workers, (site_id, priority), snap, &self.internal_tx, self.first_start);
        }
        self.sync_live_workers();
    }

    /// Creates, updates and removes the live-lane workers of the sites that have a live check interval.
    fn sync_live_workers(&mut self) {
        let wanted: HashSet<SiteId> = self
            .settings
            .sites
            .iter()
            .filter(|site| site.live_interval().is_some() && self.settings.streamers.iter().any(|s| s.site_id == site.id))
            .map(|site| site.id)
            .collect();
        let stale: Vec<SiteId> = self.live_workers.keys().copied().filter(|id| !wanted.contains(id)).collect();
        for id in stale {
            if let Some(w) = self.live_workers.remove(&id) {
                w.handle.abort();
            }
            self.clear_checking(id, Slot::Live);
        }
        for site_id in wanted {
            let Some(site) = self.settings.sites.iter().find(|x| x.id == site_id) else { continue };
            let snap = self.snapshot_for(site, Slot::Live);
            Self::sync_worker(&mut self.live_workers, site_id, snap, &self.internal_tx, self.first_start);
        }
    }

    /// Moves streamers between their priority worker and the live lane after their live state changed.
    fn sync_live_lanes(&mut self) {
        if self.settings.sites.iter().any(|s| s.live_interval().is_some()) || !self.live_workers.is_empty() {
            self.sync_workers();
        }
    }

    /// Records the streamer a check is on now and tells the UI when the set of checked streamers changes.
    fn on_check_progress(&mut self, site_id: SiteId, slot: Slot, url: Option<String>) {
        let id = url.and_then(|u| self.settings.streamers.iter().find(|s| s.site_id == site_id && s.url == u).map(|s| s.id));
        let changed = match id {
            Some(id) => self.checking.insert((site_id, slot), id) != Some(id),
            None => self.checking.remove(&(site_id, slot)).is_some(),
        };
        if changed {
            self.emit_checking();
        }
    }

    /// Forgets the streamer a finished check was on.
    fn clear_checking(&mut self, site_id: SiteId, slot: Slot) {
        if self.checking.remove(&(site_id, slot)).is_some() {
            self.emit_checking();
        }
    }

    fn emit_checking(&self) {
        let mut ids: Vec<StreamerId> = self.checking.values().copied().collect();
        ids.sort_unstable();
        ids.dedup();
        self.emit(Event::Checking(ids));
    }

    /// Records which group a priority check group is waiting on and tells the UI when the waiting groups change.
    fn on_waiting(&mut self, site_id: SiteId, slot: Slot, holder: Option<String>) {
        let Slot::Group(priority) = slot else { return };
        let key = (site_id, priority);
        let changed = match holder {
            Some(h) => self.started.contains(&key) && self.workers.contains_key(&key) && self.waiting.insert(key, h.clone()).as_ref() != Some(&h),
            None => self.waiting.remove(&key).is_some(),
        };
        if changed {
            self.emit_waiting();
        }
    }

    fn emit_waiting(&self) {
        let mut groups: Vec<GroupWait> =
            self.waiting.iter().map(|((site_id, priority), holder)| GroupWait { site_id: *site_id, priority: *priority, holder: holder.clone() }).collect();
        groups.sort_by_key(|g| (g.site_id, g.priority.rank()));
        self.emit(Event::Waiting(groups));
    }

    /// Pushes the snapshot to the worker stored under `key`, waking it only for site or priority changes, and spawns it when missing.
    fn sync_worker<K: std::hash::Hash + Eq>(
        workers: &mut HashMap<K, SiteWorker>,
        key: K,
        snap: SiteSnapshot,
        internal: &UnboundedSender<Internal>,
        start: crate::delay::Start,
    ) {
        match workers.get(&key) {
            Some(w) => {
                w.tx.send_if_modified(|cur| {
                    if *cur == snap {
                        return false;
                    }
                    let wake = needs_wake(cur, &snap);
                    *cur = snap;
                    wake
                });
            }
            None => {
                let w = checker::spawn_worker(snap, internal.clone(), start);
                workers.insert(key, w);
            }
        }
    }

    /// A snapshot of the site's unpaused streamers in `slot`, checked together in one call.
    fn snapshot_for(&self, site: &Site, slot: Slot) -> SiteSnapshot {
        let urls = self.group_streamers(site.id, slot).into_iter().map(|s| s.url).collect();
        let (priority, live) = match slot {
            Slot::Group(p) => (p, false),
            _ => (CheckPriority::High, true),
        };
        let mut site = site.clone();
        if let Some(args) = self.checker_overrides.get(&site.id) {
            site.tools.checker_args = args.clone();
        }
        SiteSnapshot { site, urls, priority, live }
    }

    /// The unpaused streamers a worker slot checks: one priority's offline streamers, or the live lane's live ones.
    fn group_streamers(&self, site_id: SiteId, slot: Slot) -> Vec<Streamer> {
        let Some(site) = self.settings.sites.iter().find(|s| s.id == site_id) else { return Vec::new() };
        let lane = site.live_interval().is_some();
        let is_live = |s: &Streamer| lane && self.states.get(&s.id).is_some_and(|st| st.live);
        let streamers = self.settings.streamers.iter().filter(|s| s.site_id == site_id && !s.options.pause_checking);
        match slot {
            Slot::Group(priority) => streamers.filter(|s| s.options.priority == priority && !is_live(*s)).cloned().collect(),
            Slot::Live => streamers.filter(|s| is_live(*s)).cloned().collect(),
            Slot::Quick => Vec::new(),
        }
    }

    /// Applies a batched check of the streamers at `urls` and reports the site's checker problem.
    fn on_check_result(&mut self, site_id: SiteId, urls: &[String], started: u64, at: u64, result: Result<CheckReport, String>) {
        let streamers: Vec<Streamer> = self
            .settings
            .streamers
            .iter()
            .filter(|s| s.site_id == site_id && !s.options.pause_checking && urls.contains(&s.url))
            .cloned()
            .collect();
        let report = match result {
            Ok(r) => r,
            Err(message) => {
                self.report_check(site_id, at, Some((message.clone(), message)));
                return;
            }
        };
        let problem = report.problem.as_ref().map(|p| (p.log_text(), p.summary()));
        self.report_check(site_id, at, problem);
        self.on_plugin_seen(site_id, report.plugin);
        let skipped = |s: &Streamer| report.stall.as_ref().is_some_and(|st| st.unchecked.contains(&s.url));
        if let Some(stall) = &report.stall {
            let name = self.site_name(site_id);
            let on = streamers.iter().find(|s| s.url == stall.url).map_or_else(|| stall.url.clone(), |s| s.name.clone());
            let missed = streamers.iter().filter(|s| skipped(s)).count();
            self.log(format!(
                "[{name}] checker stalled on {on} (no output for {}s): {missed} of {} streamers were not checked",
                checker::STALL_TIMEOUT.as_secs(),
                streamers.len()
            ));
        }
        let failed = failed_checks(&report, &streamers);
        let single = streamers.len() == 1;
        let stale: HashSet<StreamerId> = streamers
            .iter()
            .filter(|s| self.states.get(&s.id).and_then(|st| st.checked_start).is_some_and(|t| t > started))
            .map(|s| s.id)
            .collect();
        let mut matched = vec![false; report.entries.len()];
        for s in &streamers {
            let found = report.entries.iter().position(|e| e.matches(&s.url));
            if let Some(i) = found {
                matched[i] = true;
            }
            if stale.contains(&s.id) || skipped(s) {
                continue;
            }
            let state = self.states.entry(s.id).or_default();
            let was_live = state.live;
            state.live = found.is_some();
            state.entry = found.map(|i| report.entries[i].clone());
            state.last_checked = Some(at);
            state.checked_start = Some(started);
            state.check_failed = failed.contains(&s.id);
            if state.live && !was_live {
                self.log(format!("{} is live", s.name));
            }
        }
        // A lone streamer on a site can't be ambiguous, so accept any live entry for it.
        if single && !matched.is_empty() && !matched.iter().any(|m| *m) {
            let s = &streamers[0];
            if stale.contains(&s.id) || skipped(s) {
                return;
            }
            let state = self.states.entry(s.id).or_default();
            state.live = true;
            state.entry = Some(report.entries[0].clone());
        } else {
            for (i, m) in matched.iter().enumerate() {
                if !m {
                    self.log(format!("unmatched live entry: {}", report.entries[i].webpage_url));
                }
            }
        }
        for s in streamers.iter().filter(|s| !stale.contains(&s.id) && !skipped(s)) {
            self.refresh_health(s.id);
            self.follow_enabled(s.id);
            self.emit_status(s.id);
        }
    }

    /// Queues a one-streamer check; a streamer waits in its site's queue at most once.
    fn queue_quick_check(&mut self, streamer_id: StreamerId) {
        let Some(site_id) = self.settings.streamers.iter().find(|s| s.id == streamer_id).map(|s| s.site_id) else { return };
        let queue = self.quick_queue.entry(site_id).or_default();
        if !queue.contains(&streamer_id) {
            queue.push_back(streamer_id);
        }
        self.pump_quick_checks(site_id);
    }

    /// Starts the next queued quick check for the site unless one is already running.
    fn pump_quick_checks(&mut self, site_id: SiteId) {
        if self.shutting_down || self.quick_running.contains(&site_id) {
            return;
        }
        while let Some(id) = self.quick_queue.get_mut(&site_id).and_then(VecDeque::pop_front) {
            let Some(streamer) = self.settings.streamers.iter().find(|s| s.id == id).cloned() else { continue };
            let Some(site) = self.settings.sites.iter().find(|s| s.id == site_id) else { continue };
            let probe = self.probe_wanted.remove(&id);
            if site.paused || streamer.options.pause_checking || (self.recording(id) && !probe) {
                if probe {
                    self.emit(Event::LiveProbe { id, live: Err("checking is paused".to_string()) });
                }
                continue;
            }
            let mut snap = self.snapshot_for(site, Slot::Group(streamer.options.priority));
            snap.urls = vec![streamer.url];
            if probe {
                self.probe_running.insert(id);
            }
            self.quick_running.insert(site_id);
            checker::spawn_quick_check(snap, id, self.internal_tx.clone());
            return;
        }
    }

    /// Applies a one-streamer check to that streamer's state only; `label` names the check in the log.
    fn on_streamer_check_result(&mut self, streamer_id: StreamerId, started: u64, at: u64, result: Result<CheckReport, String>, label: &str) {
        let Some(s) = self.settings.streamers.iter().find(|s| s.id == streamer_id).cloned() else { return };
        let report = match result {
            Ok(r) => r,
            Err(message) => {
                self.log(format!("{}: {label} failed: {message}", s.name));
                return;
            }
        };
        if report.stall.is_some() {
            self.log(format!("{}: {label} stalled (no output for {}s): streamer was not checked", s.name, checker::STALL_TIMEOUT.as_secs()));
            return;
        }
        let state = self.states.entry(s.id).or_default();
        if state.checked_start.is_some_and(|t| t > started) {
            return;
        }
        let failed = failed_checks(&report, std::slice::from_ref(&s)).contains(&s.id);
        let found = report.entries.iter().find(|e| e.matches(&s.url)).or(report.entries.first()).cloned();
        let was_live = state.live;
        state.live = found.is_some();
        state.entry = found;
        state.last_checked = Some(at);
        state.checked_start = Some(started);
        state.check_failed = failed;
        if state.live && !was_live {
            self.log(format!("{} is live", s.name));
        }
        self.refresh_health(s.id);
        self.follow_enabled(s.id);
        self.emit_status(s.id);
    }

    /// Applies a finished live probe to the streamer's state and reports whether it is live.
    fn on_probe_result(&mut self, streamer_id: StreamerId, started: u64, at: u64, result: Result<CheckReport, String>) {
        let Some(s) = self.settings.streamers.iter().find(|s| s.id == streamer_id).cloned() else { return };
        let live = match &result {
            Err(message) => Err(message.clone()),
            Ok(r) if r.stall.is_some() => Err("the check stalled".to_string()),
            Ok(r) if failed_checks(r, std::slice::from_ref(&s)).contains(&s.id) => Err("the check failed".to_string()),
            Ok(r) => Ok(!r.entries.is_empty()),
        };
        if live.is_ok() {
            self.on_streamer_check_result(streamer_id, started, at, result, "live probe");
        }
        self.emit(Event::LiveProbe { id: streamer_id, live });
    }

    /// Marks a streamer offline and stops the recorder whose output said the stream is over.
    fn on_post_live(&mut self, streamer_id: StreamerId, recorder: RecorderId) {
        if !self.recorders.contains_key(&recorder) {
            return;
        }
        let name = self.settings.streamers.iter().find(|s| s.id == streamer_id).map(|s| s.name.clone()).unwrap_or_default();
        self.log(format!("{name}: stream has ended (post-live), stopping recording"));
        if let Some(state) = self.states.get_mut(&streamer_id) {
            state.live = false;
            state.entry = None;
        }
        self.stop_recorder(recorder);
        self.emit_status(streamer_id);
    }

    /// Reports a check result, logging its problem only when it appears, changes or clears.
    fn report_check(&mut self, site_id: SiteId, at: u64, problem: Option<(String, String)>) {
        let name = self.site_name(site_id);
        let key = problem.as_ref().map(|(log, _)| log.clone());
        if self.site_problems.get(&site_id) != key.as_ref() {
            match &key {
                Some(log) => self.log(format!("[{name}] checker problem: {log}")),
                None => self.log(format!("[{name}] checker problem cleared")),
            }
            match key {
                Some(k) => {
                    self.site_problems.insert(site_id, k);
                }
                None => {
                    self.site_problems.remove(&site_id);
                }
            }
        }
        self.emit(Event::SiteChecked { id: site_id, at, ok: problem.is_none(), problem: problem.map(|(_, summary)| summary) });
    }

    /// Clears a streamer's recording problem once a recorder runs healthily; resets session counters while offline.
    fn refresh_health(&mut self, streamer_id: StreamerId) {
        let healthy = self
            .tracked
            .lock()
            .unwrap()
            .values()
            .any(|t| t.streamer_id == streamer_id && t.root_exit.is_none() && t.started.elapsed() >= HEALTHY_AFTER);
        if healthy {
            self.mark_healthy(streamer_id);
            return;
        }
        let live = self.states.get(&streamer_id).is_some_and(|s| s.live);
        if !live && !self.recording(streamer_id) {
            if let Some(h) = self.health.get_mut(&streamer_id) {
                h.last_exit = None;
            }
            self.session_notes.retain(|(id, _)| *id != streamer_id);
        }
    }

    fn mark_healthy(&mut self, streamer_id: StreamerId) {
        let Some(h) = self.health.get_mut(&streamer_id) else { return };
        h.last_exit = None;
        if h.issue.take().is_some() {
            self.emit(Event::StreamerIssue { id: streamer_id, issue: None });
        }
    }

    /// Classifies a finished recorder: clean ends are healthy, known setup errors raise an issue, others are logged once and retried.
    fn on_recorder_exit(&mut self, streamer_id: StreamerId, t: Tracked) {
        if t.stopping {
            return;
        }
        let code = t.root_exit.flatten();
        if code == Some(0) {
            self.mark_healthy(streamer_id);
            return;
        }
        let problem = diagnose::find_problem(&t.errors);
        let key = problem.as_ref().map_or_else(|| diagnose::describe_exit(code), |p| p.line.clone());
        let new_issue = problem.as_ref().filter(|p| p.hint.is_some()).map(Problem::summary);
        let repeat = {
            let h = self.health.entry(streamer_id).or_default();
            let repeat = h.last_exit.as_deref() == Some(key.as_str());
            h.last_exit = Some(key);
            if new_issue.is_some() {
                h.issue = new_issue.clone();
            }
            repeat
        };
        if new_issue.is_some() {
            self.emit(Event::StreamerIssue { id: streamer_id, issue: new_issue });
        }
        if !repeat {
            let detail = problem.map(|p| format!(": {}", p.log_text())).unwrap_or_default();
            self.log(format!(
                "{}: recording stopped unexpectedly ({}, after {}s){detail}",
                t.streamer_name,
                diagnose::describe_exit(code),
                t.started.elapsed().as_secs()
            ));
        }
    }

    /// Runs the setup checks; `needs` is read from its saved source when not given.
    fn start_preflight(&self, manual: bool, needs: Option<Vec<ToolNeeds>>) {
        let sites = self.settings.sites.clone();
        let source = self.tool_needs;
        let tx = self.internal_tx.clone();
        tokio::spawn(async move {
            let needs = match needs {
                Some(n) => n,
                None => tokio::task::spawn_blocking(source).await.unwrap_or_default(),
            };
            let report = preflight::run(sites, needs).await;
            let _ = tx.send(Internal::Preflight { report, manual });
        });
    }

    /// Logs and publishes setup notices when they change (or always after a manual re-check).
    fn on_preflight(&mut self, report: preflight::Report, manual: bool) {
        let preflight::Report { notices, plugins } = report;
        let changed = notices != self.notices;
        if plugins != self.plugin_lines || manual {
            for line in &plugins {
                self.log(line.clone());
            }
        }
        self.plugin_lines = plugins;
        if changed {
            for n in &notices {
                let command = n.command.as_ref().map(|c| format!(" Run: {c}")).unwrap_or_default();
                self.log(format!("setup: {}. {}{command}", n.title, n.steps));
            }
        }
        if manual && notices.is_empty() {
            self.log("setup re-check: no problems found");
        }
        self.notices = notices;
        if changed || manual {
            self.publish_notices();
        }
    }

    /// Sends the setup notices together with the plugin warnings found while checking.
    fn publish_notices(&self) {
        let mut ids: Vec<&SiteId> = self.plugin_notices.keys().collect();
        ids.sort();
        let mut all = self.notices.clone();
        all.extend(ids.into_iter().map(|id| self.plugin_notices[id].clone()));
        self.emit(Event::Preflight(all));
    }

    /// Logs a livestream plugin's state when it changes and keeps a notice while an installed plugin is not loading.
    fn on_plugin_seen(&mut self, site_id: SiteId, seen: plugins::Seen) {
        if seen == plugins::Seen::Unknown {
            return;
        }
        let plugin = plugins::Plugin::TiktokLive;
        if let Some(line) = plugins::note(plugin, seen) {
            let name = self.site_name(site_id);
            self.log(format!("[{name}] {line}"));
        }
        let wanted = seen == plugins::Seen::Absent && plugin.installed();
        let changed = if wanted {
            let steps = format!("{} is installed but yt-dlp did not load it, so {}. Check that it matches this yt-dlp version.", plugin.name(), plugin.fallback());
            let notice = Notice { title: format!("Plugin {} is not loading", plugin.name()), steps, command: None };
            self.plugin_notices.insert(site_id, notice.clone()) != Some(notice)
        } else {
            self.plugin_notices.remove(&site_id).is_some()
        };
        if changed {
            self.publish_notices();
        }
    }

    fn site_name(&self, id: SiteId) -> String {
        self.settings.sites.iter().find(|s| s.id == id).map(|s| s.name.clone()).unwrap_or_default()
    }

    fn recording(&self, streamer_id: StreamerId) -> bool {
        self.recorders.values().any(|r| r.streamer_id == streamer_id)
    }

    fn emit_status(&self, id: StreamerId) {
        if !self.settings.streamers.iter().any(|s| s.id == id) {
            return;
        }
        let st = self.states.get(&id);
        self.emit(Event::StreamerStatus {
            id,
            status: StreamerStatus {
                live: st.is_some_and(|s| s.live),
                recording: self.recording(id),
                last_checked: st.and_then(|s| s.last_checked),
                check_failed: st.is_some_and(|s| s.check_failed),
                quality: st.filter(|s| s.live).and_then(|s| s.entry.as_ref()).and_then(|e| e.quality),
            },
        });
    }

    /// Autonomous engines start or stop a streamer's recorders to match its enabled flag; managed engines do nothing.
    fn follow_enabled(&mut self, streamer_id: StreamerId) {
        if self.control != Control::Autonomous {
            return;
        }
        if self.settings.streamers.iter().any(|s| s.id == streamer_id && s.enabled) {
            self.start_recording(streamer_id, false);
        } else {
            self.stop_streamer_recorders(streamer_id);
        }
    }

    /// Starts a recorder; `extra` allows one alongside the streamer's running recorders.
    fn start_recording(&mut self, streamer_id: StreamerId, extra: bool) {
        if self.shutting_down || (!extra && self.recording(streamer_id)) {
            return;
        }
        let Some(streamer) = self.settings.streamers.iter().find(|s| s.id == streamer_id).cloned() else { return };
        let Some(entry) = self.states.get(&streamer_id).filter(|s| s.live).and_then(|s| s.entry.clone()) else {
            return;
        };
        let Some(site) = self.settings.sites.iter().find(|s| s.id == streamer.site_id).cloned() else { return };

        let out_dir = [site.output_dir.trim(), self.settings.default_output_dir.trim()]
            .into_iter()
            .find(|d| !d.is_empty())
            .unwrap_or(".")
            .to_string();
        let url = if entry.webpage_url.is_empty() { streamer.url.clone() } else { entry.webpage_url.clone() };
        let template = self.recorder_overrides.get(&streamer_id).map_or_else(|| site.recorder_or_default(), String::as_str);
        let args = template::expand_yt_dlp_dir(template::expand(template, "url", &[url]));
        let log_path = |on: bool, kind: &str| on.then(|| logfile::stream_path(&site.name, &streamer.name, kind));
        let exe = exepath::resolve(site.exe_or_default());
        if let Some(note) = exe.note {
            self.log(note);
        }
        let id = self.alloc_recorder_id();
        let spec = RecorderSpec {
            id,
            streamer_id,
            streamer_name: streamer.name.clone(),
            site_name: site.name.clone(),
            exe: exe.exe,
            args,
            cwd: PathBuf::from(out_dir),
            log_stdout: log_path(streamer.options.log_stdout, "stdout"),
            log_stderr: log_path(streamer.options.log_stderr, "stderr"),
            internal: self.internal_tx.clone(),
            forward_output: site.forward_output && !(self.settings.notifications.disable_notifications && self.settings.notifications.disable_warnings),
        };
        match recorder::spawn_recorder(spec, &self.tracked) {
            Ok(handle) => {
                self.log(format!("recording started for {}", streamer.name));
                self.recorders.insert(id, handle);
                self.emit_status(streamer_id);
            }
            Err(e) => self.log(format!("could not record {}: {e}", streamer.name)),
        }
    }

    fn stop_recorder(&mut self, id: RecorderId) {
        if let Some(h) = self.recorders.get_mut(&id) {
            recorder::request_stop(h, id, &self.tracked);
        }
    }

    fn stop_streamer_recorders(&mut self, streamer_id: StreamerId) {
        let ids: Vec<RecorderId> =
            self.recorders.iter().filter(|(_, r)| r.streamer_id == streamer_id).map(|(id, _)| *id).collect();
        for id in ids {
            self.stop_recorder(id);
        }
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
mod e2e {
    use super::*;
    use crate::testutil::{Sandbox, FAKE_FAILING};
    use std::time::Duration;

    fn write_settings(dir: &std::path::Path, script: &std::path::Path, enabled: bool) {
        let settings = Settings {
            next_id: 10,
            default_output_dir: dir.join("out").to_string_lossy().into(),
            max_recordings: None,
            notifications: Default::default(),
            web: Default::default(),
            startup_delay: Default::default(),
            players: Default::default(),
            log_new: false,
            sites: vec![Site {
                id: 1,
                name: "Fake".into(),
                site_key: String::new(),
                tools: crate::api::SiteTools {
                    exe_path: script.to_string_lossy().into(),
                    check_every: crate::api::CheckEvery { normal: Some(5), ..Default::default() },
                    check_every_live: None,
                    checker_args: "--dump-json {urls}".into(),
                    recorder_args: "RECORD {url}".into(),
                    stream_checker: Default::default(),
                },
                url_template: String::new(),
                output_dir: String::new(),
                folder_layout: FolderLayout::default(),
                log_checker_stdout: true,
                log_checker_stderr: true,
                end_after_minutes: Some(30),
                health: crate::api::SiteHealth {
                    file_exists_grace_secs: Some(60),
                    growth_grace_secs: Some(60),
                    stall_window_secs: Some(120),
                    file_check_interval_secs: Some(30),
                    restart_threshold: Some(1),
                    restart_stalled: true,
                },
                warnings: crate::api::SiteWarnings {
                    warning_clear_minutes: Some(1440),
                    interrupt_patterns: String::new(),
                    error_patterns: String::new(),
                    warn_interrupts: true,
                    warn_errors: true,
                    warnings_enabled: true,
                    flash_stalled: true,
                    flash_restarts: true,
                    flash_interrupts: true,
                    flash_errors: true,
                    warn_stalled: true,
                    warn_restarts: true,
                },
                forward_output: false,
                color: None,
                alerts: crate::api::SiteAlerts {
                    notify: false,
                    notify_desktop: true,
                    notify_ntfy: false,
                    ntfy_topic: String::new(),
                    notify_cooldown_minutes: None,
                    notify_timeout_secs: None,
                    notify_confirmed: true,
                    notify_stalled: true,
                    notify_restarted: true,
                    notify_on_launch: false,
                    notify_live: true,
                    notify_interrupts: false,
                    notify_errors: false,
                },
                split: crate::api::SiteSplit {
                    split_enabled: false,
                    split_minutes: None,
                    auto_suffix: true,
                },
                paused: false,
                upgrade_quality: false,
                quick_check: false,
                quick_check_secs: None,
                new_priority: crate::api::CheckPriority::Normal,
                gallery_dl_exe: String::new(),
                gallery_dl_args: String::new(),
                players: Default::default(),
            }],
            streamers: vec![Streamer {
                id: 2,
                site_id: 1,
                name: "live1".into(),
                url: "https://x.test/live1".into(),
                enabled,
                options: StreamerOptions { log_stdout: true, log_stderr: true, ..Default::default() },
                schedule_runs: Default::default(),
            }],
        };
        settings::save(&settings).unwrap();
    }

    async fn wait_for(p: &mut EngineParts, secs: u64, mut pred: impl FnMut(&Event) -> bool) -> Event {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(secs);
        while tokio::time::Instant::now() < deadline {
            if let Ok(Some(ev)) = tokio::time::timeout(Duration::from_secs(1), p.events.recv()).await {
                if pred(&ev) {
                    return ev;
                }
            }
        }
        panic!("timed out waiting for event");
    }

    #[test]
    fn records_reloads_and_confirms_exit() {
        let sb = Sandbox::new("engine");
        let (dir, script) = (sb.dir.clone(), sb.script.clone());
        write_settings(&dir, &script, true);

        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            let mut p = start(Control::Autonomous, Vec::new);
            let mut seen_pids: Vec<u32> = Vec::new();
            let full = |info: &ProcessInfo| info.has_bootloader && info.ytdlp.is_some() && !info.ffmpeg.is_empty();
            let ev = wait_for(&mut p, 60, |e| matches!(e, Event::ProcessUpdate(i) if full(i))).await;
            let Event::ProcessUpdate(info) = ev else { unreachable!() };
            assert_ne!(info.root.as_ref().unwrap().pid, info.ytdlp.as_ref().unwrap().pid);
            for s in info.root.iter().chain(info.ytdlp.iter()).chain(info.ffmpeg.iter()) {
                seen_pids.push(s.pid);
            }

            let logs = settings::config_dir().join("logs");
            let checker_out = std::fs::read_to_string(logs.join("fake.checker.stdout.log")).unwrap();
            assert!(checker_out.contains("(exit ") && checker_out.contains("vid1"), "{checker_out}");
            assert!(logs.join("fake.checker.stderr.log").exists());

            write_settings(&dir, &script, false);
            p.client.send(Command::Reload);
            wait_for(&mut p, 30, |e| matches!(e, Event::ProcessRemoved(_))).await;
            for kind in ["stdout", "stderr"] {
                let path = logs.join(format!("fake.live1.{kind}.log"));
                let mut text = String::new();
                for _ in 0..20 {
                    text = std::fs::read_to_string(&path).unwrap();
                    if text.contains("exit: code") {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
                assert!(text.contains("start: ") && text.contains("exit: code"), "{kind}: {text}");
            }
            for pid in &seen_pids {
                let state = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok().and_then(|t| t.rsplit(") ").next().and_then(|r| r.chars().next()));
                assert!(matches!(state, None | Some('Z')), "pid {pid} still alive at removal (state {state:?})");
            }

            std::fs::write(settings::settings_path(), "{ not json").unwrap();
            p.client.send(Command::Reload);
            wait_for(&mut p, 10, |e| matches!(e, Event::Log(m) if m.contains("reload failed"))).await;

            write_settings(&dir, &script, true);
            p.client.send(Command::Reload);
            wait_for(&mut p, 40, |e| matches!(e, Event::ProcessUpdate(i) if full(i))).await;

            p.client.send(Command::Shutdown);
            let thread = p.thread;
            tokio::task::spawn_blocking(move || thread.join()).await.unwrap().unwrap();
        });
    }

    #[test]
    fn managed_engine_records_only_when_told() {
        let sb = Sandbox::new("engine-managed");
        write_settings(&sb.dir, &sb.script, true);

        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            let mut p = start(Control::Managed, Vec::new);
            let ev = wait_for(&mut p, 40, |e| matches!(e, Event::StreamerStatus { status, .. } if status.live)).await;
            let Event::StreamerStatus { id, status } = ev else { unreachable!() };
            assert!(!status.recording);

            let started = async {
                while let Some(ev) = p.events.recv().await {
                    if matches!(ev, Event::ProcessUpdate(_)) {
                        return;
                    }
                }
            };
            assert!(tokio::time::timeout(Duration::from_secs(3), started).await.is_err(), "recorder started unasked");

            p.client.send(Command::StartRecording { id });
            wait_for(&mut p, 40, |e| matches!(e, Event::ProcessUpdate(_))).await;
            p.client.send(Command::StopRecording { id });
            wait_for(&mut p, 30, |e| matches!(e, Event::ProcessRemoved(_))).await;

            p.client.send(Command::Shutdown);
            let thread = p.thread;
            tokio::task::spawn_blocking(move || thread.join()).await.unwrap().unwrap();
        });
    }

    #[test]
    fn only_site_or_priority_changes_wake_a_worker() {
        use crate::sites::{new_site, Preset};
        let site = new_site(Preset::Tiktok).into_site(1);
        let snap = |urls: &[&str]| SiteSnapshot { site: site.clone(), urls: urls.iter().map(|u| u.to_string()).collect(), priority: CheckPriority::Normal, live: false };
        assert!(!needs_wake(&snap(&["a", "b"]), &snap(&["a", "b", "c"])));
        assert!(!needs_wake(&snap(&["a", "b"]), &snap(&["a"])));
        assert!(!needs_wake(&snap(&["a"]), &snap(&["a"])));
        let mut paused = snap(&["a"]);
        paused.site.paused = true;
        assert!(needs_wake(&snap(&["a"]), &paused));
        let mut raised = snap(&["a"]);
        raised.priority = CheckPriority::High;
        assert!(needs_wake(&snap(&["a"]), &raised));
    }

    #[test]
    fn live_snapshot_uses_the_live_interval_only_when_the_site_has_one() {
        use crate::sites::{new_site, Preset};
        let mut site = new_site(Preset::TwitterX).into_site(1);
        let mut snap = SiteSnapshot { site: site.clone(), urls: Vec::new(), priority: CheckPriority::High, live: true };
        assert_eq!((snap.interval_secs(), snap.slot()), (900, Slot::Live));
        snap.live = false;
        assert_eq!((snap.interval_secs(), snap.slot()), (site.interval_for(CheckPriority::High), Slot::Group(CheckPriority::High)));
        site.tools.check_every_live = None;
        snap.site = site.clone();
        snap.live = true;
        assert_eq!(snap.interval_secs(), site.interval_for(CheckPriority::High));
    }

    #[test]
    fn only_unpaused_streamers_are_rechecked() {
        let streamer = |id: u64, pause: bool, priority: CheckPriority| Streamer {
            id,
            site_id: 1,
            name: format!("s{id}"),
            url: format!("https://x.test/s{id}"),
            enabled: true,
            options: StreamerOptions { pause_checking: pause, priority, ..Default::default() },
            schedule_runs: Default::default(),
        };
        let ids = |old: &[Streamer], new: &[Streamer]| streamers_to_recheck(old, new).iter().map(|s| s.id).collect::<Vec<_>>();
        let n = CheckPriority::Normal;
        let old = [streamer(1, true, n), streamer(2, false, n), streamer(3, false, n), streamer(4, false, n), streamer(5, true, n)];
        let new = [streamer(1, false, n), streamer(2, true, n), streamer(3, false, CheckPriority::High), streamer(4, false, n), streamer(5, true, CheckPriority::Low), streamer(6, false, n)];
        assert_eq!(ids(&old, &new), [1]);
        assert!(ids(&old, &old).is_empty());
    }

    #[test]
    fn reports_problems_and_ignores_offline_errors() {
        let sb = Sandbox::with_script("engine-issues", FAKE_FAILING);
        let streamer = |id: u64, name: &str| Streamer {
            id,
            site_id: 1,
            name: name.into(),
            url: format!("https://x.test/{name}"),
            enabled: true,
            options: StreamerOptions::default(),
            schedule_runs: Default::default(),
        };
        let settings = Settings {
            next_id: 10,
            default_output_dir: sb.dir.join("out").to_string_lossy().into(),
            max_recordings: None,
            notifications: Default::default(),
            web: Default::default(),
            startup_delay: Default::default(),
            players: Default::default(),
            log_new: false,
            sites: vec![Site {
                id: 1,
                name: "Fake".into(),
                site_key: String::new(),
                tools: crate::api::SiteTools {
                    exe_path: sb.script.to_string_lossy().into(),
                    check_every: crate::api::CheckEvery { normal: Some(5), ..Default::default() },
                    check_every_live: None,
                    checker_args: "--dump-json {urls}".into(),
                    recorder_args: "RECORD {url}".into(),
                    stream_checker: Default::default(),
                },
                url_template: String::new(),
                output_dir: String::new(),
                folder_layout: FolderLayout::default(),
                log_checker_stdout: false,
                log_checker_stderr: false,
                end_after_minutes: Some(30),
                health: crate::api::SiteHealth {
                    file_exists_grace_secs: Some(60),
                    growth_grace_secs: Some(60),
                    stall_window_secs: Some(120),
                    file_check_interval_secs: Some(30),
                    restart_threshold: Some(1),
                    restart_stalled: true,
                },
                warnings: crate::api::SiteWarnings {
                    warning_clear_minutes: Some(1440),
                    interrupt_patterns: String::new(),
                    error_patterns: String::new(),
                    warn_interrupts: true,
                    warn_errors: true,
                    warnings_enabled: true,
                    flash_stalled: true,
                    flash_restarts: true,
                    flash_interrupts: true,
                    flash_errors: true,
                    warn_stalled: true,
                    warn_restarts: true,
                },
                forward_output: false,
                color: None,
                alerts: crate::api::SiteAlerts {
                    notify: false,
                    notify_desktop: true,
                    notify_ntfy: false,
                    ntfy_topic: String::new(),
                    notify_cooldown_minutes: None,
                    notify_timeout_secs: None,
                    notify_confirmed: true,
                    notify_stalled: true,
                    notify_restarted: true,
                    notify_on_launch: false,
                    notify_live: true,
                    notify_interrupts: false,
                    notify_errors: false,
                },
                split: crate::api::SiteSplit {
                    split_enabled: false,
                    split_minutes: None,
                    auto_suffix: true,
                },
                paused: false,
                upgrade_quality: false,
                quick_check: false,
                quick_check_secs: None,
                new_priority: crate::api::CheckPriority::Normal,
                gallery_dl_exe: String::new(),
                gallery_dl_args: String::new(),
                players: Default::default(),
            }],
            streamers: vec![streamer(2, "offline1"), streamer(3, "broken1"), streamer(4, "live1")],
        };
        settings::save(&settings).unwrap();

        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            let mut p = start(Control::Autonomous, Vec::new);
            let ev = wait_for(&mut p, 30, |e| matches!(e, Event::SiteChecked { ok: false, .. })).await;
            let Event::SiteChecked { problem, .. } = ev else { unreachable!() };
            assert!(problem.unwrap().contains("Something unexpected"));

            let ev = wait_for(&mut p, 40, |e| matches!(e, Event::StreamerIssue { issue: Some(m), .. } if m.contains("ffmpeg"))).await;
            let Event::StreamerIssue { id, .. } = ev else { unreachable!() };
            assert_eq!(id, 4);

            p.client.send(Command::Shutdown);
            let thread = p.thread;
            tokio::task::spawn_blocking(move || thread.join()).await.unwrap().unwrap();
        });
    }
}
