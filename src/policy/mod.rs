//! Policy layer: owns the config files, applies edits, tells the engine to reload and decides when it records.

use crate::api::{
    now_secs, Command, Control, EngineClient, Event, GlobalNotify, Players, ProcessInfo, Quality, RecorderId, RecorderState,
    Settings, Site, SiteId, SiteKey, StartupDelay, Streamer, StreamerId, StreamerOptions, StreamerStatus, WebConfig, WebStatus, LOG_HISTORY_MAX,
};
use crate::disabled::{SettingsSwitch, SiteSwitch};
use crate::engine::{logfile, EngineParts};
use crate::filemgr::player;
use crate::settings;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::sync::oneshot;

mod decision;
mod files;
mod gql;
pub mod live;
pub mod logtail;
mod on_background;
mod on_commands;
mod on_engine;
mod on_notify;
mod on_parts;
mod on_recording;
mod chips;
mod evictions;
mod notifier;
mod job_channels;
mod parts_state;
mod priority;
mod probe;
mod quality;
mod quick;
mod recorder_state;
mod web_server;
mod updater_state;
mod restarts;
mod schedule;
mod segments;
mod stalls;
pub mod update;
mod warnings;
mod web_host;
use crate::{layout, netinfo, notify, outpath, partname, password, posts, uilog};
use crate::sites::{build_url, key_for_name, new_site, retarget_streamers, NewSite, Preset};
pub use web_host::{EventObserver, WebFactory, WebHost};
use decision::Decision;
use files::{FileTracker, Thresholds};
pub use files::RecordingFile;
use chips::Chips;
use evictions::Evictions;
use notifier::Notifier;
use job_channels::JobChannels;
use parts_state::PartsState;
use live::{LiveTracker, PartRecord};
use notify::{Gate, Kind, LiveStatus, Message, Targets};
use quality::QualityTracker;
use quick::{Fire, QuickChecks};
use updater_state::UpdaterState;
use web_server::WebServer;
use recorder_state::RecorderTracking;
use restarts::{Change, RestartTracker};
use segments::{Plan, Splitter, Step};
use stalls::{Restart, StallState};
use update::UpdateConfig;
pub use warnings::Warnings;
use warnings::WarnTracker;

const UPDATE_CHECK_EVERY: Duration = Duration::from_secs(6 * 3600);
const SCHEDULE_CHECK_EVERY: Duration = Duration::from_secs(10);
const POSTS_TICK_EVERY: Duration = Duration::from_millis(500);

/// A warning chip on a streamer's row that can be dismissed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WarningChip {
    Restarted,
    Interrupt,
    Error,
    Stalled,
}

#[derive(Debug, Clone)]
pub enum PolicyCommand {
    RequestSnapshot,
    AddSite(NewSite),
    UpdateSite(Site),
    /// Removes a custom site with all its streamers; built-in sites are kept.
    RemoveSite(SiteId),
    /// Swaps two sites in the saved list, which sets their order in the full and compact views.
    SwapSites(SiteId, SiteId),
    AddStreamer { site_id: SiteId, name: String, username: String },
    /// Adds a streamer to the site named like `preset`, creating that site first when it does not exist.
    AddStreamerToPreset { preset: Preset, name: String, username: String },
    RemoveStreamer(StreamerId),
    SetStreamerEnabled { id: StreamerId, enabled: bool },
    /// Pauses a live streamer until its current live span ends, then enables it again.
    SkipStream(StreamerId),
    SetStreamerOptions { id: StreamerId, options: StreamerOptions },
    /// Renames a streamer; a blank name uses the one derived from its URL.
    SetStreamerName { id: StreamerId, name: String },
    /// Saves the priority order (highest first), the always-record streamers and the recording limit.
    SetPriority { order: Vec<StreamerId>, always: HashSet<StreamerId>, max: Option<u32> },
    SetGlobalOutputDir(String),
    /// Saves the global notification and warning settings.
    SetGlobalNotify(GlobalNotify),
    /// Saves which first checks are delayed at startup.
    SetStartupDelay(StartupDelay),
    /// Saves the global video and image player commands.
    SetGlobalPlayers(Players),
    /// Saves whether newly added streamers and accounts start with logging on.
    SetLogNew(bool),
    /// Switches a built-in Livestreams site off or on and applies it at once.
    SetLiveSiteOff { key: SiteKey, off: bool },
    /// Switches a built-in Posts site off or on and applies it at once.
    SetPostsSiteOff { key: SiteKey, off: bool },
    /// Saves the web UI settings and restarts its server; a `None` or blank password keeps the saved one.
    SetWebConfig { enabled: bool, port: u16, user: String, new_password: Option<String> },
    /// Adds a line to the log on behalf of the web UI.
    WebLog(String),
    OpenConfigDir,
    /// Opens the file a recorder is writing, once its path is verified.
    OpenRecording(RecorderId),
    /// Sends a test notification to the given targets, ignoring cooldowns.
    TestNotification { site_name: String, targets: Targets, folder: PathBuf },
    /// Re-runs the engine's setup checks.
    Recheck,
    /// Hides every warning chip; the counts stay until the next warning of that kind in a new live span.
    ClearWarnings,
    /// Hides one warning chip on one streamer's row, keeping its count.
    DismissWarning(StreamerId, WarningChip),
    /// Looks for a new release now, even when automatic checks are off.
    CheckForUpdate,
    /// Downloads the available update, then stops the engine and restarts into it.
    InstallUpdate,
    /// Writes the replacement config over the broken files that were backed up at launch.
    DiscardBrokenConfig,
    /// Saves the updater settings and re-checks.
    SetUpdateConfig(UpdateConfig),
    /// An action for the Posts monitor.
    Posts(posts::PostsCommand),
    /// Stops the engine gracefully, then ends the policy layer.
    Shutdown,
}

#[derive(Debug, Clone)]
pub enum PolicyEvent {
    Settings(Settings),
    Engine(Event),
    Log(String),
    /// Saved UI log lines from earlier sessions, oldest first; sent once at startup.
    LogHistory(Vec<String>),
    Update(UpdateEvent),
    /// Streamer id to the unix time it was first seen live; absent when not in a live span.
    LiveSince(HashMap<StreamerId, u64>),
    /// Streamers that are skipping their current stream.
    Skipping(HashSet<StreamerId>),
    /// Streamer id to the unix time it was last seen live; absent when never seen.
    LastLive(HashMap<StreamerId, u64>),
    /// File state of every active recording; sent whenever it changes.
    RecordingFiles(HashMap<RecorderId, RecordingFile>),
    /// A streamer's recording resolution and frame rate; `None` once it has no recording.
    Resolution(StreamerId, Option<Quality>),
    /// Streamer id to its restart count; streamers whose chip is hidden are absent.
    Restarts(HashMap<StreamerId, u32>),
    /// Streamer id to its stall count per live span; streamers without a showing STALLED chip are absent.
    Stalls(HashMap<StreamerId, u32>),
    /// Streamer id to its interrupt and error counts; streamers with no showing chip are absent.
    Warnings(HashMap<StreamerId, Warnings>),
    /// New output lines per recording, oldest first; batched, and sent only for sites with output on.
    Output(HashMap<RecorderId, Vec<String>>),
    /// A state change of the Posts monitor.
    Posts(posts::PostsEvent),
    /// What the web UI server is doing; sent when it changes.
    Web(WebStatus),
}

/// Updater state changes reported to front ends.
#[derive(Debug, Clone)]
pub enum UpdateEvent {
    Config(UpdateConfig),
    Available { version: String, is_rc: bool },
    /// No newer release; clears any earlier `Available`.
    NoUpdate,
    Downloading,
    Failed(String),
    /// The update is staged and the engine is stopping; the front end should exit.
    Restarting,
}

/// Results of background update work, fed back into the policy loop.
enum UpdateMsg {
    Checked { manual: bool, result: Result<Option<update::Available>, String> },
    Staged(Result<update::Staged, String>),
}

/// Result of a recording-file job running on a blocking thread.
struct FileJob {
    id: RecorderId,
    result: files::JobResult,
}

/// Result of an ffprobe run on a streamer's recording, fed back into the policy loop.
struct ProbeMsg {
    streamer_id: StreamerId,
    result: Result<Quality, probe::ProbeError>,
}

/// Result of the startup Twitch GQL lookup, with the streamers it was run for.
struct GqlJob {
    targets: Vec<(StreamerId, String)>,
    lookup: gql::Lookup,
}

/// Cheap handle for sending commands to the policy layer.
#[derive(Clone)]
pub struct PolicyClient {
    tx: UnboundedSender<PolicyCommand>,
}

impl PolicyClient {
    pub fn send(&self, cmd: PolicyCommand) {
        let _ = self.tx.send(cmd);
    }
}

pub struct PolicyParts {
    pub client: PolicyClient,
    pub events: UnboundedReceiver<PolicyEvent>,
    pub thread: std::thread::JoinHandle<()>,
}

/// Starts the policy layer on its own thread, along with the managed engine it controls.
pub fn start(web: WebFactory, startup_log: Vec<String>) -> PolicyParts {
    let engine = crate::engine::start(Control::Managed, posts::tool_needs_from_disk);
    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
    let (ev_tx, ev_rx) = mpsc::unbounded_channel();
    let (raw_ev_tx, mut raw_ev_rx) = mpsc::unbounded_channel::<PolicyEvent>();
    let web_client = PolicyClient { tx: cmd_tx.clone() };
    let thread = std::thread::Builder::new()
        .name("policy".into())
        .spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("tokio runtime");
            let EngineParts { client, events, thread } = engine;
            let (done_tx, done_rx) = tokio::sync::oneshot::channel();
            std::thread::spawn(move || {
                let _ = thread.join();
                let _ = done_tx.send(());
            });
            let (upd_tx, upd_rx) = mpsc::unbounded_channel();
            let (file_tx, file_rx) = mpsc::unbounded_channel();
            let (gql_tx, gql_rx) = mpsc::unbounded_channel();
            let (posts_tx, posts_rx) = mpsc::unbounded_channel();
            let mut policy = Policy::new(client, raw_ev_tx, upd_tx, file_tx, gql_tx, posts_tx);
            policy.startup_log = startup_log;
            let host = web(web_client);
            let observe = host.observer();
            policy.web_server.host = Some(host);
            rt.spawn(async move {
                while let Some(ev) = raw_ev_rx.recv().await {
                    observe(&ev);
                    let _ = ev_tx.send(ev);
                }
            });
            rt.block_on(policy.run(cmd_rx, events, done_rx, upd_rx, file_rx, gql_rx, posts_rx));
            // Stops the runtime without waiting on downloads, then installs any staged update.
            rt.shutdown_background();
            update::finish_pending();
        })
        .expect("spawn policy thread");
    PolicyParts { client: PolicyClient { tx: cmd_tx }, events: ev_rx, thread }
}

struct Policy {
    settings: Settings,
    live: LiveTracker,
    engine: EngineClient,
    events: UnboundedSender<PolicyEvent>,
    updater: UpdaterState,
    files: FileTracker,
    chips: Chips,
    recorders: RecorderTracking,
    notifier: Notifier,
    jobs: JobChannels,
    /// Latest status the engine reported for each streamer.
    statuses: HashMap<StreamerId, StreamerStatus>,
    /// Live streamers whose recording is held back by an intro delay.
    waiting: HashSet<StreamerId>,
    /// Set once the engine has been told to shut down, so no new recordings are prepared.
    shutting_down: bool,
    evictions: Evictions,
    /// Arms against each recording's probed quality and finds higher qualities worth restarting for.
    parts: PartsState,
    quality: QualityTracker,
    /// Arms and schedules the quick re-check after a confirmed recording ends.
    quick: QuickChecks,
    posts: posts::PostsMonitor,
    web_server: WebServer,
    /// Lines left by the startup config resets, logged once the loop starts.
    startup_log: Vec<String>,
}

/// Longest output line, in characters, passed on to front ends.
const MAX_OUTPUT_LINE_CHARS: usize = 2000;

/// The line cut to `MAX_OUTPUT_LINE_CHARS` characters.
fn clip_line(line: &str) -> String {
    match line.char_indices().nth(MAX_OUTPUT_LINE_CHARS) {
        Some((end, _)) => line[..end].to_string(),
        None => line.to_string(),
    }
}

impl Policy {
    fn new(
        engine: EngineClient,
        events: UnboundedSender<PolicyEvent>,
        upd_tx: UnboundedSender<UpdateMsg>,
        file_tx: UnboundedSender<FileJob>,
        gql_tx: UnboundedSender<GqlJob>,
        posts_tx: UnboundedSender<posts::PostsMsg>,
    ) -> Self {
        let settings = settings::load_guarded();
        let live = LiveTracker::load(&settings, now_secs());
        let out = events.clone();
        let sink: posts::PostsSink = Box::new(move |o| {
            let _ = out.send(match o {
                posts::PostsOutput::Event(e) => PolicyEvent::Posts(e),
                posts::PostsOutput::Log(line) => PolicyEvent::Log(line),
            });
        });
        let mut posts = posts::PostsMonitor::new(sink, posts_tx, settings.default_output_dir.clone());
        posts.set_global_notify(&settings.notifications);
        posts.set_global_players(&settings.players);
        posts.set_log_new(settings.log_new);
        posts.time_first_checks(settings.startup_delay.posts);
        let (probe_tx, probe_rx) = mpsc::unbounded_channel();
        Self {
            settings,
            live,
            engine,
            events,
            updater: UpdaterState {
                config: update::load_config(),
                available: None,
                installing: false,
                tx: upd_tx,
            },
            files: FileTracker::default(),
            chips: Chips::default(),
            recorders: RecorderTracking::default(),
            notifier: Notifier::default(),
            jobs: JobChannels { files: file_tx, gql: gql_tx, probes: probe_tx, probes_rx: Some(probe_rx) },
            statuses: HashMap::new(),
            waiting: HashSet::new(),
            parts: PartsState::default(),
            shutting_down: false,
            evictions: Evictions::default(),
            quality: QualityTracker::default(),
            quick: QuickChecks::default(),
            posts,
            web_server: WebServer {
                host: None,
                status: WebStatus::Off,
            },
            startup_log: Vec::new(),
        }
    }

    async fn run(
        mut self,
        mut cmds: UnboundedReceiver<PolicyCommand>,
        mut engine_events: UnboundedReceiver<Event>,
        mut engine_done: oneshot::Receiver<()>,
        mut update_msgs: UnboundedReceiver<UpdateMsg>,
        mut file_msgs: UnboundedReceiver<FileJob>,
        mut gql_msgs: UnboundedReceiver<GqlJob>,
        mut posts_msgs: UnboundedReceiver<posts::PostsMsg>,
    ) {
        let mut cmds_open = true;
        let mut update_tick = tokio::time::interval(UPDATE_CHECK_EVERY);
        update_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut restart_tick = tokio::time::interval(Duration::from_secs(30));
        restart_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut delay_tick = tokio::time::interval(Duration::from_secs(1));
        delay_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut schedule_tick = tokio::time::interval(SCHEDULE_CHECK_EVERY);
        schedule_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut posts_tick = tokio::time::interval(POSTS_TICK_EVERY);
        posts_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut probe_msgs = self.jobs.probes_rx.take().expect("probe receiver");
        self.emit(PolicyEvent::LogHistory(uilog::tail(LOG_HISTORY_MAX)));
        self.log(format!("--- session started (v{}) ---", update::CURRENT));
        for line in std::mem::take(&mut self.startup_log) {
            self.log(line);
        }
        self.emit_settings();
        self.web_apply();
        self.emit_update_config();
        self.emit_live();
        self.emit_skips();
        self.emit_last_live();
        self.posts.emit_snapshot();
        self.start_backfill();
        outpath::clear_sidecars();
        self.sync_overrides();
        self.resume_stale_skips();
        self.run_schedules();
        loop {
            tokio::select! {
                cmd = cmds.recv(), if cmds_open => match cmd {
                    Some(c) => {
                        let _t = crate::perf::timer("policy.command", 30);
                        self.handle(c)
                    }
                    None => {
                        cmds_open = false;
                        self.begin_shutdown();
                    }
                },
                ev = engine_events.recv() => match ev {
                    Some(e) => {
                        let _t = crate::perf::timer("policy.engine_events", 30);
                        crate::perf::count("policy.engine_batches");
                        self.on_engine_event(e);
                        while let Ok(e) = engine_events.try_recv() {
                            self.on_engine_event(e);
                        }
                        self.flush_live();
                        self.flush_warnings();
                        self.flush_output();
                    }
                    None => break,
                },
                _ = &mut engine_done => break,
                _ = update_tick.tick() => self.check_now(),
                _ = restart_tick.tick() => self.expire_warnings(),
                _ = schedule_tick.tick() => self.run_schedules(),
                _ = posts_tick.tick() => {
                    let _t = crate::perf::timer("policy.posts_tick", 30);
                    self.posts.tick()
                }
                _ = delay_tick.tick() => {
                    let _t = crate::perf::timer("policy.delay_tick", 30);
                    for e in crate::persist::take_errors() {
                        self.log(e);
                    }
                    self.release_due_delays();
                    self.split_tick();
                    self.quality_tick();
                    self.quick_check_tick();
                    self.skip_tick();
                }
                msg = update_msgs.recv() => {
                    if let Some(m) = msg {
                        self.on_update_msg(m);
                    }
                }
                msg = file_msgs.recv() => {
                    if let Some(m) = msg {
                        let _t = crate::perf::timer("policy.file_job", 30);
                        self.on_file_job(m);
                    }
                }
                msg = gql_msgs.recv() => {
                    if let Some(m) = msg {
                        self.on_gql_job(m);
                    }
                }
                msg = posts_msgs.recv() => {
                    if let Some(m) = msg {
                        let _t = crate::perf::timer("policy.posts_msg", 30);
                        self.posts.on_msg(m);
                    }
                }
                msg = probe_msgs.recv() => {
                    if let Some(m) = msg {
                        self.on_probe(m);
                    }
                }
            }
        }
        while let Ok(e) = engine_events.try_recv() {
            self.on_engine_event(e);
        }
        self.flush_live();
        self.posts.flush_saves(true);
        crate::persist::flush();
    }

    /// The site a streamer belongs to.
    fn site_of(&self, streamer_id: StreamerId) -> Option<&Site> {
        let site_id = self.settings.streamers.iter().find(|s| s.id == streamer_id)?.site_id;
        self.settings.sites.iter().find(|s| s.id == site_id)
    }

    /// A streamer's name, or blank when it is unknown.
    fn streamer_name(&self, id: StreamerId) -> String {
        self.settings.streamers.iter().find(|s| s.id == id).map(|s| s.name.clone()).unwrap_or_default()
    }

    fn emit(&self, ev: PolicyEvent) {
        if let PolicyEvent::Log(line) | PolicyEvent::Engine(Event::Log(line)) = &ev {
            uilog::append(line);
        }
        let _ = self.events.send(ev);
    }

    fn emit_settings(&self) {
        self.emit(PolicyEvent::Settings(self.settings.without_disabled()));
    }

    fn emit_update_config(&self) {
        self.emit(PolicyEvent::Update(UpdateEvent::Config(self.updater.config)));
    }

    fn log(&self, msg: impl Into<String>) {
        self.emit(PolicyEvent::Log(msg.into()));
    }
}

/// The streamer's site auto-clear time for warnings, in minutes; 0 when the site is unknown.
fn warning_clear_minutes(settings: &Settings, id: StreamerId) -> u64 {
    let site_id = settings.streamers.iter().find(|s| s.id == id).map(|s| s.site_id);
    site_id.and_then(|sid| settings.sites.iter().find(|s| s.id == sid)).map_or(0, |s| s.warning_clear_or_default())
}

/// The site's output folder, or the global one when the site has none.
fn output_dir(settings: &Settings, site_id: SiteId) -> &str {
    let site_dir = settings.sites.iter().find(|s| s.id == site_id).map_or("", |s| s.output_dir.as_str());
    layout::base_dir(site_dir, &settings.default_output_dir)
}

/// Uses the last meaningful path segment of a URL as a display name.
fn derive_name(url: &str) -> String {
    let trimmed = url.trim_end_matches('/');
    let mut segs: Vec<&str> = trimmed.split('/').collect();
    while segs.len() > 3 && matches!(segs.last(), Some(&"live") | Some(&"streams")) {
        segs.pop();
    }
    let last = segs.last().copied().unwrap_or(url);
    last.trim_start_matches('@').split(['?', '#']).next().unwrap_or(last).to_string()
}

#[cfg(test)]
mod tests;

#[cfg(all(test, unix))]
mod e2e;
