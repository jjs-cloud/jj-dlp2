//! The iced GUI. It only talks to the policy layer through `crate::policy`.

mod log_panel;
mod global_drafts;
use global_drafts::GeneralMsg;
mod display_prefs;
mod appearance;
mod disk_panel;
mod update_panel;
mod web_panel;
use web_panel::WebMsg;
use disk_panel::DiskMsg;
mod look;
use look::LookMsg;
mod window_fit;
use window_fit::WindowMsg;
mod site_form;
use site_form::SiteMsg;
mod streamer_form;
use streamer_form::StreamerMsg;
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
use crate::policy::{Board, NotificationPage, PolicyClient, PolicyCommand, PolicyEvent, RecordingFile, UpdateEvent, WarningChip};
use crate::sites::{new_site, preset_for_name, Preset, DEFAULT_SITE_COLOR};
use iced::futures::{SinkExt, Stream};
use iced::{window, Point, Size, Subscription, Task, Theme};
use skin::{Skin, ThemeKind};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedReceiver;

/// Quick-pick colours shown under the site colour field.
pub const SITE_SWATCHES: [&str; 10] = [
    "#9146FF", "#FF0000", "#F89C1C", "#53FC18", "#25F4EE", "#FF2BD6", "#FFD24A", "#7AA2F7", "#F38BA8", "#B8FFC8",
];

/// Draft key for the unsaved blank site; real site ids start at 1.
pub const NEW_SITE_ID: SiteId = 0;

/// How many times the monitor size is read again at startup while it is not known yet.
const FIT_MAX_TRIES: u8 = 20;
/// Latest window size, read when the app exits.
type LastSize = Arc<Mutex<Option<(f32, f32)>>>;

/// What the window is started with.
pub struct Launch {
    pub client: PolicyClient,
    pub events: UnboundedReceiver<PolicyEvent>,
    /// Whether the changelog window opens at launch.
    pub changelog_open: bool,
    /// Whether the web UI's static bundle is on disk.
    pub web_bundle_ready: fn() -> bool,
}

pub fn run(launch: Launch) -> iced::Result {
    let Launch { client, events, changelog_open, web_bundle_ready } = launch;
    let events = events::EventSource::new(events);
    let last_size = LastSize::default();
    let size = last_size.clone();
    let (win_w, win_h) = prefs::startup_window_size();
    #[cfg(target_os = "linux")]
    desktop::install();
    #[cfg(windows)]
    winicon::start();
    let (vsync, antialiasing) = (prefs::load_vsync(), prefs::load_antialiasing());
    crate::perf::note(&format!("graphics: vsync={vsync} antialiasing={antialiasing}"));
    let result = iced::application(move || App::new(client.clone(), events.clone(), size.clone(), changelog_open, web_bundle_ready), App::update, App::view)
        .title("jj-dlp")
        .subscription(App::subscription)
        .theme(App::theme)
        .scale_factor(App::scale_factor)
        .window(window_settings(win_w, win_h))
        .settings(iced::Settings { antialiasing, vsync, ..Default::default() })
        .font(iced_aw::ICED_AW_FONT_BYTES)
        .run();
    save_size_on_exit(&last_size);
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
fn save_size_on_exit(last_size: &LastSize) {
    if !prefs::load_remember_size() {
        return;
    }
    if let Some((w, h)) = *last_size.lock().unwrap() {
        prefs::save_window_size(w, h);
    }
}

/// Loads the embedded 128x128 RGBA window icon.
fn app_icon() -> Option<window::Icon> {
    window::icon::from_rgba(include_bytes!("../../../../assets/icon_128.rgba").to_vec(), 128, 128).ok()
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
    SetLogTab(LogTab),
    LogPanel(log_panel::LogMsg),
    Logs(logs::LogsMsg),
    OpenConfigDir,
    OpenRecording(RecorderId),
    OpenUrl(String),
    HoverUrl(Option<StreamerId>),
    Recheck,
    OpenSetup,
    CloseSetup,
    ClearWarnings,
    DismissWarning(StreamerId, WarningChip),
    CopyText(String),
    Web(WebMsg),
    ToggleProc(RecorderId),
    /// Opens or closes the details of a process that is not a recorder.
    ToggleTask(u64),
    /// Lists every process of the app in the Processes tab, or only the recordings.
    SetShowAllProcs(bool),
    SetWrapOutput(bool),
    CopyOutput(RecorderId),
    SetCompact(bool),
    SetSortItem(prefs::SortItem),
    ToggleSortDir,
    Updater(update_panel::UpdaterMsg),
    /// Switches a built-in Livestreams site off (true) or on (false).
    SetLiveSiteOff(crate::api::SiteKey, bool),
    /// Switches a built-in Posts site off (true) or on (false).
    SetPostsSiteOff(crate::api::SiteKey, bool),
    StartFresh,
    Disk(DiskMsg),
    Look(LookMsg),
    Window(WindowMsg),
    General(GeneralMsg),
    Site(SiteMsg),
    Streamer(StreamerMsg),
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
    /// The policy layer's events, read by the subscription.
    events: events::EventSource,
    web_bundle_ready: fn() -> bool,
    client: PolicyClient,
    settings: Settings,
    kind: ThemeKind,
    tab: Tab,
    /// Live state of streamers and sites, as the policy layer reports it.
    board: Board,
    notices: Vec<Notice>,
    /// True once the setup popup is closed; a new notice or an added streamer or account reopens it.
    setup_dismissed: bool,
    processes: BTreeMap<RecorderId, ProcessInfo>,
    recording_files: HashMap<RecorderId, RecordingFile>,
    log: VecDeque<String>,
    /// Number of lines ever pushed to `log`; gives each line a stable key in the Log tab.
    log_seq: u64,
    /// The Livestreams site settings screen.
    site_form: site_form::SiteForm,
    /// Adding streamers and their settings popups.
    streamer_form: streamer_form::StreamerForm,
    hovered_url: Option<StreamerId>,
    settings_tab: SettingsTab,
    notify_tab: NotifyTab,
    notify_site: Option<SiteId>,
    notify_post_site: Option<crate::posts::SiteId>,
    global_drafts: global_drafts::GlobalDrafts,
    log_panel: log_panel::LogPanel,
    logs: logs::LogsState,
    web_panel: web_panel::WebPanel,
    phase: f32,
    /// True while the window has no visible size, so the pulse animation is paused.
    minimized: bool,
    now: u64,
    expanded_procs: HashSet<RecorderId>,
    /// Not saved, so every launch starts with the recordings only.
    show_all_procs: bool,
    /// The other processes, while they are shown.
    tasks: Vec<TaskProcess>,
    expanded_tasks: HashSet<u64>,
    output: HashMap<RecorderId, OutputLog>,
    wrap_output: bool,
    compact: bool,
    live_first: bool,
    group_by_site: bool,
    sort_key: prefs::SortKey,
    sort_asc: bool,
    appearance: appearance::Appearance,
    display_prefs: display_prefs::DisplayPrefs,
    updates: update_panel::UpdatePanel,
    files: files::FilesState,
    posts: posts::PostsState,
    priority: priority::PriorityState,
    frequency: frequency::FrequencyState,
    disk_panel: disk_panel::DiskPanel,
    default_out: String,
}

impl App {
    /// Sends what a screen component asked for and returns its task.
    fn act(&mut self, reply: Reply) -> Task<Msg> {
        for note in reply.notes {
            self.note(note);
        }
        for command in reply.commands {
            self.client.send(command);
        }
        reply.task
    }

    fn new(client: PolicyClient, events: events::EventSource, last_size: LastSize, changelog_open: bool, web_bundle_ready: fn() -> bool) -> (App, Task<Msg>) {
        client.send(PolicyCommand::RequestSnapshot);
        let file_claims = client.file_claims();
        let (row_min, row_max) = prefs::load_row_range();
        let (win_w, win_h) = prefs::startup_window_size();
        let (ui_scale_auto, ui_scale, auto_scale) = prefs::load_ui_scale();
        let log_words = prefs::load_log_words();
        let mut app = App {
            client,
            events,
            web_bundle_ready,
            settings: crate::settings::default_settings(),
            kind: ThemeKind::from_name(&prefs::load_theme_name()),
            tab: Tab::Livestreams,
            board: Board::default(),
            notices: Vec::new(),
            setup_dismissed: false,
            processes: BTreeMap::new(),
            recording_files: HashMap::new(),
            log: VecDeque::new(),
            log_seq: 0,
            site_form: site_form::SiteForm::default(),
            streamer_form: streamer_form::StreamerForm::default(),
            hovered_url: None,
            settings_tab: SettingsTab::Sites,
            notify_tab: NotifyTab::Livestreams,
            notify_site: None,
            notify_post_site: None,
            global_drafts: global_drafts::GlobalDrafts::default(),
            log_panel: log_panel::LogPanel {
                tab: LogTab::Engine,
                filter: String::new(),
                lines: prefs::load_log_lines(),
                words: log_words.clone(),
                matcher: logcolor::Matcher::new(&log_words),
            },
            logs: logs::LogsState::new(),
            web_panel: web_panel::WebPanel {
                status: WebStatus::Off,
                ip: None,
                port: String::new(),
                user: String::new(),
                pass: String::new(),
            },
            phase: 0.0,
            minimized: false,
            now: now_secs(),
            expanded_procs: HashSet::new(),
            show_all_procs: false,
            tasks: Vec::new(),
            expanded_tasks: HashSet::new(),
            output: HashMap::new(),
            wrap_output: prefs::load_wrap_output(),
            compact: prefs::load_compact(),
            live_first: prefs::load_sort().0,
            group_by_site: prefs::load_sort().1,
            sort_key: prefs::load_sort().2,
            sort_asc: prefs::load_sort().3,
            appearance: appearance::Appearance {
                row_min,
                row_max,
                compact_col_w: prefs::load_compact_col_width(),
                full_col_w: prefs::load_full_col_width(),
                ui_scale_auto,
                ui_scale,
                ui_scale_draft: ui_scale,
                auto_scale,
                outline_streamers: prefs::load_outline_streamers(),
                outline_posts: prefs::load_outline_posts(),
                name_clip: prefs::load_name_clip(),
            },
            display_prefs: display_prefs::DisplayPrefs {
                last_size,
                remember_size: prefs::load_remember_size(),
                vsync: prefs::load_vsync(),
                antialiasing: prefs::load_antialiasing(),
                animations: prefs::load_animations(),
                win_w,
                win_h,
            },
            updates: update_panel::UpdatePanel {
                info: None,
                stage: UpdateStage::Idle,
                error: None,
                config: UpdateConfig::default(),
                changelog_open,
            },
            files: files::FilesState::new(),
            posts: posts::PostsState::new(),
            priority: priority::PriorityState::default(),
            frequency: frequency::FrequencyState::default(),
            disk_panel: disk_panel::DiskPanel {
                snapshot: disks::Snapshot::default(),
                extra_drives: prefs::load_extra_drives().into_iter().map(PathBuf::from).collect(),
                drive_order: prefs::load_drive_order().into_iter().map(PathBuf::from).collect(),
                limits: prefs::load_disk_limits(),
                low_gb_text: String::new(),
                low_percent_text: String::new(),
                dirty: true,
                busy: false,
                at: 0,
            },
            default_out: crate::settings::default_output_dir(),
        };
        app.files.claims = file_claims;
        disks::set_limits(app.disk_panel.limits);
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

    /// Reads the monitor size and window position, then sends `WindowMsg::FitWindow`.
    fn fit_query(id: window::Id, tries: u8) -> Task<Msg> {
        window::monitor_size(id).then(move |monitor| window::position(id).map(move |pos| Msg::Window(WindowMsg::FitWindow(id, monitor, pos, tries))))
    }

    /// The UI scale applied to the whole window.
    fn scale_factor(&self) -> f32 {
        prefs::effective_scale(self.appearance.ui_scale_auto, self.appearance.ui_scale, self.appearance.auto_scale)
    }

    /// Converts the window size to the new scale after a scale change, as the window itself keeps its size.
    fn rescale(&mut self, old: f32) {
        let new = self.scale_factor();
        if new != old {
            let (w, h) = (self.display_prefs.win_w * old / new, self.display_prefs.win_h * old / new);
            self.display_prefs.set_size(w, h);
        }
    }

    /// Shrinks the window to fit a monitor of `mon` logical pixels, keeping its centre at `center`.
    fn fit_window(&mut self, id: window::Id, mon: Size, center: Option<Point>, force: bool) -> Task<Msg> {
        let scale = self.scale_factor();
        let (w_px, h_px) = prefs::fit_to_monitor(self.display_prefs.win_w * scale, self.display_prefs.win_h * scale, mon.width, mon.height);
        if !force && (w_px, h_px) == (self.display_prefs.win_w * scale, self.display_prefs.win_h * scale) {
            return Task::none();
        }
        let (w, h) = (w_px / scale, h_px / scale);
        self.display_prefs.set_size(w, h);
        let resize = window::resize(id, Size::new(w, h));
        match center {
            Some(c) => Task::batch([resize, window::move_to(id, Point::new(c.x - w_px / 2.0, c.y - h_px / 2.0))]),
            None => resize,
        }
    }

    fn subscription(&self) -> Subscription<Msg> {
        Subscription::batch([
            Subscription::run_with(self.events.clone(), engine_stream),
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
        if !self.site_form.try_jump(&self.settings) {
            return None;
        }
        self.now = now_secs();
        Some(Task::none())
    }

    /// The length a streamer inherits from its site, if splitting is on there.
    pub(crate) fn inherited_split(&self, st: &Streamer) -> Option<u64> {
        self.settings.sites.iter().find(|s| s.id == st.site_id).and_then(Site::inherited_split_minutes)
    }

    /// Closes the priority popup and saves the streamer's new check priority.
    fn set_streamer_priority(&mut self, id: StreamerId, priority: CheckPriority) {
        if let Some(command) = self.streamer_form.set_priority(id, priority, &self.settings) {
            self.client.send(command);
        }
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
        let picked = self.streamer_form.add_site.and_then(|t| match t {
            SiteTarget::Site(_) => opts.iter().find(|o| o.target == t),
            SiteTarget::Template(p) => {
                let name = new_site(p).name;
                opts.iter().find(|o| o.target == t || o.name.eq_ignore_ascii_case(&name))
            }
        });
        let choice = picked.or_else(|| opts.first()).cloned();
        choice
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

    /// Shows a GUI-originated line in the Log tab and saves it to ui.log.txt.
    fn note(&mut self, line: String) {
        crate::uilog::append(&line);
        self.push_log(line);
    }

    fn push_log(&mut self, line: String) {
        self.log.push_front(format!("{}  {line}", crate::logfile::stamp()));
        self.log_seq = self.log_seq.wrapping_add(1);
        self.log.truncate(self.log_panel.lines as usize);
    }
}

/// What a screen component asks the app to do after a message.
#[must_use]
struct Reply {
    commands: Vec<PolicyCommand>,
    task: Task<Msg>,
    /// Lines for the Log tab, which only the app can write.
    notes: Vec<String>,
}

impl Reply {
    fn none() -> Self {
        Reply { commands: Vec::new(), task: Task::none(), notes: Vec::new() }
    }

    fn send(command: PolicyCommand) -> Self {
        Reply { commands: vec![command], ..Reply::none() }
    }

    fn task(task: Task<Msg>) -> Self {
        Reply { task, ..Reply::none() }
    }
}

/// Runs the executor-lag probe; only subscribed to when --perf is on.
fn perf_probe_stream() -> impl Stream<Item = Msg> {
    iced::stream::channel(1, async |_out: iced::futures::channel::mpsc::Sender<Msg>| {
        crate::perf::probe_executor().await;
    })
}

fn on_resize((_, size): (window::Id, Size)) -> Msg {
    Msg::Window(WindowMsg::Resized(size))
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
        assert!(!d.gallery_on() && d.to_site("").is_some());
        d.stream_checker = StreamChecker::GalleryDl;
        assert!(d.gallery_args_missing() && d.to_site("").is_none());
        d.gallery_args = " --dump-json {url} ".into();
        let site = d.to_site("").unwrap();
        assert_eq!((site.tools.stream_checker, site.tools.gallery_dl_args.as_str()), (StreamChecker::GalleryDl, "--dump-json {url}"));
        d.stream_checker = StreamChecker::YtDlp;
        let site = d.to_site("").unwrap();
        assert!(site.tools.gallery_dl_args.is_empty() && site.tools.gallery_dl_exe.is_empty());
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
