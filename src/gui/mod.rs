//! The iced GUI. It only talks to the policy layer through `crate::policy`.

mod draft;
mod drives;
mod events;
mod reducer;
mod files;
mod files_view;
mod frequency;
pub(crate) mod logcolor;
mod logs;
mod logs_view;
mod notify_view;
mod web_view;
#[cfg(target_os = "linux")]
mod desktop;
#[cfg(windows)]
mod winicon;
mod posts;
mod posts_view;
mod priority;
mod priority_view;
mod rates;
mod rates_view;
mod skin;
mod view;

use crate::api::*;
use crate::prefs;
use draft::*;
use events::engine_stream;
use chrono::{Local, NaiveDate, NaiveDateTime, NaiveTime};
use crate::disks;
use crate::notify::{self, Targets};
use crate::policy::update::UpdateConfig;
use crate::policy::{PolicyClient, PolicyCommand, PolicyEvent, RecordingFile, UpdateEvent, WarningChip, Warnings};
use crate::sites::{new_site, preset_for_name, NewSite, Preset, DEFAULT_SITE_COLOR};
use iced::futures::{SinkExt, Stream};
use iced::{window, Point, Size, Subscription, Task, Theme};
use skin::{Skin, ThemeKind};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedReceiver;

/// Quick-pick colours shown under the site colour field.
pub const SITE_SWATCHES: [&str; 10] = [
    "#9146FF", "#FF0000", "#F89C1C", "#53FC18", "#25F4EE", "#FF2BD6", "#FFD24A", "#7AA2F7", "#F38BA8", "#B8FFC8",
];

/// Draft key for the unsaved blank site; real site ids start at 1.
pub const NEW_SITE_ID: SiteId = 0;

static EVENTS: Mutex<Option<UnboundedReceiver<PolicyEvent>>> = Mutex::new(None);
/// How many times the monitor size is read again at startup while it is not known yet.
const FIT_MAX_TRIES: u8 = 20;
/// Latest window size, read when the app exits.
static LAST_SIZE: Mutex<Option<(f32, f32)>> = Mutex::new(None);

/// Hands the policy event stream to the GUI subscription.
pub fn install_event_stream(rx: UnboundedReceiver<PolicyEvent>) {
    *EVENTS.lock().unwrap() = Some(rx);
}

pub fn run(client: PolicyClient) -> iced::Result {
    let (win_w, win_h) = prefs::startup_window_size();
    #[cfg(target_os = "linux")]
    desktop::install();
    #[cfg(windows)]
    winicon::start();
    let (vsync, antialiasing) = (prefs::load_vsync(), prefs::load_antialiasing());
    crate::perf::note(&format!("graphics: vsync={vsync} antialiasing={antialiasing}"));
    let result = iced::application(move || App::new(client.clone()), App::update, App::view)
        .title("jj-dlp")
        .subscription(App::subscription)
        .theme(App::theme)
        .scale_factor(App::scale_factor)
        .window(window_settings(win_w, win_h))
        .settings(iced::Settings { antialiasing, vsync, ..Default::default() })
        .font(iced_aw::ICED_AW_FONT_BYTES)
        .run();
    save_size_on_exit();
    result
}

/// The main window's settings, with the Linux app id that links it to its launcher entry.
fn window_settings(w: f32, h: f32) -> window::Settings {
    #[allow(unused_mut)]
    let mut settings = window::Settings { size: Size::new(w, h), position: window::Position::Centered, icon: app_icon(), ..Default::default() };
    #[cfg(target_os = "linux")]
    {
        settings.platform_specific.application_id = desktop::APP_ID.to_string();
    }
    settings
}

/// Writes the last window size to gui.json when remembering is on.
fn save_size_on_exit() {
    if !prefs::load_remember_size() {
        return;
    }
    if let Some((w, h)) = *LAST_SIZE.lock().unwrap() {
        prefs::save_window_size(w, h);
    }
}

/// Loads the embedded 128x128 RGBA window icon.
fn app_icon() -> Option<window::Icon> {
    window::icon::from_rgba(include_bytes!("../../assets/icon_128.rgba").to_vec(), 128, 128).ok()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Livestreams,
    Posts,
    Processes,
    Files,
    Settings,
    Log,
}

/// Sub-pages of the Log tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogTab {
    Engine,
    Output,
}

/// Sub-pages of the Settings tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    Sites,
    Posts,
    Frequency,
    Priority,
    Rates,
    Notifications,
    General,
    WebUi,
}

/// Sub-pages of the Settings > Notifications tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotifyTab {
    Livestreams,
    Posts,
    General,
}

/// Where the update banner is in its flow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateStage {
    Idle,
    Confirm,
    Installing,
}

/// A release the policy layer found.
#[derive(Debug, Clone)]
pub struct UpdateInfo {
    pub version: String,
    pub is_rc: bool,
}

#[derive(Debug, Clone)]
pub enum Msg {
    PolicyBatch(Vec<PolicyEvent>),
    Tick(#[allow(dead_code)] Instant),
    Anim(#[allow(dead_code)] Instant),
    SetTab(Tab),
    Files(files::FilesMsg),
    Posts(posts::PostsMsg),
    Priority(priority::PriorityMsg),
    Frequency(frequency::FrequencyMsg),
    SetSettingsTab(SettingsTab),
    SetNotifyTab(NotifyTab),
    PickNotifySite(SiteId),
    PickNotifyPostSite(crate::posts::SiteId),
    SetDisableNotifications(bool),
    SetDisableWarnings(bool),
    SetDelayLive(bool),
    SetDelayPosts(bool),
    GlobalNtfyEdit(String),
    GlobalNtfySave,
    GlobalNtfyRandomize,
    GlobalNtfyRevert,
    SetLogTab(LogTab),
    SetLogFilter(String),
    Logs(logs::LogsMsg),
    ThemeChosen(ThemeKind),
    OpenConfigDir,
    OpenRecording(RecorderId),
    OpenUrl(String),
    HoverUrl(Option<StreamerId>),
    NewStreamerUsername(String),
    PickStreamerSite(SiteTarget),
    AddStreamer,
    RemoveStreamer(StreamerId),
    ToggleStreamer(StreamerId, bool),
    SkipStream(StreamerId),
    /// Opens (`Some`) or closes (`None`) a streamer's settings popup.
    StreamerSettings(Option<StreamerId>),
    /// Opens (`Some`) or closes (`None`) the check-priority popup of a streamer.
    PriorityMenu(Option<StreamerId>),
    SetStreamerPriority(StreamerId, CheckPriority),
    StreamerEdit(StreamerId, StreamerField),
    OpenSchedulePicker(StreamerId, PickerTarget),
    CloseSchedulePicker,
    SchedulePicked(StreamerId, StreamerField),
    SaveStreamer(StreamerId),
    RevertStreamer(StreamerId),
    DefaultsStreamer(StreamerId),
    PickSettingsSite(SiteSel),
    DiscardSite,
    /// Starts or cancels the remove-site confirmation.
    AskRemoveSite(Option<SiteId>),
    RemoveSite(SiteId),
    SwapSites(SiteId, SiteId),
    BrowseSiteOutput(SiteId),
    SiteOutputChosen(SiteId, Option<std::path::PathBuf>),
    OpenSiteOutput(SiteId),
    Draft(SiteId, DraftField),
    SaveSite(SiteId),
    RevertSite(SiteId),
    DefaultsSite(SiteId),
    DefaultsNotify(SiteId),
    TestNotify(SiteId),
    GlobalOutEdit(String),
    GlobalOutSave,
    GlobalVideoPlayerEdit(String),
    GlobalImagePlayerEdit(String),
    GlobalPlayersSave,
    BrowseGlobalOut,
    GlobalOutChosen(Option<PathBuf>),
    OpenGlobalOut,
    Recheck,
    OpenSetup,
    CloseSetup,
    ClearWarnings,
    DismissWarning(StreamerId, WarningChip),
    CopyText(String),
    WebToggle(bool),
    WebPortEdit(String),
    WebUserEdit(String),
    WebPassEdit(String),
    WebApply,
    ToggleProc(RecorderId),
    SetWrapOutput(bool),
    CopyOutput(RecorderId),
    SetCompact(bool),
    SetSortItem(prefs::SortItem),
    ToggleSortDir,
    SetRowMin(f32),
    SetRowMax(f32),
    SaveRowRange,
    SetCompactColWidth(f32),
    SaveCompactColWidth,
    SetFullColWidth(f32),
    SaveFullColWidth,
    ResetFullView,
    SetUiScaleAuto(bool),
    SetUiScale(f32),
    ApplyUiScale,
    ResetUiScale,
    SetNameClip(f32),
    SaveNameClip,
    SetLogLines(f32),
    SaveLogLines,
    SetLogWords(logcolor::WordList, String),
    ResetLogWords,
    SetRememberSize(bool),
    SetOutlineStreamers(bool),
    SetOutlinePosts(bool),
    SetVsync(bool),
    SetAntialiasing(bool),
    SetAnimations(bool),
    ResetWindowSize,
    ResetRowRange,
    Resized(Size),
    /// The monitor size and window position read at startup, with the number of retries so far.
    FitWindow(window::Id, Option<Size>, Option<Point>, u8),
    /// Reads the monitor size and window position again.
    FitRetry(window::Id, u8),
    /// Fits the window to the monitor (size, window centre) once a new UI scale is in effect.
    ApplyFit(window::Id, Size, Option<Point>),
    UpdateClicked,
    UpdateCancel,
    UpdateConfirm,
    CheckUpdateNow,
    ShowChangelog,
    CloseChangelog,
    SetUpdateChecks(bool),
    SetIncludeRc(bool),
    /// Switches a built-in Livestreams site off (true) or on (false).
    SetLiveSiteOff(crate::api::SiteKey, bool),
    /// Switches a built-in Posts site off (true) or on (false).
    SetPostsSiteOff(crate::api::SiteKey, bool),
    StartFresh,
    AddDrive(PathBuf),
    RemoveDrive(PathBuf),
    MoveDrive(PathBuf, isize),
    DiskShowPercent(bool),
    DiskShowFree(bool),
    DiskLowGb(String),
    DiskLowPercent(String),
    DisksRefreshed(disks::Snapshot),
}

/// Most output lines kept per recording.
const OUTPUT_MAX_LINES: usize = 500;

/// A recording's newest output lines, newline-separated.
#[derive(Debug, Default)]
pub struct OutputLog {
    pub text: String,
    lines: usize,
}

impl OutputLog {
    /// Appends a line, dropping the oldest once over `OUTPUT_MAX_LINES`.
    fn push(&mut self, line: &str) {
        if self.lines > 0 {
            self.text.push('\n');
        }
        self.text.push_str(line);
        self.lines += 1;
        if self.lines > OUTPUT_MAX_LINES {
            let cut = self.text.find('\n').map_or(self.text.len(), |i| i + 1);
            self.text.drain(..cut);
            self.lines -= 1;
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct CheckInfo {
    pub at: u64,
    pub ok: bool,
    pub problem: Option<String>,
}

/// Widget id of the "Streamer username" input.
pub(crate) fn username_input_id() -> iced::widget::Id {
    iced::widget::Id::new("streamer-username")
}

/// What the add-streamer dropdown can point at: an existing site, or a preset that has no site yet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SiteTarget {
    Site(SiteId),
    Template(Preset),
}

/// What the Settings > Livestreams dropdown can point at: an existing site, a preset with no site yet, or a new blank site.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SiteSel {
    Site(SiteId),
    Template(Preset),
    New,
}

/// One entry of the Settings > Livestreams site dropdown.
#[derive(Debug, Clone, PartialEq)]
pub struct SiteSelOption {
    pub target: SiteSel,
    pub name: String,
}

impl std::fmt::Display for SiteSelOption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name)
    }
}

/// One entry of the add-streamer dropdown.
#[derive(Debug, Clone, PartialEq)]
pub struct SiteOption {
    pub target: SiteTarget,
    pub name: String,
}

impl std::fmt::Display for SiteOption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name)
    }
}

/// Scrollable id of the Posts settings site list.
pub(crate) fn posts_scroll_id() -> iced::widget::Id {
    iced::widget::Id::new("posts-sites-scroll")
}

/// Scrollable id of the Livestreams tab.
pub(crate) fn livestreams_scroll_id() -> iced::widget::Id {
    iced::widget::Id::new("livestreams-scroll")
}

/// Scrollable id of the Sites settings list.
pub(crate) fn sites_scroll_id() -> iced::widget::Id {
    iced::widget::Id::new("sites-scroll")
}

pub struct App {
    pending_jump: Option<String>,
    client: PolicyClient,
    settings: Settings,
    kind: ThemeKind,
    tab: Tab,
    statuses: HashMap<StreamerId, StreamerStatus>,
    /// Streamers a checker is on right now.
    checking: HashSet<StreamerId>,
    /// The group that has the website's turn, for each priority check group that is waiting for it.
    waiting: HashMap<(SiteId, CheckPriority), String>,
    restarts: HashMap<StreamerId, u32>,
    stalls: HashMap<StreamerId, u32>,
    warnings: HashMap<StreamerId, Warnings>,
    live_since: HashMap<StreamerId, u64>,
    skipping: HashSet<StreamerId>,
    last_live: HashMap<StreamerId, u64>,
    resolutions: HashMap<StreamerId, Quality>,
    checks: HashMap<SiteId, CheckInfo>,
    issues: HashMap<StreamerId, String>,
    notices: Vec<Notice>,
    /// True once the setup popup is closed; a new notice or an added streamer or account reopens it.
    setup_dismissed: bool,
    processes: BTreeMap<RecorderId, ProcessInfo>,
    recording_files: HashMap<RecorderId, RecordingFile>,
    log: VecDeque<String>,
    /// Number of lines ever pushed to `log`; gives each line a stable key in the Log tab.
    log_seq: u64,
    drafts: HashMap<SiteId, SiteDraft>,
    new_streamer: String,
    add_site: Option<SiteTarget>,
    streamer_settings: Option<StreamerId>,
    priority_menu: Option<StreamerId>,
    hovered_url: Option<StreamerId>,
    schedule_picker: Option<(StreamerId, PickerTarget)>,
    streamer_drafts: HashMap<StreamerId, StreamerDraft>,
    settings_tab: SettingsTab,
    notify_tab: NotifyTab,
    notify_site: Option<SiteId>,
    settings_site: Option<SiteSel>,
    /// The custom site whose "Remove site" is awaiting confirmation.
    confirm_remove_site: Option<SiteId>,
    notify_post_site: Option<crate::posts::SiteId>,
    global_ntfy: String,
    /// A random topic has been offered in the global topic box this session.
    ntfy_seeded: bool,
    log_tab: LogTab,
    /// Text the Engine log is filtered by; not saved.
    log_filter: String,
    logs: logs::LogsState,
    global_out: String,
    /// The global video and image player commands being typed.
    global_video_player: String,
    global_image_player: String,
    web_status: WebStatus,
    /// This PC's local-network address, looked up when the Web UI tab opens or the server status changes.
    web_ip: Option<String>,
    web_port: String,
    web_user: String,
    /// A new web UI password being typed; never filled from the saved hash.
    web_pass: String,
    phase: f32,
    /// True while the window has no visible size, so the pulse animation is paused.
    minimized: bool,
    now: u64,
    expanded_procs: HashSet<RecorderId>,
    output: HashMap<RecorderId, OutputLog>,
    wrap_output: bool,
    compact: bool,
    live_first: bool,
    group_by_site: bool,
    sort_key: prefs::SortKey,
    sort_asc: bool,
    row_min: f32,
    row_max: f32,
    compact_col_w: f32,
    full_col_w: f32,
    ui_scale_auto: bool,
    ui_scale: f32,
    ui_scale_draft: f32,
    auto_scale: f32,
    name_clip: f32,
    log_lines: f32,
    log_words: prefs::LogWords,
    log_match: logcolor::Matcher,
    remember_size: bool,
    vsync: bool,
    antialiasing: bool,
    animations: bool,
    /// Outline the streamer being checked on the Livestreams tab.
    outline_streamers: bool,
    /// Outline the account being checked on the Posts tab.
    outline_posts: bool,
    win_w: f32,
    win_h: f32,
    update: Option<UpdateInfo>,
    update_stage: UpdateStage,
    update_error: Option<String>,
    update_cfg: UpdateConfig,
    changelog_open: bool,
    files: files::FilesState,
    posts: posts::PostsState,
    priority: priority::PriorityState,
    frequency: frequency::FrequencyState,
    disks: disks::Snapshot,
    extra_drives: Vec<PathBuf>,
    drive_order: Vec<PathBuf>,
    disk_limits: disks::Limits,
    low_gb_text: String,
    low_percent_text: String,
    default_out: String,
    disks_dirty: bool,
    disks_busy: bool,
    disks_at: u64,
}

impl App {
    /// The folder the global output field points at; the default when blank.
    fn global_out_dir(&self) -> &str {
        let dir = self.global_out.trim();
        if dir.is_empty() { &self.default_out } else { dir }
    }

    fn new(client: PolicyClient) -> (App, Task<Msg>) {
        client.send(PolicyCommand::RequestSnapshot);
        let (row_min, row_max) = prefs::load_row_range();
        let (win_w, win_h) = prefs::startup_window_size();
        let (ui_scale_auto, ui_scale, auto_scale) = prefs::load_ui_scale();
        let log_words = prefs::load_log_words();
        let mut app = App {
            client,
            settings: crate::settings::default_settings(),
            kind: ThemeKind::from_name(&prefs::load_theme_name()),
            tab: Tab::Livestreams,
            statuses: HashMap::new(),
            checking: HashSet::new(),
            waiting: HashMap::new(),
            restarts: HashMap::new(),
            stalls: HashMap::new(),
            warnings: HashMap::new(),
            live_since: HashMap::new(),
            skipping: HashSet::new(),
            last_live: HashMap::new(),
            resolutions: HashMap::new(),
            checks: HashMap::new(),
            issues: HashMap::new(),
            notices: Vec::new(),
            setup_dismissed: false,
            processes: BTreeMap::new(),
            recording_files: HashMap::new(),
            log: VecDeque::new(),
            log_seq: 0,
            drafts: HashMap::new(),
            new_streamer: String::new(),
            add_site: None,
            pending_jump: None,
            streamer_settings: None,
            priority_menu: None,
            hovered_url: None,
            schedule_picker: None,
            streamer_drafts: HashMap::new(),
            settings_tab: SettingsTab::Sites,
            notify_tab: NotifyTab::Livestreams,
            notify_site: None,
            settings_site: None,
            confirm_remove_site: None,
            notify_post_site: None,
            global_ntfy: String::new(),
            ntfy_seeded: false,
            log_tab: LogTab::Engine,
            log_filter: String::new(),
            logs: logs::LogsState::new(),
            global_out: String::new(),
            global_video_player: String::new(),
            global_image_player: String::new(),
            web_status: WebStatus::Off,
            web_ip: None,
            web_port: String::new(),
            web_user: String::new(),
            web_pass: String::new(),
            phase: 0.0,
            minimized: false,
            now: now_secs(),
            expanded_procs: HashSet::new(),
            output: HashMap::new(),
            wrap_output: prefs::load_wrap_output(),
            compact: prefs::load_compact(),
            live_first: prefs::load_sort().0,
            group_by_site: prefs::load_sort().1,
            sort_key: prefs::load_sort().2,
            sort_asc: prefs::load_sort().3,
            row_min,
            row_max,
            compact_col_w: prefs::load_compact_col_width(),
            full_col_w: prefs::load_full_col_width(),
            ui_scale_auto,
            ui_scale,
            ui_scale_draft: ui_scale,
            auto_scale,
            name_clip: prefs::load_name_clip(),
            log_lines: prefs::load_log_lines(),
            log_words: log_words.clone(),
            log_match: logcolor::Matcher::new(&log_words),
            remember_size: prefs::load_remember_size(),
            vsync: prefs::load_vsync(),
            antialiasing: prefs::load_antialiasing(),
            animations: prefs::load_animations(),
            outline_streamers: prefs::load_outline_streamers(),
            outline_posts: prefs::load_outline_posts(),
            win_w,
            win_h,
            update: None,
            update_stage: UpdateStage::Idle,
            update_error: None,
            update_cfg: UpdateConfig::default(),
            changelog_open: crate::changelog::pending(),
            files: files::FilesState::new(),
            posts: posts::PostsState::new(),
            priority: priority::PriorityState::default(),
            frequency: frequency::FrequencyState::default(),
            disks: disks::Snapshot::default(),
            extra_drives: prefs::load_extra_drives().into_iter().map(PathBuf::from).collect(),
            drive_order: prefs::load_drive_order().into_iter().map(PathBuf::from).collect(),
            disk_limits: prefs::load_disk_limits(),
            low_gb_text: String::new(),
            low_percent_text: String::new(),
            default_out: crate::settings::default_output_dir(),
            disks_dirty: true,
            disks_busy: false,
            disks_at: 0,
        };
        disks::set_limits(app.disk_limits);
        if let Some(e) = crate::policy::update::take_last_error() {
            app.note(e);
        }
        let fit = window::latest().and_then(|id| App::fit_query(id, 0));
        (app, fit)
    }

    fn skin(&self) -> Skin {
        Skin::new(self.kind)
    }

    fn theme(&self) -> Theme {
        self.skin().theme()
    }

    /// Reads the monitor size and window position, then sends `Msg::FitWindow`.
    fn fit_query(id: window::Id, tries: u8) -> Task<Msg> {
        window::monitor_size(id).then(move |monitor| window::position(id).map(move |pos| Msg::FitWindow(id, monitor, pos, tries)))
    }

    /// The UI scale applied to the whole window.
    fn scale_factor(&self) -> f32 {
        prefs::effective_scale(self.ui_scale_auto, self.ui_scale, self.auto_scale)
    }

    /// Converts the window size to the new scale after a scale change, as the window itself keeps its size.
    fn rescale(&mut self, old: f32) {
        let new = self.scale_factor();
        if new != old {
            self.win_w *= old / new;
            self.win_h *= old / new;
            *LAST_SIZE.lock().unwrap() = Some((self.win_w, self.win_h));
        }
    }

    /// Shrinks the window to fit a monitor of `mon` logical pixels, keeping its centre at `center`.
    fn fit_window(&mut self, id: window::Id, mon: Size, center: Option<Point>, force: bool) -> Task<Msg> {
        let scale = self.scale_factor();
        let (w_px, h_px) = prefs::fit_to_monitor(self.win_w * scale, self.win_h * scale, mon.width, mon.height);
        if !force && (w_px, h_px) == (self.win_w * scale, self.win_h * scale) {
            return Task::none();
        }
        let (w, h) = (w_px / scale, h_px / scale);
        self.win_w = w;
        self.win_h = h;
        *LAST_SIZE.lock().unwrap() = Some((w, h));
        let resize = window::resize(id, Size::new(w, h));
        match center {
            Some(c) => Task::batch([resize, window::move_to(id, Point::new(c.x - w_px / 2.0, c.y - h_px / 2.0))]),
            None => resize,
        }
    }

    fn subscription(&self) -> Subscription<Msg> {
        Subscription::batch([
            Subscription::run(engine_stream),
            if crate::perf::enabled() { Subscription::run(perf_probe_stream) } else { Subscription::none() },
            iced::time::every(Duration::from_secs(1)).map(Msg::Tick),
            if self.animations_active() && self.animating() && !self.minimized { iced::time::every(Duration::from_millis(200)).map(Msg::Anim) } else { Subscription::none() },
            // Redraws the fading outlines on the Check Frequency tab, only while one is showing.
            if self.tab == Tab::Settings && matches!(self.settings_tab, SettingsTab::Frequency) && self.frequency.fading() && !self.minimized {
                iced::time::every(Duration::from_millis(40)).map(|_| Msg::Frequency(frequency::FrequencyMsg::Fade))
            } else {
                Subscription::none()
            },
            window::resize_events().map(on_resize),
            if self.tab == Tab::Files { iced::keyboard::listen().map(files::key_msg) } else { Subscription::none() },
        ])
    }

    /// Selects a newly added site in the Settings > Livestreams dropdown once it exists.
    fn try_jump(&mut self) -> Option<Task<Msg>> {
        let name = self.pending_jump.clone()?;
        let id = self.settings.sites.iter().find(|s| s.name.eq_ignore_ascii_case(&name))?.id;
        self.pending_jump = None;
        self.settings_site = Some(SiteSel::Site(id));
        self.now = now_secs();
        Some(Task::none())
    }

    /// The length a streamer inherits from its site, if splitting is on there.
    pub(crate) fn inherited_split(&self, st: &Streamer) -> Option<u64> {
        self.settings.sites.iter().find(|s| s.id == st.site_id).and_then(Site::inherited_split_minutes)
    }

    /// Applies one edit to a streamer's draft.
    fn edit_streamer(&mut self, id: StreamerId, field: StreamerField) {
        let Some(st) = self.settings.streamers.iter().find(|s| s.id == id) else { return };
        let d = self.streamer_drafts.entry(id).or_insert_with(|| StreamerDraft::from_streamer(st));
        let digits = |v: &str| v.len() <= 6 && v.chars().all(|c| c.is_ascii_digit());
        match field {
            StreamerField::Name(v) => d.name = v,
            StreamerField::FolderLayout(v) => d.folder_layout = v,
            StreamerField::Notify(v) => d.notify = v,
            StreamerField::AutoSuffix(v) => d.auto_suffix = v,
            StreamerField::UpgradeQuality(v) => d.upgrade_quality = v,
            StreamerField::QuickCheck(v) => d.quick_check = v,
            StreamerField::Split(v) => {
                d.split = v;
                if v != Some(true) {
                    d.split_minutes.clear();
                }
            }
            StreamerField::SplitMinutes(v) if digits(&v) => {
                d.split = if v.is_empty() { None } else { Some(true) };
                d.split_minutes = v;
            }
            StreamerField::IntroEnabled(v) => d.intro_enabled = v,
            StreamerField::IntroSplit(v) => d.intro_split = v,
            StreamerField::IntroMinutes(v) if digits(&v) => {
                if !v.is_empty() {
                    d.intro_enabled = true;
                }
                d.intro_minutes = v;
            }
            StreamerField::Priority(v) => d.priority = v,
            StreamerField::PauseChecking(v) => d.pause_checking = v,
            StreamerField::RecorderArgs(v) => d.recorder_args = v,
            StreamerField::SplitMinutes(_) | StreamerField::IntroMinutes(_) => {}
            StreamerField::ScheduleEnabled(v) => d.schedule.enabled = v,
            StreamerField::ScheduleMode(v) => d.schedule.mode = v,
            StreamerField::ScheduleDay(i, v) => {
                if let Some(day) = d.schedule.days.get_mut(i) {
                    *day = v;
                }
            }
            StreamerField::OneOffStartDate(v) => d.schedule.one_off_start = Some(with_date(d.schedule.one_off_start, v)),
            StreamerField::OneOffStartTime(v) => d.schedule.one_off_start = Some(with_time(d.schedule.one_off_start, v)),
            StreamerField::OneOffEndDate(v) => d.schedule.one_off_end = Some(with_date(d.schedule.one_off_end, v)),
            StreamerField::OneOffEndTime(v) => d.schedule.one_off_end = Some(with_time(d.schedule.one_off_end, v)),
            StreamerField::RecurringStart(v) => d.schedule.start_time = Some(v),
            StreamerField::RecurringEnd(v) => d.schedule.end_time = Some(v),
        }
    }

    /// Sends a streamer's draft to the policy layer unless it is invalid.
    fn save_streamer(&self, id: StreamerId) {
        let Some(d) = self.streamer_drafts.get(&id) else { return };
        if d.invalid() {
            return;
        }
        if self.settings.streamers.iter().find(|s| s.id == id).is_some_and(|s| s.name != d.name.trim()) {
            self.client.send(PolicyCommand::SetStreamerName { id, name: d.name.clone() });
        }
        self.client.send(PolicyCommand::SetStreamerOptions { id, options: d.to_options() });
    }

    /// Closes the priority popup and saves the streamer's new check priority, leaving its other options as saved.
    fn set_streamer_priority(&mut self, id: StreamerId, priority: CheckPriority) {
        self.priority_menu = None;
        if let Some(d) = self.streamer_drafts.get_mut(&id) {
            d.priority = priority;
        }
        let Some(st) = self.settings.streamers.iter().find(|s| s.id == id) else { return };
        let options = StreamerOptions { priority, ..st.options.clone() };
        self.client.send(PolicyCommand::SetStreamerOptions { id, options });
    }

    /// The add-streamer dropdown entries: each named preset (its site once created), then custom sites.
    pub(crate) fn site_options(&self) -> Vec<SiteOption> {
        let mut out: Vec<SiteOption> = Vec::new();
        for preset in Preset::NAMED.into_iter().filter(|p| !p.is_disabled()) {
            let name = new_site(preset).name;
            let found = self.settings.sites.iter().find(|s| s.name.eq_ignore_ascii_case(&name));
            out.push(match found {
                Some(site) => SiteOption { target: SiteTarget::Site(site.id), name: site.name.clone() },
                None => SiteOption { target: SiteTarget::Template(preset), name },
            });
        }
        for site in &self.settings.sites {
            if !out.iter().any(|o| o.target == SiteTarget::Site(site.id)) {
                out.push(SiteOption { target: SiteTarget::Site(site.id), name: site.name.clone() });
            }
        }
        out
    }

    /// The dropdown entry streamers are added to: the picked one, else the first.
    pub(crate) fn add_choice(&self) -> Option<SiteOption> {
        let opts = self.site_options();
        let picked = self.add_site.and_then(|t| match t {
            SiteTarget::Site(_) => opts.iter().find(|o| o.target == t),
            SiteTarget::Template(p) => {
                let name = new_site(p).name;
                opts.iter().find(|o| o.target == t || o.name.eq_ignore_ascii_case(&name))
            }
        });
        let choice = picked.or_else(|| opts.first()).cloned();
        choice
    }

    /// True while both global disable switches are on, which turns command output parsing off at run time.
    pub(crate) fn parsing_overridden(&self) -> bool {
        let g = &self.settings.notifications;
        g.disable_notifications && g.disable_warnings
    }

    /// The Settings > Livestreams dropdown entries: each named preset (its site once created), then custom sites, then New site.
    pub(crate) fn settings_site_options(&self) -> Vec<SiteSelOption> {
        let mut out: Vec<SiteSelOption> = self
            .site_options()
            .into_iter()
            .map(|o| SiteSelOption {
                target: match o.target {
                    SiteTarget::Site(id) => SiteSel::Site(id),
                    SiteTarget::Template(p) => SiteSel::Template(p),
                },
                name: o.name,
            })
            .collect();
        out.push(SiteSelOption { target: SiteSel::New, name: "New site".to_string() });
        out
    }

    /// The dropdown entry shown in Settings > Livestreams: the picked one, else the first.
    pub(crate) fn settings_site_choice(&self, opts: &[SiteSelOption]) -> Option<SiteSelOption> {
        let picked = self.settings_site.and_then(|t| match t {
            SiteSel::Template(p) => {
                let name = new_site(p).name;
                opts.iter().find(|o| o.target == t || o.name.eq_ignore_ascii_case(&name))
            }
            _ => opts.iter().find(|o| o.target == t),
        });
        picked.or_else(|| opts.iter().find(|o| matches!(o.target, SiteSel::Site(_)))).cloned()
    }

    /// Shows a GUI-originated line in the Log tab and saves it to ui.log.txt.
    fn note(&mut self, line: String) {
        crate::uilog::append(&line);
        self.push_log(line);
    }

    fn push_log(&mut self, line: String) {
        self.log.push_front(format!("{}  {line}", crate::engine::logfile::stamp()));
        self.log_seq = self.log_seq.wrapping_add(1);
        self.log.truncate(self.log_lines as usize);
    }
}

/// Runs the executor-lag probe; only subscribed to when --perf is on.
fn perf_probe_stream() -> impl Stream<Item = Msg> {
    iced::stream::channel(1, async |_out: iced::futures::channel::mpsc::Sender<Msg>| {
        crate::perf::probe_executor().await;
    })
}

fn on_resize((_, size): (window::Id, Size)) -> Msg {
    Msg::Resized(size)
}

/// One entry of a check-priority dropdown, shown with the interval it stands for.
#[derive(Debug, Clone)]
pub(crate) struct PriorityChoice {
    pub priority: CheckPriority,
    label: String,
}

impl PartialEq for PriorityChoice {
    fn eq(&self, other: &Self) -> bool {
        self.priority == other.priority
    }
}

impl std::fmt::Display for PriorityChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

/// An interval as minutes, or as hours from 3600 seconds up, with up to two decimals.
pub(crate) fn interval_text(secs: u64) -> String {
    let (value, unit) = if secs >= 3600 { (secs as f64 / 3600.0, "hour") } else { (secs as f64 / 60.0, "minute") };
    let rounded = (value * 100.0).round() / 100.0;
    format!("{rounded} {unit}{}", if rounded == 1.0 { "" } else { "s" })
}

/// An interval in a few characters: seconds under a minute, minutes under an hour, else hours.
pub(crate) fn interval_short(secs: u64) -> String {
    let (value, unit) = match secs {
        0..=59 => return format!("{secs}s"),
        60..=3599 => (secs as f64 / 60.0, "m"),
        _ => (secs as f64 / 3600.0, "h"),
    };
    format!("{}{unit}", (value * 100.0).round() / 100.0)
}

/// The five priorities labelled with their intervals, Highest first.
pub(crate) fn priority_choices(interval_for: impl Fn(CheckPriority) -> u64) -> Vec<PriorityChoice> {
    CheckPriority::ALL.iter().map(|p| PriorityChoice { priority: *p, label: format!("{p} (every {})", interval_text(interval_for(*p))) }).collect()
}

/// The five priorities labelled with their intervals in a few characters, Highest first.
pub(crate) fn short_priority_choices(interval_for: impl Fn(CheckPriority) -> u64) -> Vec<PriorityChoice> {
    CheckPriority::ALL.iter().map(|p| PriorityChoice { priority: *p, label: format!("{p} ({})", interval_short(interval_for(*p))) }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_log_keeps_newest_lines() {
        let mut log = OutputLog::default();
        for i in 0..OUTPUT_MAX_LINES + 3 {
            log.push(&format!("line {i}"));
        }
        let lines: Vec<&str> = log.text.lines().collect();
        assert_eq!(lines.len(), OUTPUT_MAX_LINES);
        assert_eq!(lines[0], "line 3");
        assert_eq!(lines[OUTPUT_MAX_LINES - 1], format!("line {}", OUTPUT_MAX_LINES + 2));
    }

    #[test]
    fn short_intervals_use_s_m_h() {
        assert_eq!(interval_short(45), "45s");
        assert_eq!(interval_short(60), "1m");
        assert_eq!(interval_short(90), "1.5m");
        assert_eq!(interval_short(900), "15m");
        assert_eq!(interval_short(3600), "1h");
    }

    #[test]
    fn intervals_show_as_minutes_or_hours() {
        assert_eq!(interval_text(180), "3 minutes");
        assert_eq!(interval_text(60), "1 minute");
        assert_eq!(interval_text(90), "1.5 minutes");
        assert_eq!(interval_text(3600), "1 hour");
        assert_eq!(interval_text(21600), "6 hours");
        assert_eq!(interval_text(5400), "1.5 hours");
        let labels: Vec<String> = priority_choices(|p| [60, 120, 180, 300, 900][p.rank()]).iter().map(|c| c.to_string()).collect();
        assert_eq!(labels[2], "Normal (every 3 minutes)");
        assert_eq!(labels[4], "Lowest (every 15 minutes)");
    }

    #[test]
    fn streamer_priority_round_trips_through_the_draft() {
        let mut d = StreamerDraft::from_options(&StreamerOptions::default());
        assert_eq!(d.to_options().priority, CheckPriority::Normal);
        d.priority = CheckPriority::Highest;
        assert_eq!(d.to_options().priority, CheckPriority::Highest);
        assert!(!d.invalid());
    }

    #[test]
    fn site_check_every_blank_uses_defaults_and_under_five_is_invalid() {
        let mut d = SiteDraft::from_defaults("Test", Preset::Blank);
        assert_eq!(d.check_every(), Some(CheckEvery::default()));
        d.check_every[CheckPriority::High.rank()] = "4".into();
        assert!(d.check_every_invalid(CheckPriority::High) && d.check_every().is_none());
        d.check_every[CheckPriority::High.rank()] = "30".into();
        assert_eq!(d.check_every().map(|c| c.high), Some(Some(30)));
    }

    #[test]
    fn site_check_every_live_blank_is_none_and_under_five_is_invalid() {
        let mut d = SiteDraft::from_defaults("n", Preset::Blank);
        assert_eq!(d.check_every_live(), Some(None));
        d.check_every_live = "4".into();
        assert!(d.check_every_live_invalid());
        d.check_every_live = "900".into();
        assert_eq!(d.check_every_live(), Some(Some(900)));
        assert_eq!(SiteDraft::from_defaults("x", Preset::TwitterX).check_every_live, "900");
    }

    #[test]
    fn gallery_checker_needs_arguments_and_yt_dlp_keeps_its_fields_blank() {
        let mut d = SiteDraft::from_defaults("Mine", Preset::Blank);
        d.url_template = "https://x.com/{username}".into();
        assert!(!d.gallery_on() && d.to_new_site("", false).is_some());
        d.stream_checker = StreamChecker::GalleryDl;
        assert!(d.gallery_args_missing() && d.to_new_site("", false).is_none());
        d.gallery_args = " --dump-json {url} ".into();
        let site = d.to_new_site("", false).unwrap();
        assert_eq!((site.stream_checker, site.gallery_dl_args.as_str()), (StreamChecker::GalleryDl, "--dump-json {url}"));
        d.stream_checker = StreamChecker::YtDlp;
        let site = d.to_new_site("", false).unwrap();
        assert!(site.gallery_dl_args.is_empty() && site.gallery_dl_exe.is_empty());
    }

    #[test]
    fn streamer_recorder_args_round_trip_trimmed_and_default_blank() {
        let mut d = StreamerDraft::from_options(&StreamerOptions::default());
        assert!(d.recorder_args.is_empty() && d.to_options().recorder_args.is_empty());
        d.recorder_args = "  --x {url} ".into();
        assert_eq!(d.to_options().recorder_args, "--x {url}");
        let saved = StreamerOptions { recorder_args: "--y".into(), ..Default::default() };
        assert_eq!(StreamerDraft::from_options(&saved).recorder_args, "--y");
    }

    #[test]
    fn streamer_pause_checking_round_trips_and_defaults_off() {
        let mut d = StreamerDraft::from_options(&StreamerOptions::default());
        assert!(!d.pause_checking && !d.to_options().pause_checking);
        d.pause_checking = true;
        let saved = StreamerOptions { pause_checking: true, ..Default::default() };
        assert_eq!(d.to_options(), saved);
        assert!(StreamerDraft::from_options(&saved).pause_checking);
    }
}
