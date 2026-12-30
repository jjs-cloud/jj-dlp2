//! Policy layer: owns the config files, applies edits, tells the engine to reload and decides when it records.

use crate::api::{
    now_secs, Command, Control, EngineClient, Event, GlobalNotify, Players, ProcessInfo, Quality, RecorderId, RecorderState,
    Settings, Site, SiteId, SiteKey, StartupDelay, Streamer, StreamerId, StreamerOptions, StreamerStatus, WebConfig, WebStatus, LOG_HISTORY_MAX, Matches, WarnKind,
};
use crate::disabled::{SettingsSwitch, SiteSwitch};
use crate::engine::EngineParts;
use crate::logfile;
use crate::filemgr::claims::FileClaims;
use crate::filemgr::player;
use crate::settings;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::sync::oneshot;

mod board;
pub mod logtail;
use crate::livestreams::{
    admission, catalog, check_rules, decision, evictions, files, gql, live, parts_state, probe, quality, quick,
    restarts, schedule, segments, stalls, warnings,
};
mod on_commands;
mod recording;
use recording::Recording;
#[cfg(test)]
use recording::output_dir;
mod chips;
mod notifier;
mod job_channels;
mod recorder_state;
mod web_server;
mod updater;
pub mod update;
mod web_host;
use crate::{layout, netinfo, notify, outpath, partname, password, posts, uilog};
use crate::sites::{new_site, Preset};
pub use web_host::{EventObserver, WebFactory, WebHost};
pub use board::Board;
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
use updater::{UpdateMsg, Updater};
use web_server::WebServer;
use recorder_state::RecorderTracking;
use restarts::{Change, RestartTracker};
use segments::Step;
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
    /// Adds a site; its id is replaced by the next free one.
    AddSite(Site),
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
    /// A state change of the Posts monitor.
    Posts(posts::PostsEvent),
    /// What the web UI server is doing; sent when it changes.
    Web(WebStatus),
    /// A desktop notification was clicked; `None` for one that points to no page.
    NotificationClicked(Option<NotificationPage>),
}

/// The page a desktop notification is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationPage {
    Livestreams,
    Posts,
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
    claims: FileClaims,
}

impl PolicyClient {
    pub fn send(&self, cmd: PolicyCommand) {
        let _ = self.tx.send(cmd);
    }

    /// The files that have a job or deletion in progress, shared by every front end.
    pub fn file_claims(&self) -> FileClaims {
        self.claims.clone()
    }
}

pub struct PolicyParts {
    pub client: PolicyClient,
    pub events: UnboundedReceiver<PolicyEvent>,
    pub thread: std::thread::JoinHandle<()>,
}

/// Starts the policy layer on its own thread, along with the managed engine it controls.
pub fn start(web: WebFactory, startup_log: Vec<String>) -> PolicyParts {
    let settings = settings::load_guarded();
    let engine = crate::engine::start(Control::Managed, settings.clone(), crate::livestreams::site_rules(), posts::tool_needs_from_disk);
    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
    let (ev_tx, ev_rx) = mpsc::unbounded_channel();
    let (raw_ev_tx, mut raw_ev_rx) = mpsc::unbounded_channel::<PolicyEvent>();
    let claims = FileClaims::default();
    let web_client = PolicyClient { tx: cmd_tx.clone(), claims: claims.clone() };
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
            let mut policy = Policy::new(settings, client, raw_ev_tx, upd_tx, file_tx, gql_tx, posts_tx);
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
            let staged = rt.block_on(policy.run(cmd_rx, events, done_rx, upd_rx, file_rx, gql_rx, posts_rx));
            // Stops the runtime without waiting on downloads, then installs any staged update.
            rt.shutdown_background();
            if let Some(staged) = staged {
                update::finish(staged);
            }
        })
        .expect("spawn policy thread");
    PolicyParts { client: PolicyClient { tx: cmd_tx, claims }, events: ev_rx, thread }
}

/// The coordinator: takes commands and messages, and passes each to the part that owns the subject.
struct Policy {
    rec: Recording,
    updater: Updater,
    posts: posts::PostsMonitor,
    web_server: WebServer,
    /// Lines left by the startup config resets, logged once the loop starts.
    startup_log: Vec<String>,
}

impl Policy {
    fn new(
        settings: Settings,
        engine: EngineClient,
        events: UnboundedSender<PolicyEvent>,
        upd_tx: UnboundedSender<UpdateMsg>,
        file_tx: UnboundedSender<FileJob>,
        gql_tx: UnboundedSender<GqlJob>,
        posts_tx: UnboundedSender<posts::PostsMsg>,
    ) -> Self {
        let out = events.clone();
        let sink: posts::PostsSink = Box::new(move |o| {
            let _ = out.send(match o {
                posts::PostsOutput::Event(e) => PolicyEvent::Posts(e),
                posts::PostsOutput::Log(line) => PolicyEvent::Log(line),
                posts::PostsOutput::NotificationClicked => PolicyEvent::NotificationClicked(Some(NotificationPage::Posts)),
            });
        });
        let mut posts = posts::PostsMonitor::new(sink, posts_tx, settings.default_output_dir.clone());
        posts.set_global_notify(&settings.notifications);
        posts.set_global_players(&settings.players);
        posts.set_log_new(settings.log_new);
        posts.time_first_checks(settings.startup_delay.posts);
        let (probe_tx, probe_rx) = mpsc::unbounded_channel();
        let jobs = JobChannels { files: file_tx, gql: gql_tx, probes: probe_tx, probes_rx: Some(probe_rx) };
        Self {
            rec: Recording::new(settings, engine, events, jobs),
            updater: Updater::new(update::load_config(), upd_tx),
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
    ) -> Option<update::Staged> {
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
        let mut probe_msgs = self.rec.jobs.probes_rx.take().expect("probe receiver");
        self.emit(PolicyEvent::LogHistory(uilog::tail(LOG_HISTORY_MAX)));
        self.log(format!("--- session started (v{}) ---", update::CURRENT));
        for line in std::mem::take(&mut self.startup_log) {
            self.log(line);
        }
        self.rec.emit_settings();
        self.web_apply();
        self.emit_update_config();
        self.rec.emit_live();
        self.rec.emit_skips();
        self.rec.emit_last_live();
        self.posts.emit_snapshot();
        self.rec.start_backfill();
        outpath::clear_sidecars();
        self.rec.sync_overrides();
        self.rec.resume_stale_skips();
        self.rec.run_schedules();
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
                        self.rec.on_engine_event(e);
                        while let Ok(e) = engine_events.try_recv() {
                            self.rec.on_engine_event(e);
                        }
                        self.rec.flush_live();
                        self.rec.flush_warnings();
                    }
                    None => break,
                },
                _ = &mut engine_done => break,
                _ = update_tick.tick() => self.check_now(),
                _ = restart_tick.tick() => self.rec.expire_warnings(),
                _ = schedule_tick.tick() => self.rec.run_schedules(),
                _ = posts_tick.tick() => {
                    let _t = crate::perf::timer("policy.posts_tick", 30);
                    self.posts.tick()
                }
                _ = delay_tick.tick() => {
                    let _t = crate::perf::timer("policy.delay_tick", 30);
                    for e in crate::persist::take_errors() {
                        self.log(e);
                    }
                    self.rec.tick();
                }
                msg = update_msgs.recv() => {
                    if let Some(m) = msg {
                        self.on_update_msg(m);
                    }
                }
                msg = file_msgs.recv() => {
                    if let Some(m) = msg {
                        let _t = crate::perf::timer("policy.file_job", 30);
                        self.rec.on_file_job(m);
                    }
                }
                msg = gql_msgs.recv() => {
                    if let Some(m) = msg {
                        self.rec.on_gql_job(m);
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
                        self.rec.on_probe(m);
                    }
                }
            }
        }
        while let Ok(e) = engine_events.try_recv() {
            self.rec.on_engine_event(e);
        }
        self.rec.flush_live();
        self.posts.flush_saves(true);
        crate::persist::flush();
        self.updater.take_staged()
    }

    fn emit(&self, ev: PolicyEvent) {
        self.rec.emit(ev);
    }

    fn emit_update_config(&self) {
        self.emit(PolicyEvent::Update(self.updater.config_event()));
    }

    fn log(&self, msg: impl Into<String>) {
        self.rec.log(msg);
    }
}

#[cfg(test)]
mod tests;

#[cfg(all(test, unix))]
mod e2e;
