//! Policy layer: owns the config files, applies edits, tells the engine to reload and decides when it records.

use crate::api::{
    now_secs, Command, Control, EngineClient, Event, GlobalNotify, Players, ProcessInfo, Quality, RecorderId, RecorderState,
    Settings, Site, SiteId, SiteKey, StartupDelay, Streamer, StreamerId, StreamerOptions, StreamerStatus, WebConfig, WebStatus, LOG_HISTORY_MAX,
};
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
mod priority;
mod probe;
mod quality;
mod quick;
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
use live::{LiveTracker, PartRecord};
use notify::{Gate, Kind, LiveStatus, Message, Targets};
use quality::QualityTracker;
use quick::{Fire, QuickChecks};
use restarts::{Change, RestartTracker};
use segments::{Plan, Splitter, Step};
use stalls::{Restart, StallChips, StallRestarts};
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
            policy.web = Some(host);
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
    update_cfg: UpdateConfig,
    available: Option<update::Available>,
    installing: bool,
    upd_tx: UnboundedSender<UpdateMsg>,
    files: FileTracker,
    restarts: RestartTracker,
    warnings: WarnTracker,
    stall_chips: StallChips,
    stall_restarts: StallRestarts,
    /// Output lines waiting to be sent to front ends, per recording.
    pending_output: HashMap<RecorderId, Vec<String>>,
    last_files: HashMap<RecorderId, RecordingFile>,
    gate: Gate,
    file_tx: UnboundedSender<FileJob>,
    gql_tx: UnboundedSender<GqlJob>,
    /// Running recorders as (streamer id, root pid), used for log toggle markers.
    recorder_pids: HashMap<RecorderId, (StreamerId, u32)>,
    /// When each running recorder started, for the elapsed time in output log messages.
    recorder_started: HashMap<RecorderId, Instant>,
    /// Seconds into each recorder's run at which output patterns matched, for the exit summary.
    recorder_hits: HashMap<RecorderId, warnings::HitTimes>,
    /// Latest status the engine reported for each streamer.
    statuses: HashMap<StreamerId, StreamerStatus>,
    /// Live streamers whose recording is held back by an intro delay.
    waiting: HashSet<StreamerId>,
    /// Streamers whose current part was prepared but whose recorder has not started yet.
    part_pending: HashSet<StreamerId>,
    /// Set once the engine has been told to shut down, so no new recordings are prepared.
    shutting_down: bool,
    /// Follows each streamer's recorders and the split in flight.
    splitter: Splitter,
    /// Recorders stopped on purpose by a split, so their exit is not a restart.
    retiring: HashSet<RecorderId>,
    /// Part-1 files to rename once the recorder writing them has exited.
    rename_on_exit: HashMap<RecorderId, (StreamerId, PathBuf)>,
    /// The part number in the recorder arguments last sent to the engine for each streamer.
    override_part: HashMap<StreamerId, u32>,
    /// Streamers already told to stop for a higher-priority one, so the stop is logged once.
    evicting: HashSet<StreamerId>,
    /// Names of the streamers evicted for a held live notification, by the streamer it is for.
    evicted_notes: HashMap<StreamerId, Vec<String>>,
    /// Arms against each recording's probed quality and finds higher qualities worth restarting for.
    quality: QualityTracker,
    /// Arms and schedules the quick re-check after a confirmed recording ends.
    quick: QuickChecks,
    probe_tx: UnboundedSender<ProbeMsg>,
    probe_rx: Option<UnboundedReceiver<ProbeMsg>>,
    posts: posts::PostsMonitor,
    /// The web front end; `None` once shutdown begins and in tests.
    web: Option<Box<dyn WebHost>>,
    web_status: WebStatus,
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
            update_cfg: update::load_config(),
            available: None,
            installing: false,
            upd_tx,
            files: FileTracker::default(),
            restarts: RestartTracker::default(),
            warnings: WarnTracker::default(),
            stall_chips: StallChips::default(),
            stall_restarts: StallRestarts::default(),
            pending_output: HashMap::new(),
            last_files: HashMap::new(),
            gate: Gate::default(),
            file_tx,
            gql_tx,
            recorder_pids: HashMap::new(),
            recorder_started: HashMap::new(),
            recorder_hits: HashMap::new(),
            statuses: HashMap::new(),
            waiting: HashSet::new(),
            part_pending: HashSet::new(),
            shutting_down: false,
            splitter: Splitter::default(),
            retiring: HashSet::new(),
            rename_on_exit: HashMap::new(),
            override_part: HashMap::new(),
            evicting: HashSet::new(),
            evicted_notes: HashMap::new(),
            quality: QualityTracker::default(),
            quick: QuickChecks::default(),
            probe_tx,
            probe_rx: Some(probe_rx),
            posts,
            web: None,
            web_status: WebStatus::Off,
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
        let mut probe_msgs = self.probe_rx.take().expect("probe receiver");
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
        self.emit(PolicyEvent::Update(UpdateEvent::Config(self.update_cfg)));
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
mod tests {
    use super::*;
    use crate::api::{CheckEvery, FolderLayout, StreamChecker};

    #[test]
    fn clip_line_cuts_on_a_char_boundary() {
        let long = "é".repeat(MAX_OUTPUT_LINE_CHARS + 5);
        assert_eq!(clip_line(&long).chars().count(), MAX_OUTPUT_LINE_CHARS);
        assert_eq!(clip_line("short"), "short");
    }

    fn site(id: SiteId, output_dir: &str) -> Site {
        Site {
            id,
            name: "s".into(),
            site_key: String::new(),
            exe_path: "yt-dlp".into(),
            check_every: CheckEvery { normal: Some(60), ..Default::default() },
            check_every_live: None,
            checker_args: String::new(),
            recorder_args: String::new(),
            url_template: String::new(),
            output_dir: output_dir.into(),
            folder_layout: FolderLayout::default(),
            log_checker_stdout: false,
            log_checker_stderr: false,
            end_after_minutes: Some(30),
            file_exists_grace_secs: Some(60),
            growth_grace_secs: Some(60),
            stall_window_secs: Some(120),
            file_check_interval_secs: Some(30),
            warning_clear_minutes: Some(0),
            restart_threshold: Some(1),
            forward_output: false,
            interrupt_patterns: String::new(),
            error_patterns: String::new(),
            warn_interrupts: true,
            warn_errors: true,
            color: None,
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
            warnings_enabled: true,
            flash_stalled: true,
            flash_restarts: true,
            flash_interrupts: true,
            flash_errors: true,
            notify_interrupts: false,
            notify_errors: false,
            warn_stalled: true,
            warn_restarts: true,
            split_enabled: false,
            split_minutes: None,
            auto_suffix: true,
            paused: false,
            upgrade_quality: false,
            quick_check: false,
            quick_check_secs: None,
            restart_stalled: true,
            new_priority: crate::api::CheckPriority::Normal,
            stream_checker: StreamChecker::default(),
            gallery_dl_exe: String::new(),
            gallery_dl_args: String::new(),
            video_player: String::new(),
            image_player: String::new(),
        }
    }

    #[test]
    fn output_dir_prefers_site_then_global() {
        let mut s = Settings {
            next_id: 1,
            default_output_dir: "/global".into(),
            max_recordings: None,
            notifications: Default::default(),
            web: Default::default(),
            startup_delay: Default::default(),
            players: Default::default(),
            log_new: false,
            sites: vec![site(1, " /custom "), site(2, "  ")],
            streamers: Vec::new(),
        };
        assert_eq!(output_dir(&s, 1), "/custom");
        assert_eq!(output_dir(&s, 2), "/global");
        assert_eq!(output_dir(&s, 99), "/global");
        s.default_output_dir = "/other".into();
        assert_eq!(output_dir(&s, 2), "/other");
    }

    #[test]
    fn derive_name_uses_last_segment() {
        assert_eq!(derive_name("https://www.youtube.com/@someone/live"), "someone");
        assert_eq!(derive_name("https://www.twitch.tv/name/"), "name");
    }
}

#[cfg(all(test, unix))]
mod e2e {
    use super::*;
    use crate::api::{CheckEvery, FolderLayout, StreamChecker};
    use crate::testutil::Sandbox;
    use std::time::Duration;

    async fn wait_for(p: &mut PolicyParts, secs: u64, mut pred: impl FnMut(&PolicyEvent) -> bool) -> PolicyEvent {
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
    fn edits_are_saved_and_reach_the_engine() {
        let sb = Sandbox::new("policy");
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            let mut p = start(crate::web::host, Vec::new());
            p.client.send(PolicyCommand::AddSite(NewSite {
                name: "Fake".into(),
                exe_path: sb.script.to_string_lossy().into(),
                check_every: CheckEvery { normal: Some(5), ..Default::default() },
                check_every_live: None,
                checker_args: "--dump-json {urls}".into(),
                recorder_args: "RECORD {url}".into(),
                url_template: "https://x.test/{username}".into(),
                output_dir: sb.dir.join("out").to_string_lossy().into(),
                folder_layout: FolderLayout::default(),
                log_checker_stdout: false,
                log_checker_stderr: false,
                end_after_minutes: Some(30),
                file_exists_grace_secs: Some(60),
                growth_grace_secs: Some(60),
                stall_window_secs: Some(120),
                file_check_interval_secs: Some(30),
                warning_clear_minutes: Some(1440),
                restart_threshold: Some(1),
                forward_output: false,
                interrupt_patterns: String::new(),
                error_patterns: String::new(),
                warn_interrupts: true,
                warn_errors: true,
                color: None,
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
                warnings_enabled: true,
                flash_stalled: true,
                flash_restarts: true,
                flash_interrupts: true,
                flash_errors: true,
                notify_interrupts: false,
                notify_errors: false,
                warn_stalled: true,
                warn_restarts: true,
                split_enabled: false,
                split_minutes: None,
                auto_suffix: true,
                paused: false,
                upgrade_quality: false,
                quick_check: false,
                quick_check_secs: None,
                restart_stalled: true,
                new_priority: crate::api::CheckPriority::Normal,
                stream_checker: StreamChecker::default(),
                gallery_dl_exe: String::new(),
                gallery_dl_args: String::new(),
                video_player: String::new(),
                image_player: String::new(),
            }));
            let ev = wait_for(&mut p, 10, |e| matches!(e, PolicyEvent::Settings(s) if !s.sites.is_empty())).await;
            let PolicyEvent::Settings(s) = ev else { unreachable!() };
            let site_id = s.sites[0].id;

            p.client.send(PolicyCommand::AddStreamer { site_id, name: String::new(), username: "live1".into() });
            let ev = wait_for(&mut p, 60, |e| matches!(e, PolicyEvent::Engine(Event::ProcessUpdate(i)) if i.ytdlp.is_some())).await;
            let PolicyEvent::Engine(Event::ProcessUpdate(info)) = ev else { unreachable!() };
            assert_eq!(info.streamer_name, "live1");
            let saved = settings::try_load().unwrap();
            assert_eq!(saved.streamers.len(), 1);

            let options = StreamerOptions { log_stdout: true, log_stderr: false, ..Default::default() };
            p.client.send(PolicyCommand::SetStreamerOptions { id: info.streamer_id, options: options.clone() });
            wait_for(&mut p, 10, |e| matches!(e, PolicyEvent::Settings(s) if s.streamers[0].options == options)).await;
            assert_eq!(settings::try_load().unwrap().streamers[0].options, options);

            p.client.send(PolicyCommand::SetStreamerEnabled { id: info.streamer_id, enabled: false });
            wait_for(&mut p, 30, |e| matches!(e, PolicyEvent::Engine(Event::ProcessRemoved(_)))).await;
            assert!(!settings::try_load().unwrap().streamers[0].enabled);

            p.client.send(PolicyCommand::Shutdown);
            let thread = p.thread;
            tokio::task::spawn_blocking(move || thread.join()).await.unwrap().unwrap();
        });
    }

    fn bare_policy() -> (Policy, UnboundedReceiver<Command>) {
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let (ev_tx, _) = mpsc::unbounded_channel();
        let (upd_tx, _) = mpsc::unbounded_channel();
        let (file_tx, _) = mpsc::unbounded_channel();
        let (gql_tx, _) = mpsc::unbounded_channel();
        let (posts_tx, _) = mpsc::unbounded_channel();
        (Policy::new(EngineClient::new(cmd_tx), ev_tx, upd_tx, file_tx, gql_tx, posts_tx), cmd_rx)
    }

    fn one_streamer(p: &mut Policy, options: StreamerOptions, enabled: bool) {
        let site = new_site(Preset::Blank).into_site(1);
        let streamer = Streamer { id: 2, site_id: 1, name: "n".into(), url: "u".into(), enabled, options, schedule_runs: Default::default() };
        p.settings = Settings { next_id: 10, default_output_dir: "out".into(), max_recordings: None, notifications: Default::default(), web: Default::default(), startup_delay: Default::default(), players: Default::default(), log_new: false, sites: vec![site], streamers: vec![streamer] };
    }

    fn live_status(p: &mut Policy, recording: bool, checked: u64) {
        let status = StreamerStatus { live: true, recording, last_checked: Some(checked), check_failed: false, quality: None };
        p.on_engine_event(Event::StreamerStatus { id: 2, status });
    }

    fn sent(rx: &mut UnboundedReceiver<Command>) -> Vec<Command> {
        std::iter::from_fn(|| rx.try_recv().ok()).collect()
    }

    fn delay(minutes: u64) -> StreamerOptions {
        StreamerOptions { intro_delay_enabled: true, intro_delay_minutes: minutes, ..Default::default() }
    }

    #[test]
    fn schedule_past_its_end_disables_the_streamer_once() {
        let _sb = Sandbox::new("policy-schedule");
        let (mut p, _rx) = bare_policy();
        let now = chrono::Local::now().naive_local();
        let schedule = crate::api::Schedule {
            enabled: true,
            one_off_start: Some(now - chrono::Duration::hours(2)),
            one_off_end: Some(now - chrono::Duration::hours(1)),
            ..Default::default()
        };
        one_streamer(&mut p, StreamerOptions { schedule, ..Default::default() }, true);
        p.run_schedules();
        assert!(!p.settings.streamers[0].enabled);
        assert!(p.settings.streamers[0].schedule_runs.last_disable.is_some());

        p.settings.streamers[0].enabled = true;
        p.run_schedules();
        assert!(p.settings.streamers[0].enabled);
    }

    fn two_streamers(p: &mut Policy, max: Option<u32>) {
        let site = new_site(Preset::Blank).into_site(1);
        let mk = |id, name: &str| Streamer {
            id,
            site_id: 1,
            name: name.into(),
            url: "u".into(),
            enabled: true,
            options: StreamerOptions::default(),
            schedule_runs: Default::default(),
        };
        p.settings = Settings {
            next_id: 10,
            default_output_dir: "out".into(),
            max_recordings: max,
            notifications: Default::default(),
            web: Default::default(),
            startup_delay: Default::default(),
            players: Default::default(),
            log_new: false,
            sites: vec![site],
            streamers: vec![mk(2, "hi"), mk(3, "lo")],
        };
    }

    fn set_status(p: &mut Policy, id: StreamerId, live: bool, recording: bool) {
        let status = StreamerStatus { live, recording, last_checked: Some(now_secs()), check_failed: false, quality: None };
        p.on_engine_event(Event::StreamerStatus { id, status });
    }

    #[test]
    fn higher_priority_streamer_evicts_the_lowest_at_the_limit() {
        let _sb = Sandbox::new("policy-evict");
        let (mut p, mut rx) = bare_policy();
        two_streamers(&mut p, Some(1));
        set_status(&mut p, 3, true, true);
        sent(&mut rx);
        set_status(&mut p, 2, true, false);
        let cmds = sent(&mut rx);
        assert!(cmds.iter().any(|c| matches!(c, Command::StartRecording { id: 2 })));
        assert!(cmds.iter().any(|c| matches!(c, Command::StopRecording { id: 3 })));
    }

    #[test]
    fn lower_priority_streamer_waits_then_starts_when_a_slot_frees() {
        let _sb = Sandbox::new("policy-wait");
        let (mut p, mut rx) = bare_policy();
        two_streamers(&mut p, Some(1));
        set_status(&mut p, 2, true, true);
        sent(&mut rx);
        set_status(&mut p, 3, true, false);
        assert!(sent(&mut rx).is_empty());
        set_status(&mut p, 2, false, false);
        assert!(sent(&mut rx).iter().any(|c| matches!(c, Command::StartRecording { id: 3 })));
    }

    #[test]
    fn always_record_starts_at_the_limit_and_evicts_the_lowest() {
        let _sb = Sandbox::new("policy-always");
        let (mut p, mut rx) = bare_policy();
        two_streamers(&mut p, Some(1));
        p.settings.streamers[0].options.always_record = true;
        set_status(&mut p, 3, true, true);
        sent(&mut rx);
        set_status(&mut p, 2, true, false);
        let cmds = sent(&mut rx);
        assert!(cmds.iter().any(|c| matches!(c, Command::StartRecording { id: 2 })));
        assert!(cmds.iter().any(|c| matches!(c, Command::StopRecording { id: 3 })));
    }

    #[test]
    fn live_streamer_without_a_delay_is_started() {
        let _sb = Sandbox::new("policy-start");
        let (mut p, mut rx) = bare_policy();
        one_streamer(&mut p, StreamerOptions::default(), true);
        live_status(&mut p, false, now_secs());
        assert!(matches!(sent(&mut rx).as_slice(), [Command::StartRecording { id: 2 }]));
    }

    #[test]
    fn restarted_recording_moves_to_the_next_part() {
        let _sb = Sandbox::new("policy-restart-part");
        let (mut p, mut rx) = bare_policy();
        one_streamer(&mut p, StreamerOptions::default(), true);
        let now = now_secs();
        live_status(&mut p, false, now);
        assert!(matches!(sent(&mut rx).as_slice(), [Command::StartRecording { id: 2 }]));
        live_status(&mut p, true, now + 1);
        sent(&mut rx);
        live_status(&mut p, false, now + 2);
        let cmds = sent(&mut rx);
        assert!(
            matches!(cmds.as_slice(), [Command::SetRecorderOverride { streamer_id: 2, args: Some(a) }, Command::StartRecording { id: 2 }] if a.contains("_part2")),
            "{cmds:?}"
        );
    }

    #[test]
    fn restart_queues_the_part_one_rename_instead_of_doing_it() {
        let _sb = Sandbox::new("policy-restart-queued-rename");
        let (mut p, mut rx) = bare_policy();
        one_streamer(&mut p, StreamerOptions::default(), true);
        let now = now_secs();
        live_status(&mut p, false, now);
        live_status(&mut p, true, now + 1);
        sent(&mut rx);
        let rec = p.live.part(2).cloned().unwrap();
        p.live.set_part(2, PartRecord { file: Some("/rec/a.mp4".into()), ..rec });
        live_status(&mut p, false, now + 2);
        sent(&mut rx);
        let rec = p.live.part(2).unwrap();
        assert_eq!((rec.part, rec.file.as_deref(), rec.pending_one.as_deref()), (2, None, Some("/rec/a.mp4")));
    }

    #[test]
    fn no_part_is_prepared_once_shutdown_begins() {
        let _sb = Sandbox::new("policy-shutdown-part");
        let (mut p, mut rx) = bare_policy();
        one_streamer(&mut p, StreamerOptions::default(), true);
        let now = now_secs();
        live_status(&mut p, false, now);
        live_status(&mut p, true, now + 1);
        p.handle(PolicyCommand::Shutdown);
        sent(&mut rx);
        live_status(&mut p, false, now + 2);
        assert!(sent(&mut rx).is_empty());
        assert_eq!(p.live.part(2).map(|r| r.part), Some(1));
    }

    #[test]
    fn restart_reuses_the_part_number_when_no_file_was_created() {
        let _sb = Sandbox::new("policy-restart-unused-part");
        let (mut p, mut rx) = bare_policy();
        one_streamer(&mut p, StreamerOptions::default(), true);
        let now = now_secs();
        live_status(&mut p, false, now);
        live_status(&mut p, true, now + 1);
        sent(&mut rx);
        let rec = p.live.part(2).cloned().unwrap();
        p.live.set_part(2, PartRecord { unused: true, ..rec });
        live_status(&mut p, false, now + 2);
        let cmds = sent(&mut rx);
        assert!(matches!(cmds.as_slice(), [Command::StartRecording { id: 2 }]), "{cmds:?}");
        assert_eq!(p.live.part(2).map(|r| (r.part, r.unused)), Some((1, false)));
    }

    #[test]
    fn failed_starts_do_not_advance_the_part() {
        let _sb = Sandbox::new("policy-failed-start");
        let (mut p, mut rx) = bare_policy();
        one_streamer(&mut p, StreamerOptions::default(), true);
        let now = now_secs();
        for i in 0..3 {
            live_status(&mut p, false, now + i);
        }
        let cmds = sent(&mut rx);
        assert!(cmds.iter().all(|c| matches!(c, Command::StartRecording { id: 2 })), "{cmds:?}");
        assert_eq!(p.live.part(2).map(|r| r.part), Some(1));
    }

    #[test]
    fn restart_keeps_the_name_when_auto_suffix_and_split_are_off() {
        let _sb = Sandbox::new("policy-restart-plain");
        let (mut p, mut rx) = bare_policy();
        one_streamer(&mut p, StreamerOptions { auto_suffix: Some(false), ..Default::default() }, true);
        let now = now_secs();
        live_status(&mut p, false, now);
        live_status(&mut p, false, now + 1);
        let cmds = sent(&mut rx);
        assert!(matches!(cmds.as_slice(), [Command::StartRecording { id: 2 }, Command::StartRecording { id: 2 }]), "{cmds:?}");
    }

    fn quality_status(p: &mut Policy, recording: bool, checked: u64, quality: Quality) {
        let status = StreamerStatus { live: true, recording, last_checked: Some(checked), check_failed: false, quality: Some(quality) };
        p.on_engine_event(Event::StreamerStatus { id: 2, status });
    }

    fn probed(p: &mut Policy, quality: Quality) {
        p.on_probe(ProbeMsg { streamer_id: 2, result: Ok(quality) });
    }

    /// Runs a live stream offering `first`, a recording probed at `probe`, then a check offering `later`; true when the recording is stopped.
    fn upgrade_stops(options: StreamerOptions, first: Quality, probe: Quality, later: Quality) -> bool {
        let (mut p, mut rx) = bare_policy();
        one_streamer(&mut p, options, true);
        let now = now_secs();
        quality_status(&mut p, false, now, first);
        quality_status(&mut p, true, now + 1, first);
        probed(&mut p, probe);
        quality_status(&mut p, true, now + 2, later);
        sent(&mut rx).iter().any(|c| matches!(c, Command::StopRecording { id: 2 }))
    }

    #[test]
    fn armed_recording_restarts_once_into_the_next_part_when_the_stream_offers_more() {
        let _sb = Sandbox::new("policy-upgrade-quality");
        let (mut p, mut rx) = bare_policy();
        one_streamer(&mut p, StreamerOptions { upgrade_quality: Some(true), ..Default::default() }, true);
        let (low, high) = (Quality::new(1280, 720, None), Quality::new(1920, 1080, None));
        let now = now_secs();
        quality_status(&mut p, false, now, low);
        quality_status(&mut p, true, now + 1, low);
        probed(&mut p, low);
        sent(&mut rx);
        quality_status(&mut p, true, now + 2, high);
        let cmds = sent(&mut rx);
        assert!(cmds.iter().any(|c| matches!(c, Command::StopRecording { id: 2 })), "{cmds:?}");
        assert!(p.live.upgraded(2));
        quality_status(&mut p, false, now + 3, high);
        let cmds = sent(&mut rx);
        assert!(
            matches!(cmds.as_slice(), [Command::SetRecorderOverride { streamer_id: 2, args: Some(a) }, Command::StartRecording { id: 2 }] if a.contains("_part2")),
            "{cmds:?}"
        );
        quality_status(&mut p, true, now + 4, high);
        probed(&mut p, low);
        quality_status(&mut p, true, now + 5, high);
        assert!(!sent(&mut rx).iter().any(|c| matches!(c, Command::StopRecording { .. })));
    }

    #[test]
    fn site_setting_applies_unless_the_streamer_overrides_it() {
        let _sb = Sandbox::new("policy-upgrade-inherit");
        let (low, high) = (Quality::new(1280, 720, None), Quality::new(1920, 1080, None));
        assert!(upgrade_stops(StreamerOptions::default(), low, low, high));
        assert!(!upgrade_stops(StreamerOptions { upgrade_quality: Some(false), ..Default::default() }, low, low, high));
    }

    #[test]
    fn unarmed_recording_is_never_restarted() {
        let _sb = Sandbox::new("policy-upgrade-unarmed");
        let (low, high, higher) = (Quality::new(1280, 720, None), Quality::new(1920, 1080, None), Quality::new(2560, 1440, None));
        assert!(!upgrade_stops(StreamerOptions::default(), high, low, higher));
    }

    #[test]
    fn intro_delay_holds_the_start_until_it_ends() {
        let _sb = Sandbox::new("policy-hold");
        let (mut p, mut rx) = bare_policy();
        one_streamer(&mut p, delay(15), true);
        live_status(&mut p, false, now_secs() - 600);
        assert!(sent(&mut rx).is_empty());
        assert!(p.waiting.contains(&2));

        p.settings.streamers[0].options.intro_delay_minutes = 5;
        p.release_due_delays();
        assert!(matches!(sent(&mut rx).as_slice(), [Command::StartRecording { id: 2 }]));
        assert!(!p.waiting.contains(&2));
    }

    #[test]
    fn intro_delay_never_stops_a_running_recording() {
        let _sb = Sandbox::new("policy-running");
        let (mut p, mut rx) = bare_policy();
        one_streamer(&mut p, delay(15), true);
        live_status(&mut p, true, now_secs() - 60);
        assert!(sent(&mut rx).is_empty());
        assert!(p.waiting.is_empty());
    }

    #[test]
    fn disabled_streamer_is_stopped_and_not_started() {
        let _sb = Sandbox::new("policy-disabled");
        let (mut p, mut rx) = bare_policy();
        one_streamer(&mut p, StreamerOptions::default(), false);
        live_status(&mut p, true, now_secs());
        assert!(matches!(sent(&mut rx).as_slice(), [Command::StopRecording { id: 2 }]));
        live_status(&mut p, false, now_secs() + 60);
        assert!(sent(&mut rx).is_empty());
    }
}
