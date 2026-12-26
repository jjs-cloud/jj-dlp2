//! The editable copies of a Livestreams site and a streamer that the settings screens work on.

use super::*;

/// Editable copy of a site's settings, kept as strings while the user types.
#[derive(Debug, Clone, PartialEq)]
pub struct SiteDraft {
    pub name: String,
    pub exe: String,
    /// Seconds between checks for each priority, Highest to Lowest; blank uses the default.
    pub check_every: [String; 5],
    /// Seconds between checks of a live streamer; blank checks it like the others.
    pub check_every_live: String,
    pub end_after: String,
    pub warning_clear: String,
    pub restart_threshold: String,
    pub forward_output: bool,
    pub interrupt_patterns: String,
    pub error_patterns: String,
    pub warn_interrupts: bool,
    pub warn_errors: bool,
    pub file_exists_grace: String,
    pub growth_grace: String,
    pub stall_window: String,
    pub file_check_interval: String,
    pub checker: String,
    pub recorder: String,
    pub url_template: String,
    pub output: String,
    pub folder_layout: FolderLayout,
    pub log_stdout: bool,
    pub log_stderr: bool,
    pub use_theme_color: bool,
    pub color: String,
    pub notify: bool,
    pub notify_desktop: bool,
    pub notify_ntfy: bool,
    pub ntfy_topic: String,
    pub notify_cooldown: String,
    pub notify_timeout: String,
    pub notify_confirmed: bool,
    pub notify_stalled: bool,
    pub notify_restarted: bool,
    pub notify_on_launch: bool,
    pub notify_live: bool,
    pub warnings_enabled: bool,
    pub flash_stalled: bool,
    pub flash_restarts: bool,
    pub flash_interrupts: bool,
    pub flash_errors: bool,
    pub notify_interrupts: bool,
    pub notify_errors: bool,
    pub warn_stalled: bool,
    pub warn_restarts: bool,
    pub split_enabled: bool,
    pub split_minutes: String,
    pub auto_suffix: bool,
    pub upgrade_quality: bool,
    pub quick_check: bool,
    pub quick_check_secs: String,
    pub restart_stalled: bool,
    pub paused: bool,
    pub new_priority: CheckPriority,
    pub stream_checker: StreamChecker,
    pub gallery_exe: String,
    pub gallery_args: String,
    pub video_player: String,
    pub image_player: String,
}

impl SiteDraft {
    pub(super) fn from_site(s: &Site) -> Self {
        Self {
            name: s.name.clone(),
            exe: s.tools.exe_path.clone(),
            check_every: CheckPriority::ALL.map(|p| opt_text(s.tools.check_every.get(p))),
            check_every_live: opt_text(s.tools.check_every_live),
            end_after: opt_text(s.end_after_minutes),
            warning_clear: opt_text(s.warnings.warning_clear_minutes),
            restart_threshold: opt_text(s.health.restart_threshold),
            forward_output: s.forward_output,
            interrupt_patterns: s.warnings.interrupt_patterns.clone(),
            error_patterns: s.warnings.error_patterns.clone(),
            warn_interrupts: s.warnings.warn_interrupts,
            warn_errors: s.warnings.warn_errors,
            file_exists_grace: opt_text(s.health.file_exists_grace_secs),
            growth_grace: opt_text(s.health.growth_grace_secs),
            stall_window: opt_text(s.health.stall_window_secs),
            file_check_interval: opt_text(s.health.file_check_interval_secs),
            checker: s.tools.checker_args.clone(),
            recorder: s.tools.recorder_args.clone(),
            url_template: s.url_template.clone(),
            output: s.output_dir.clone(),
            folder_layout: s.folder_layout,
            log_stdout: s.log_checker_stdout,
            log_stderr: s.log_checker_stderr,
            use_theme_color: s.color.is_none(),
            color: s.color.clone().unwrap_or_else(|| DEFAULT_SITE_COLOR.to_string()),
            notify: s.alerts.notify,
            notify_desktop: s.alerts.notify_desktop,
            notify_ntfy: s.alerts.notify_ntfy,
            ntfy_topic: s.alerts.ntfy_topic.clone(),
            notify_cooldown: opt_text(s.alerts.notify_cooldown_minutes),
            notify_timeout: opt_text(s.alerts.notify_timeout_secs),
            notify_confirmed: s.alerts.notify_confirmed,
            notify_stalled: s.alerts.notify_stalled,
            notify_restarted: s.alerts.notify_restarted,
            notify_on_launch: s.alerts.notify_on_launch,
            notify_live: s.alerts.notify_live,
            warnings_enabled: s.warnings.warnings_enabled,
            flash_stalled: s.warnings.flash_stalled,
            flash_restarts: s.warnings.flash_restarts,
            flash_interrupts: s.warnings.flash_interrupts,
            flash_errors: s.warnings.flash_errors,
            notify_interrupts: s.alerts.notify_interrupts,
            notify_errors: s.alerts.notify_errors,
            warn_stalled: s.warnings.warn_stalled,
            warn_restarts: s.warnings.warn_restarts,
            split_enabled: s.split.split_enabled,
            split_minutes: opt_text(s.split.split_minutes),
            auto_suffix: s.split.auto_suffix,
            upgrade_quality: s.upgrade_quality,
            quick_check: s.quick_check,
            quick_check_secs: opt_text(s.quick_check_secs),
            restart_stalled: s.health.restart_stalled,
            paused: s.paused,
            new_priority: s.new_priority,
            stream_checker: s.tools.stream_checker,
            gallery_exe: s.gallery_dl_exe.clone(),
            gallery_args: s.gallery_dl_args.clone(),
            video_player: s.players.video_player.clone(),
            image_player: s.players.image_player.clone(),
        }
    }

    /// Draft holding the current defaults for a new site, keeping `name`.
    pub(super) fn from_defaults(name: &str, preset: Preset) -> Self {
        let n = new_site(preset);
        Self {
            name: name.to_string(),
            exe: n.exe_path,
            check_every: CheckPriority::ALL.map(|p| opt_text(n.check_every.get(p))),
            check_every_live: opt_text(n.check_every_live),
            end_after: opt_text(n.end_after_minutes),
            warning_clear: opt_text(n.warning_clear_minutes),
            restart_threshold: opt_text(n.restart_threshold),
            forward_output: n.forward_output,
            interrupt_patterns: n.interrupt_patterns,
            error_patterns: n.error_patterns,
            warn_interrupts: n.warn_interrupts,
            warn_errors: n.warn_errors,
            file_exists_grace: opt_text(n.file_exists_grace_secs),
            growth_grace: opt_text(n.growth_grace_secs),
            stall_window: opt_text(n.stall_window_secs),
            file_check_interval: opt_text(n.file_check_interval_secs),
            checker: n.checker_args,
            recorder: n.recorder_args,
            url_template: n.url_template,
            output: n.output_dir,
            folder_layout: n.folder_layout,
            log_stdout: n.log_checker_stdout,
            log_stderr: n.log_checker_stderr,
            use_theme_color: n.color.is_none(),
            color: n.color.unwrap_or_else(|| DEFAULT_SITE_COLOR.to_string()),
            notify: n.notify,
            notify_desktop: n.notify_desktop,
            notify_ntfy: n.notify_ntfy,
            ntfy_topic: n.ntfy_topic,
            notify_cooldown: opt_text(n.notify_cooldown_minutes),
            notify_timeout: opt_text(n.notify_timeout_secs),
            notify_confirmed: n.notify_confirmed,
            notify_stalled: n.notify_stalled,
            notify_restarted: n.notify_restarted,
            notify_on_launch: n.notify_on_launch,
            notify_live: n.notify_live,
            warnings_enabled: n.warnings_enabled,
            flash_stalled: n.flash_stalled,
            flash_restarts: n.flash_restarts,
            flash_interrupts: n.flash_interrupts,
            flash_errors: n.flash_errors,
            notify_interrupts: n.notify_interrupts,
            notify_errors: n.notify_errors,
            warn_stalled: n.warn_stalled,
            warn_restarts: n.warn_restarts,
            split_enabled: n.split_enabled,
            split_minutes: opt_text(n.split_minutes),
            auto_suffix: n.auto_suffix,
            upgrade_quality: n.upgrade_quality,
            quick_check: n.quick_check,
            quick_check_secs: opt_text(n.quick_check_secs),
            restart_stalled: n.restart_stalled,
            paused: n.paused,
            new_priority: n.new_priority,
            stream_checker: n.stream_checker,
            gallery_exe: n.gallery_dl_exe,
            gallery_args: n.gallery_dl_args,
            video_player: n.video_player,
            image_player: n.image_player,
        }
    }

    /// True when the theme colour is selected or the hex text parses.
    pub fn color_ok(&self) -> bool {
        self.use_theme_color || skin::parse_hex(&self.color).is_some()
    }

    /// The colour to store: `None` for the theme colour, else normalised `#RRGGBB`.
    pub fn site_color(&self) -> Option<String> {
        (!self.use_theme_color).then(|| format!("#{}", self.color.trim().trim_start_matches('#').to_uppercase()))
    }

    /// The five intervals typed in; `None` when any is unreadable or under the minimum.
    pub fn check_every(&self) -> Option<CheckEvery> {
        let mut out = CheckEvery::default();
        for p in CheckPriority::ALL {
            out.set(p, parse_opt(&self.check_every[p.rank()], MIN_LIVE_INTERVAL_SECS)?);
        }
        Some(out)
    }

    /// True while the interval typed for `p` is unreadable or under the minimum.
    pub fn check_every_invalid(&self, p: CheckPriority) -> bool {
        parse_opt::<u64>(&self.check_every[p.rank()], MIN_LIVE_INTERVAL_SECS).is_none()
    }

    /// The live interval typed in; `None` when it is unreadable or under the minimum.
    pub fn check_every_live(&self) -> Option<Option<u64>> {
        parse_opt(&self.check_every_live, MIN_LIVE_INTERVAL_SECS)
    }

    /// True while the live interval is unreadable or under the minimum.
    pub fn check_every_live_invalid(&self) -> bool {
        self.check_every_live().is_none()
    }

    pub fn end_after_minutes(&self) -> Option<Option<u64>> {
        parse_opt(&self.end_after, 1)
    }

    /// Minutes after which warnings clear themselves; 0 turns auto-clear off.
    pub fn warning_clear_minutes(&self) -> Option<Option<u64>> {
        parse_opt(&self.warning_clear, 0)
    }

    pub fn restart_threshold(&self) -> Option<Option<u32>> {
        parse_opt(&self.restart_threshold, 1)
    }

    pub fn quick_check_secs(&self) -> Option<Option<u64>> {
        parse_opt(&self.quick_check_secs, 1)
    }

    pub fn file_exists_grace_secs(&self) -> Option<Option<u64>> {
        parse_opt(&self.file_exists_grace, 1)
    }

    pub fn growth_grace_secs(&self) -> Option<Option<u64>> {
        parse_opt(&self.growth_grace, 1)
    }

    pub fn stall_window_secs(&self) -> Option<Option<u64>> {
        parse_opt(&self.stall_window, 1)
    }

    pub fn file_check_interval_secs(&self) -> Option<Option<u64>> {
        parse_opt(&self.file_check_interval, 5)
    }

    /// Minutes before the same notification can repeat; 0 turns the cooldown off.
    pub fn notify_cooldown_minutes(&self) -> Option<Option<u64>> {
        parse_opt(&self.notify_cooldown, 0)
    }

    pub fn notify_timeout_secs(&self) -> Option<Option<u64>> {
        parse_opt(&self.notify_timeout, 1)
    }

    /// Minutes per part; blank is `Some(None)`, anything but a whole number of at least 1 is `None`.
    pub fn split_minutes(&self) -> Option<Option<u64>> {
        parse_opt(&self.split_minutes, 1)
    }

    /// True while the split length is unusable: unreadable, or blank with splitting on.
    pub fn split_invalid(&self) -> bool {
        match self.split_minutes() {
            None => true,
            Some(None) => self.split_enabled,
            Some(Some(_)) => false,
        }
    }

    /// False while ntfy is on without a usable topic, own or `global`.
    pub fn ntfy_ok(&self, global: &str) -> bool {
        !self.notify_ntfy || notify::topic_ok(&self.ntfy_topic, global)
    }

    /// True while command output parsing is on (`parsing_off` overrides it) and an Interrupts toggle is on.
    pub fn interrupts_active(&self, parsing_off: bool) -> bool {
        self.forward_output && !parsing_off && (self.notify_interrupts || self.warn_interrupts)
    }

    /// True while command output parsing is on (`parsing_off` overrides it) and an Errors toggle is on.
    pub fn errors_active(&self, parsing_off: bool) -> bool {
        self.forward_output && !parsing_off && (self.notify_errors || self.warn_errors)
    }

    /// True while an active pattern field is blank.
    pub fn patterns_missing(&self, parsing_off: bool) -> bool {
        (self.interrupts_active(parsing_off) && self.interrupt_patterns.trim().is_empty())
            || (self.errors_active(parsing_off) && self.error_patterns.trim().is_empty())
    }

    /// True while gallery-dl is the stream checker.
    pub fn gallery_on(&self) -> bool {
        self.stream_checker == StreamChecker::GalleryDl
    }

    /// True while gallery-dl is the stream checker and its arguments have no `{url}`.
    pub fn gallery_args_missing(&self) -> bool {
        self.gallery_on() && !self.gallery_args.contains("{url}")
    }

    /// Takes every field shown on the Notifications tab from `d`, leaving the rest.
    pub(super) fn copy_notify_from(&mut self, d: &SiteDraft) {
        self.notify = d.notify;
        self.warnings_enabled = d.warnings_enabled;
        self.flash_stalled = d.flash_stalled;
        self.flash_restarts = d.flash_restarts;
        self.flash_interrupts = d.flash_interrupts;
        self.flash_errors = d.flash_errors;
        self.notify_desktop = d.notify_desktop;
        self.notify_ntfy = d.notify_ntfy;
        self.ntfy_topic = d.ntfy_topic.clone();
        self.notify_cooldown = d.notify_cooldown.clone();
        self.notify_timeout = d.notify_timeout.clone();
        self.notify_confirmed = d.notify_confirmed;
        self.notify_on_launch = d.notify_on_launch;
        self.notify_live = d.notify_live;
        self.notify_stalled = d.notify_stalled;
        self.notify_restarted = d.notify_restarted;
        self.notify_interrupts = d.notify_interrupts;
        self.notify_errors = d.notify_errors;
        self.warn_stalled = d.warn_stalled;
        self.warn_restarts = d.warn_restarts;
        self.warn_interrupts = d.warn_interrupts;
        self.warn_errors = d.warn_errors;
        self.warning_clear = d.warning_clear.clone();
        self.restart_threshold = d.restart_threshold.clone();
        self.file_exists_grace = d.file_exists_grace.clone();
        self.growth_grace = d.growth_grace.clone();
        self.stall_window = d.stall_window.clone();
        self.file_check_interval = d.file_check_interval.clone();
        self.forward_output = d.forward_output;
        self.interrupt_patterns = d.interrupt_patterns.clone();
        self.error_patterns = d.error_patterns.clone();
    }

    /// The channels the draft has switched on, used by the test button.
    pub fn test_targets(&self, global: &str) -> Targets {
        Targets {
            desktop_timeout_secs: self
                .notify_desktop
                .then(|| self.notify_timeout_secs().flatten().unwrap_or(DEFAULT_NOTIFY_TIMEOUT_SECS)),
            ntfy_topic: if self.notify_ntfy { notify::effective_topic(&self.ntfy_topic, global) } else { None },
        }
    }

    /// The site this draft describes, or `None` while the name or URL template is blank or a field is invalid.
    pub fn to_new_site(&self, global_topic: &str, parsing_off: bool) -> Option<NewSite> {
        if self.name.trim().is_empty()
            || self.url_template.trim().is_empty()
            || !self.color_ok()
            || !self.ntfy_ok(global_topic)
            || self.split_invalid()
            || self.patterns_missing(parsing_off)
            || self.gallery_args_missing()
        {
            return None;
        }
        Some(NewSite {
            name: self.name.trim().to_string(),
            exe_path: self.exe.trim().to_string(),
            check_every: self.check_every()?,
            check_every_live: self.check_every_live()?,
            checker_args: self.checker.trim().to_string(),
            recorder_args: self.recorder.trim().to_string(),
            url_template: self.url_template.trim().to_string(),
            new_priority: self.new_priority,
            output_dir: self.output.trim().to_string(),
            folder_layout: self.folder_layout,
            log_checker_stdout: self.log_stdout,
            log_checker_stderr: self.log_stderr,
            end_after_minutes: self.end_after_minutes()?,
            file_exists_grace_secs: self.file_exists_grace_secs()?,
            growth_grace_secs: self.growth_grace_secs()?,
            stall_window_secs: self.stall_window_secs()?,
            file_check_interval_secs: self.file_check_interval_secs()?,
            warning_clear_minutes: self.warning_clear_minutes()?,
            restart_threshold: self.restart_threshold()?,
            forward_output: self.forward_output,
            interrupt_patterns: self.interrupt_patterns.trim().to_string(),
            error_patterns: self.error_patterns.trim().to_string(),
            warn_interrupts: self.warn_interrupts,
            warn_errors: self.warn_errors,
            color: self.site_color(),
            notify: self.notify,
            notify_desktop: self.notify_desktop,
            notify_ntfy: self.notify_ntfy,
            ntfy_topic: self.ntfy_topic.trim().to_string(),
            notify_cooldown_minutes: self.notify_cooldown_minutes()?,
            notify_timeout_secs: self.notify_timeout_secs()?,
            notify_confirmed: self.notify_confirmed,
            notify_stalled: self.notify_stalled,
            notify_restarted: self.notify_restarted,
            notify_on_launch: self.notify_on_launch,
            notify_live: self.notify_live,
            warnings_enabled: self.warnings_enabled,
            flash_stalled: self.flash_stalled,
            flash_restarts: self.flash_restarts,
            flash_interrupts: self.flash_interrupts,
            flash_errors: self.flash_errors,
            notify_interrupts: self.notify_interrupts,
            notify_errors: self.notify_errors,
            warn_stalled: self.warn_stalled,
            warn_restarts: self.warn_restarts,
            split_enabled: self.split_enabled,
            split_minutes: self.split_minutes()?,
            auto_suffix: self.auto_suffix,
            upgrade_quality: self.upgrade_quality,
            quick_check: self.quick_check,
            quick_check_secs: self.quick_check_secs()?,
            restart_stalled: self.restart_stalled,
            paused: self.paused,
            stream_checker: self.stream_checker,
            gallery_dl_exe: if self.gallery_on() { self.gallery_exe.trim().to_string() } else { String::new() },
            gallery_dl_args: if self.gallery_on() { self.gallery_args.trim().to_string() } else { String::new() },
            video_player: self.video_player.trim().to_string(),
            image_player: self.image_player.trim().to_string(),
        })
    }
}

/// Label of a video player box in the Livestreams and Posts site settings.
pub(super) const VIDEO_PLAYER_LABEL: &str = "Video player (example: C:\\Program Files\\mpv\\mpv.exe --screen=1 {file})";

/// Label of an image player box in the Livestreams and Posts site settings.
pub(super) const IMAGE_PLAYER_LABEL: &str = "Image viewer (example: C:\\Program Files\\IrfanView\\i_view64.exe {file})";

/// Note under a video player box.
pub(super) const VIDEO_PLAYER_NOTE: &str =
    "Allows you to specify the filepath and arguments of your video player. Example: C:\\Program Files\\mpv\\mpv.exe --screen=1 {file}";

/// Note under an image viewer box.
pub(super) const IMAGE_PLAYER_NOTE: &str =
    "Allows you to specify the filepath and arguments of your image viewer. Example: C:\\Program Files\\IrfanView\\i_view64.exe {file}";

/// Hint of a player box: the global command, else the system default.
pub(super) fn player_hint(global: &str) -> String {
    let global = global.trim();
    if global.is_empty() { "System Default Player".to_string() } else { global.to_string() }
}

/// A number's text, or blank for `None`.
pub(super) fn opt_text<T: ToString>(v: Option<T>) -> String {
    v.map(|x| x.to_string()).unwrap_or_default()
}

/// Parses an optional whole number: blank is `Some(None)`, invalid or below `min` is `None`.
pub(super) fn parse_opt<T: std::str::FromStr + PartialOrd>(text: &str, min: T) -> Option<Option<T>> {
    let t = text.trim();
    if t.is_empty() {
        return Some(None);
    }
    t.parse().ok().filter(|v| *v >= min).map(Some)
}

#[derive(Debug, Clone)]
pub enum DraftField {
    NotifyLive(bool),
    WarningsEnabled(bool),
    FlashStalled(bool),
    FlashRestarts(bool),
    FlashInterrupts(bool),
    FlashErrors(bool),
    Name(String),
    Exe(String),
    CheckEvery(CheckPriority, String),
    NewPriority(CheckPriority),
    CheckEveryLive(String),
    EndAfter(String),
    WarningClear(String),
    RestartThreshold(String),
    ForwardOutput(bool),
    InterruptPatterns(String),
    ErrorPatterns(String),
    WarnInterrupts(bool),
    WarnErrors(bool),
    FileExistsGrace(String),
    GrowthGrace(String),
    StallWindow(String),
    FileCheckInterval(String),
    Checker(String),
    Recorder(String),
    StreamChecker(StreamChecker),
    GalleryExe(String),
    GalleryArgs(String),
    VideoPlayer(String),
    ImagePlayer(String),
    UrlTemplate(String),
    Output(String),
    Paused(bool),
    FolderLayout(FolderLayout),
    Color(String),
    UseThemeColor(bool),
    PickColor(String),
    Notify(bool),
    NotifyDesktop(bool),
    NotifyNtfy(bool),
    NtfyTopic(String),
    NotifyCooldown(String),
    NotifyTimeout(String),
    NotifyConfirmed(bool),
    NotifyStalled(bool),
    NotifyRestarted(bool),
    NotifyOnLaunch(bool),
    NotifyInterrupts(bool),
    NotifyErrors(bool),
    WarnStalled(bool),
    WarnRestarts(bool),
    SplitEnabled(bool),
    SplitMinutes(String),
    AutoSuffix(bool),
    UpgradeQuality(bool),
    RestartStalled(bool),
    QuickCheck(bool),
    QuickCheckSecs(String),
}

/// A single field edited in a streamer's settings panel.
#[derive(Debug, Clone)]
pub enum StreamerField {
    Name(String),
    FolderLayout(Option<FolderLayout>),
    Notify(Option<bool>),
    AutoSuffix(Option<bool>),
    UpgradeQuality(Option<bool>),
    QuickCheck(Option<bool>),
    Priority(CheckPriority),
    PauseChecking(bool),
    RecorderArgs(String),
    Split(Option<bool>),
    SplitMinutes(String),
    IntroEnabled(bool),
    IntroSplit(bool),
    IntroMinutes(String),
    ScheduleEnabled(bool),
    ScheduleMode(ScheduleMode),
    ScheduleDay(usize, bool),
    OneOffStartDate(NaiveDate),
    OneOffStartTime(NaiveTime),
    OneOffEndDate(NaiveDate),
    OneOffEndTime(NaiveTime),
    RecurringStart(NaiveTime),
    RecurringEnd(NaiveTime),
}

/// A date picker in a streamer's schedule that can be open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerTarget {
    OneOffStartDate,
    OneOffEndDate,
}

/// Why an enabled schedule cannot be saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScheduleIssue {
    Incomplete,
    EndNotAfterStart,
    NoDays,
    SameTime,
}

impl ScheduleIssue {
    pub fn text(self) -> &'static str {
        match self {
            ScheduleIssue::Incomplete => "Pick a start and an end",
            ScheduleIssue::EndNotAfterStart => "End must be after start",
            ScheduleIssue::NoDays => "Select at least one day",
            ScheduleIssue::SameTime => "Start and end must differ",
        }
    }
}

/// Unsaved edits to one streamer's options.
#[derive(Debug, Clone, PartialEq)]
pub struct StreamerDraft {
    pub name: String,
    pub log_stdout: bool,
    pub log_stderr: bool,
    pub folder_layout: Option<FolderLayout>,
    pub notify: Option<bool>,
    pub auto_suffix: Option<bool>,
    pub upgrade_quality: Option<bool>,
    pub quick_check: Option<bool>,
    pub priority: CheckPriority,
    pub pause_checking: bool,
    pub recorder_args: String,
    pub split: Option<bool>,
    pub split_minutes: String,
    pub intro_enabled: bool,
    pub intro_split: bool,
    pub intro_minutes: String,
    pub schedule: Schedule,
}

/// `current` with its date replaced, keeping its time of day (midnight when unset).
pub(super) fn with_date(current: Option<NaiveDateTime>, date: NaiveDate) -> NaiveDateTime {
    date.and_time(current.map_or(NaiveTime::MIN, |c| c.time()))
}

/// `current` with its time of day replaced, keeping its date (today when unset).
pub(super) fn with_time(current: Option<NaiveDateTime>, time: NaiveTime) -> NaiveDateTime {
    current.map_or_else(|| Local::now().date_naive(), |c| c.date()).and_time(time)
}

impl StreamerDraft {
    /// A draft of a streamer's saved name and options.
    pub fn from_streamer(st: &Streamer) -> Self {
        Self { name: st.name.clone(), ..Self::from_options(&st.options) }
    }

    pub fn from_options(o: &StreamerOptions) -> Self {
        Self {
            name: String::new(),
            log_stdout: o.log_stdout,
            log_stderr: o.log_stderr,
            folder_layout: o.folder_layout,
            notify: o.notify,
            auto_suffix: o.auto_suffix,
            upgrade_quality: o.upgrade_quality,
            quick_check: o.quick_check,
            priority: o.priority,
            pause_checking: o.pause_checking,
            recorder_args: o.recorder_args.clone(),
            split: o.split,
            split_minutes: opt_text(o.split_minutes),
            intro_enabled: o.intro_delay_enabled,
            intro_split: o.intro_delay_split == Some(true),
            intro_minutes: if o.intro_delay_minutes == 0 { String::new() } else { o.intro_delay_minutes.to_string() },
            schedule: o.schedule.clone(),
        }
    }

    pub fn to_options(&self) -> StreamerOptions {
        StreamerOptions {
            log_stdout: self.log_stdout,
            log_stderr: self.log_stderr,
            folder_layout: self.folder_layout,
            notify: self.notify,
            auto_suffix: self.auto_suffix,
            upgrade_quality: self.upgrade_quality,
            quick_check: self.quick_check,
            priority: self.priority,
            pause_checking: self.pause_checking,
            recorder_args: self.recorder_args.trim().to_string(),
            split: self.split,
            split_minutes: self.split_minutes.trim().parse().ok().filter(|m| *m > 0),
            intro_delay_enabled: self.intro_enabled,
            intro_delay_minutes: self.intro_minutes.trim().parse().unwrap_or(0),
            intro_delay_split: self.intro_split.then_some(true),
            schedule: self.schedule.clone(),
            always_record: false,
        }
    }

    /// The first problem that stops an enabled schedule from being saved.
    pub fn schedule_issue(&self) -> Option<ScheduleIssue> {
        let s = &self.schedule;
        if !s.enabled {
            return None;
        }
        match s.mode {
            ScheduleMode::OneOff => match (s.one_off_start, s.one_off_end) {
                (Some(a), Some(b)) => (b <= a).then_some(ScheduleIssue::EndNotAfterStart),
                _ => Some(ScheduleIssue::Incomplete),
            },
            ScheduleMode::Recurring => {
                if !s.days.contains(&true) {
                    return Some(ScheduleIssue::NoDays);
                }
                match (s.start_time, s.end_time) {
                    (Some(a), Some(b)) => (a == b).then_some(ScheduleIssue::SameTime),
                    _ => Some(ScheduleIssue::Incomplete),
                }
            }
        }
    }

    /// True while the intro delay is on without a length of at least 1 minute.
    pub fn intro_invalid(&self) -> bool {
        self.intro_enabled && !matches!(parse_opt::<u64>(&self.intro_minutes, 1), Some(Some(_)))
    }

    /// True while the split length is unusable: unreadable, or blank with splitting on.
    pub fn split_invalid(&self) -> bool {
        match parse_opt::<u64>(&self.split_minutes, 1) {
            None => true,
            Some(None) => self.split == Some(true),
            Some(Some(_)) => false,
        }
    }

    pub fn invalid(&self) -> bool {
        self.intro_invalid() || self.split_invalid() || self.schedule_issue().is_some()
    }

    /// True when saving would change `saved`; always-record is owned by the Priority tab and ignored.
    pub fn differs_from(&self, saved: &Streamer) -> bool {
        let options = StreamerOptions { always_record: saved.options.always_record, ..self.to_options() };
        options != saved.options || self.name.trim() != saved.name
    }
}
