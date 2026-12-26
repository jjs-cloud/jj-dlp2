//! Engine API: commands in, events out.

use chrono::{NaiveDateTime, NaiveTime};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc::UnboundedSender;

pub type SiteId = u64;
pub type StreamerId = u64;
pub type RecorderId = u64;

/// Identifies a built-in site; a site stores its slug so resets can target it even after a rename.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SiteKey {
    Twitch,
    Tiktok,
    Chaturbate,
    Kick,
    Youtube,
    YoutubeShorts,
    YoutubeVideos,
    TwitchVods,
    TwitterX,
    Instagram,
    Snapchat,
}

impl SiteKey {
    const ALL: [SiteKey; 11] = [
        SiteKey::Twitch,
        SiteKey::Tiktok,
        SiteKey::Chaturbate,
        SiteKey::Kick,
        SiteKey::Youtube,
        SiteKey::YoutubeShorts,
        SiteKey::YoutubeVideos,
        SiteKey::TwitchVods,
        SiteKey::TwitterX,
        SiteKey::Instagram,
        SiteKey::Snapchat,
    ];

    /// The built-in Livestreams sites.
    pub const LIVE: [SiteKey; 6] = [SiteKey::Twitch, SiteKey::Tiktok, SiteKey::Chaturbate, SiteKey::Kick, SiteKey::Youtube, SiteKey::TwitterX];

    /// The built-in Posts sites.
    pub const POSTS: [SiteKey; 7] = [
        SiteKey::Tiktok,
        SiteKey::YoutubeShorts,
        SiteKey::YoutubeVideos,
        SiteKey::TwitchVods,
        SiteKey::TwitterX,
        SiteKey::Instagram,
        SiteKey::Snapchat,
    ];

    /// The stored form of the key.
    pub const fn slug(self) -> &'static str {
        match self {
            SiteKey::Twitch => "twitch",
            SiteKey::Tiktok => "tiktok",
            SiteKey::Chaturbate => "chaturbate",
            SiteKey::Kick => "kick",
            SiteKey::Youtube => "youtube",
            SiteKey::YoutubeShorts => "youtube_shorts",
            SiteKey::YoutubeVideos => "youtube_videos",
            SiteKey::TwitchVods => "twitch_vods",
            SiteKey::TwitterX => "twitter_x",
            SiteKey::Instagram => "instagram",
            SiteKey::Snapchat => "snapchat",
        }
    }

    /// The key stored as `slug`, if it is a known one.
    pub fn from_slug(slug: &str) -> Option<SiteKey> {
        SiteKey::ALL.into_iter().find(|k| k.slug() == slug)
    }
}

/// How a site's checker output is parsed, chosen from its checker arguments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckOutput {
    /// One JSON object per stdout line (`--dump-json`).
    Json,
    /// Pipe-separated stdout lines (`--simulate --print ...`).
    Simulate,
}

impl CheckOutput {
    /// Detects the format from the arguments; `--dump-json` wins, and `None` means neither flag is present.
    pub fn detect(args: &str) -> Option<Self> {
        let has = |flags: [&str; 2]| args.split_whitespace().any(|t| flags.contains(&t));
        if has(["--dump-json", "-j"]) {
            Some(Self::Json)
        } else if has(["--simulate", "-s"]) {
            Some(Self::Simulate)
        } else {
            None
        }
    }
}

/// Checker arguments used when a site's own are blank.
pub const DEFAULT_CHECKER_ARGS: &str = "--verbose --print-traffic --dump-json {urls}";
/// Recorder arguments used when a site's own are blank.
pub const DEFAULT_RECORDER_ARGS: &str = r#"--fixup never --no-part --output "%(title)s.%(ext)s" {url}"#;
/// yt-dlp path used when a site's own is blank: the bundled binary on Windows/Linux, else PATH.
pub const DEFAULT_EXE: &str = if cfg!(windows) {
    r"bin\yt-dlp\windows\yt-dlp.exe"
} else if cfg!(target_os = "linux") {
    "bin/yt-dlp/linux/yt-dlp_linux"
} else {
    "yt-dlp"
};
/// gallery-dl path used when a site's own is blank: the bundled binary on Windows/Linux, else PATH.
pub const DEFAULT_GALLERY_DL_EXE: &str = if cfg!(windows) {
    r"bin\gallery-dl\windows\gallery-dl.exe"
} else if cfg!(target_os = "linux") {
    "bin/gallery-dl/linux/gallery-dl.bin"
} else {
    "gallery-dl"
};
/// Default seconds between live checks, Highest to Lowest.
pub const LIVE_INTERVAL_DEFAULTS: [u64; 5] = [60, 120, 180, 300, 900];
/// Shortest live check interval a person can set.
pub const MIN_LIVE_INTERVAL_SECS: u64 = 5;
pub const DEFAULT_END_AFTER_MINUTES: u64 = 30;
pub const DEFAULT_FILE_EXISTS_GRACE_SECS: u64 = 60;
pub const DEFAULT_GROWTH_GRACE_SECS: u64 = 60;
pub const DEFAULT_STALL_WINDOW_SECS: u64 = 120;
pub const DEFAULT_FILE_CHECK_INTERVAL_SECS: u64 = 5;
pub const DEFAULT_WARNING_CLEAR_MINUTES: u64 = 1440;
pub const DEFAULT_RESTART_THRESHOLD: u32 = 1;
pub const DEFAULT_QUICK_CHECK_SECS: u64 = 45;
pub const DEFAULT_NOTIFY_COOLDOWN_MINUTES: u64 = 30;
pub const DEFAULT_NOTIFY_TIMEOUT_SECS: u64 = 15;

/// Subfolders recordings are placed in below the output folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum FolderLayout {
    Flat,
    #[default]
    Streamer,
    Site,
    StreamerSite,
    SiteStreamer,
}

impl FolderLayout {
    pub const ALL: [FolderLayout; 5] = [
        FolderLayout::Flat,
        FolderLayout::Streamer,
        FolderLayout::Site,
        FolderLayout::StreamerSite,
        FolderLayout::SiteStreamer,
    ];
}

impl std::fmt::Display for FolderLayout {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let sep = std::path::MAIN_SEPARATOR;
        match self {
            FolderLayout::Flat => write!(f, "No subfolder"),
            FolderLayout::Streamer => write!(f, "streamer{sep}"),
            FolderLayout::Site => write!(f, "site{sep}"),
            FolderLayout::StreamerSite => write!(f, "streamer{sep}site{sep}"),
            FolderLayout::SiteStreamer => write!(f, "site{sep}streamer{sep}"),
        }
    }
}

/// How often a streamer or account is checked; each level has its own interval on its site.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum CheckPriority {
    Highest,
    High,
    #[default]
    Normal,
    Low,
    Lowest,
}

impl CheckPriority {
    pub const ALL: [CheckPriority; 5] = [CheckPriority::Highest, CheckPriority::High, CheckPriority::Normal, CheckPriority::Low, CheckPriority::Lowest];

    /// Position from Highest (0) to Lowest (4).
    pub fn rank(self) -> usize {
        Self::ALL.iter().position(|p| *p == self).unwrap_or(2)
    }

    /// The next level up, or itself at Highest.
    pub fn raised(self) -> CheckPriority {
        Self::ALL[self.rank().saturating_sub(1)]
    }
}

impl std::fmt::Display for CheckPriority {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            CheckPriority::Highest => "Highest",
            CheckPriority::High => "High",
            CheckPriority::Normal => "Normal",
            CheckPriority::Low => "Low",
            CheckPriority::Lowest => "Lowest",
        })
    }
}

/// The level of a priority check group: a priority, or the live lane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GroupLevel {
    Priority(CheckPriority),
    Live,
}

/// A priority check group: one site's streamers or accounts at the same priority level, or its live lane.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CheckGroup {
    site: String,
    level: GroupLevel,
    account: Option<String>,
}

impl CheckGroup {
    /// The group of a livestream site's streamers at `priority`.
    pub fn priority(site: &str, priority: CheckPriority) -> Self {
        Self { site: site.to_string(), level: GroupLevel::Priority(priority), account: None }
    }

    /// The live lane of a livestream site.
    pub fn live(site: &str) -> Self {
        Self { site: site.to_string(), level: GroupLevel::Live, account: None }
    }

    /// The group of one Posts account at `priority`.
    pub fn account(site: &str, priority: CheckPriority, account: &str) -> Self {
        Self { site: format!("{site} posts"), level: GroupLevel::Priority(priority), account: Some(account.to_string()) }
    }
}

impl std::fmt::Display for CheckGroup {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.level {
            GroupLevel::Priority(p) => write!(f, "{} \u{2013} {p}", self.site)?,
            GroupLevel::Live => write!(f, "{} \u{2013} Live", self.site)?,
        }
        match &self.account {
            Some(a) => write!(f, " ({a})"),
            None => Ok(()),
        }
    }
}

/// A priority check group that is waiting for its website's turn, and the group that has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupWait {
    pub site_id: SiteId,
    pub priority: CheckPriority,
    pub holder: String,
}

/// Seconds between checks for each priority; `None` uses that level's default.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CheckEvery {
    pub highest: Option<u64>,
    pub high: Option<u64>,
    pub normal: Option<u64>,
    pub low: Option<u64>,
    pub lowest: Option<u64>,
}

impl CheckEvery {
    /// The value set for `p`, if any.
    pub fn get(&self, p: CheckPriority) -> Option<u64> {
        match p {
            CheckPriority::Highest => self.highest,
            CheckPriority::High => self.high,
            CheckPriority::Normal => self.normal,
            CheckPriority::Low => self.low,
            CheckPriority::Lowest => self.lowest,
        }
    }

    /// Sets the value for `p`.
    pub fn set(&mut self, p: CheckPriority, v: Option<u64>) {
        match p {
            CheckPriority::Highest => self.highest = v,
            CheckPriority::High => self.high = v,
            CheckPriority::Normal => self.normal = v,
            CheckPriority::Low => self.low = v,
            CheckPriority::Lowest => self.lowest = v,
        }
    }

    /// The value for `p`, or its entry in `defaults` when blank.
    pub fn secs(&self, p: CheckPriority, defaults: &[u64; 5]) -> u64 {
        self.get(p).unwrap_or(defaults[p.rank()])
    }
}

/// What finds a streamer's live broadcast: yt-dlp checks the streamer's URL, gallery-dl lists the profile's newest posts for broadcast links.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum StreamChecker {
    #[default]
    YtDlp,
    GalleryDl,
}

impl StreamChecker {
    pub const ALL: [StreamChecker; 2] = [StreamChecker::YtDlp, StreamChecker::GalleryDl];
}

impl std::fmt::Display for StreamChecker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StreamChecker::YtDlp => write!(f, "yt-dlp"),
            StreamChecker::GalleryDl => write!(f, "gallery-dl"),
        }
    }
}

/// The programs a site opens its files with. Empty means the global player.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SitePlayers {
    /// Command that plays this site's videos; blank uses the global video player.
    #[serde(default)]
    pub video_player: String,
    /// Command that opens this site's images; blank uses the global image player.
    #[serde(default)]
    pub image_player: String,
}

/// When and how a site sends notifications.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SiteAlerts {
    /// Master switch for notifications about this site's streamers.
    pub notify: bool,
    /// Show a native desktop notification.
    pub notify_desktop: bool,
    /// Send an ntfy notification to `ntfy_topic`.
    pub notify_ntfy: bool,
    /// Topic name used for ntfy notifications.
    pub ntfy_topic: String,
    /// Minutes before the same notification kind can be sent again for a streamer; blank uses the default.
    pub notify_cooldown_minutes: Option<u64>,
    /// Seconds a desktop notification stays up; blank uses the default.
    pub notify_timeout_secs: Option<u64>,
    /// Hold the live notification until the recording file is confirmed growing.
    pub notify_confirmed: bool,
    /// Notify when a recording is flagged as stalled.
    pub notify_stalled: bool,
    /// Notify when a recording is flagged as restarted.
    pub notify_restarted: bool,
    /// Also notify when a streamer is already live at their first check after launch.
    pub notify_on_launch: bool,
    /// Notify when a streamer goes live.
    #[serde(default = "default_true")]
    pub notify_live: bool,
    /// Notify when recorder output matches an interrupt pattern.
    #[serde(default)]
    pub notify_interrupts: bool,
    /// Notify when recorder output matches an error pattern.
    #[serde(default)]
    pub notify_errors: bool,
}

/// What a site warns about, and which warnings flash.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SiteWarnings {
    /// Minutes after a warning's latest trigger at which it clears itself; 0 keeps warnings until cleared by hand.
    pub warning_clear_minutes: Option<u64>,
    /// `|`-separated phrases that mark an ad interruption in recorder output; blank turns the INTERRUPT chip off.
    pub interrupt_patterns: String,
    /// `|`-separated phrases that mark an ffmpeg error in recorder output; blank turns the ERROR chip off.
    pub error_patterns: String,
    /// Count and flag interrupt matches; off ignores the interrupt patterns.
    pub warn_interrupts: bool,
    /// Count and flag error matches; off ignores the error patterns.
    pub warn_errors: bool,
    /// Master switch for showing this site's warning chips.
    #[serde(default = "default_true")]
    pub warnings_enabled: bool,
    /// Tint the Livestreams tab and the streamer's row while the STALLED chip shows.
    #[serde(default = "default_true")]
    pub flash_stalled: bool,
    /// Tint the Livestreams tab and the streamer's row while the RESTARTED chip shows.
    #[serde(default = "default_true")]
    pub flash_restarts: bool,
    /// Tint the Livestreams tab and the streamer's row while the INTERRUPT chip shows.
    #[serde(default = "default_true")]
    pub flash_interrupts: bool,
    /// Tint the Livestreams tab and the streamer's row while the ERROR chip shows.
    #[serde(default = "default_true")]
    pub flash_errors: bool,
    /// Show the STALLED chip for this site's recordings.
    #[serde(default)]
    pub warn_stalled: bool,
    /// Show the RESTARTED chip for this site's streamers.
    #[serde(default)]
    pub warn_restarts: bool,
}

/// When a recording counts as stalled, and what restarting it takes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SiteHealth {
    /// Seconds after the recording file's path is verified before the file must exist.
    pub file_exists_grace_secs: Option<u64>,
    /// Seconds after the path is verified before file growth is checked.
    pub growth_grace_secs: Option<u64>,
    /// Seconds without file growth after which a recording counts as stalled.
    pub stall_window_secs: Option<u64>,
    /// Seconds between checks of the recording file.
    pub file_check_interval_secs: Option<u64>,
    /// Restarts needed before the RESTARTED chip shows.
    pub restart_threshold: Option<u32>,
    /// Stop and restart a recording that has stalled.
    #[serde(default = "default_true")]
    pub restart_stalled: bool,
}

/// How a site splits recordings into parts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SiteSplit {
    /// Split each recording into parts of `split_minutes`.
    pub split_enabled: bool,
    /// Minutes per part while splitting is on; blank until set.
    pub split_minutes: Option<u64>,
    /// Name a recording that restarts mid-stream `_partN` and rename the earlier file to match.
    pub auto_suffix: bool,
}

/// How a site is checked and recorded.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SiteTools {
    /// Blank uses `DEFAULT_EXE`.
    pub exe_path: String,
    /// Seconds between checks for each priority; blank uses the defaults.
    #[serde(default)]
    pub check_every: CheckEvery,
    /// Seconds between checks of a streamer that is live; blank checks live streamers like all others.
    #[serde(default)]
    pub check_every_live: Option<u64>,
    /// Blank uses `DEFAULT_CHECKER_ARGS`.
    pub checker_args: String,
    /// Blank uses `DEFAULT_RECORDER_ARGS`.
    pub recorder_args: String,
    /// What finds live broadcasts: yt-dlp alone, or gallery-dl listing the profile's posts first.
    #[serde(default)]
    pub stream_checker: StreamChecker,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Site {
    pub id: SiteId,
    pub name: String,
    /// Slug of the built-in site this is (see `SiteKey`); empty for custom sites.
    #[serde(default)]
    pub site_key: String,
    /// Stored as keys of the site itself, not as a nested object.
    #[serde(flatten)]
    pub tools: SiteTools,
    /// Stream URL pattern; `{username}` is replaced with the name typed when adding a streamer.
    pub url_template: String,
    /// The check priority a streamer added to this site starts with.
    #[serde(default)]
    pub new_priority: CheckPriority,
    /// Empty means use the global output directory.
    pub output_dir: String,
    /// Subfolders recordings are placed in below the output folder.
    pub folder_layout: FolderLayout,
    /// Write the checker's stdout to this site's checker log file.
    pub log_checker_stdout: bool,
    /// Write the checker's stderr to this site's checker log file.
    pub log_checker_stderr: bool,
    /// Minutes without a live sighting after which a stream counts as ended.
    pub end_after_minutes: Option<u64>,
    /// Stored as keys of the site itself, not as a nested object.
    #[serde(flatten)]
    pub health: SiteHealth,
    /// Stored as keys of the site itself, not as a nested object.
    #[serde(flatten)]
    pub warnings: SiteWarnings,
    /// Forward recorder output to the policy layer; off saves the resources that forwarding uses.
    pub forward_output: bool,
    /// Site colour as `#RRGGBB`; `None` uses the theme's secondary accent.
    pub color: Option<String>,
    /// Stored as keys of the site itself, not as a nested object.
    #[serde(flatten)]
    pub alerts: SiteAlerts,
    /// Stored as keys of the site itself, not as a nested object.
    #[serde(flatten)]
    pub split: SiteSplit,
    /// Skip checks for this site's streamers; recordings already running continue.
    pub paused: bool,
    /// Restart a recording once per live span when the stream offers a higher quality than is being recorded.
    #[serde(default)]
    pub upgrade_quality: bool,
    /// Re-check a streamer alone shortly after its recording ends, to catch a quick restart.
    #[serde(default)]
    pub quick_check: bool,
    /// Seconds to wait after a recording ends before the quick check; blank uses the default.
    #[serde(default)]
    pub quick_check_secs: Option<u64>,
    /// Blank uses `DEFAULT_GALLERY_DL_EXE`; only used with the gallery-dl stream checker.
    #[serde(default)]
    pub gallery_dl_exe: String,
    /// gallery-dl listing arguments (`{url}` = the profile's posts URL); no fallback, required with the gallery-dl stream checker.
    #[serde(default)]
    pub gallery_dl_args: String,
    /// Stored as keys of the site itself, not as a nested object.
    #[serde(flatten)]
    pub players: SitePlayers,
}

/// The commands that open videos and images; blank means the system default program.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Players {
    pub video: String,
    pub image: String,
}

/// Serde default for fields that are on unless a saved file says otherwise.
fn default_true() -> bool {
    true
}

/// `text` trimmed, or `fallback` when it is blank.
fn or_default<'a>(text: &'a str, fallback: &'a str) -> &'a str {
    let t = text.trim();
    if t.is_empty() { fallback } else { t }
}

impl Site {
    /// The built-in site this is, if any.
    pub fn key(&self) -> Option<SiteKey> {
        SiteKey::from_slug(&self.site_key)
    }

    /// True when this is a built-in site switched off in `disabled_sites.json`.
    pub fn is_disabled(&self) -> bool {
        self.key().is_some_and(crate::disabled::live)
    }

    pub fn exe_or_default(&self) -> &str {
        or_default(&self.tools.exe_path, DEFAULT_EXE)
    }

    pub fn checker_or_default(&self) -> &str {
        or_default(&self.tools.checker_args, DEFAULT_CHECKER_ARGS)
    }

    pub fn recorder_or_default(&self) -> &str {
        or_default(&self.tools.recorder_args, DEFAULT_RECORDER_ARGS)
    }

    pub fn gallery_dl_exe_or_default(&self) -> &str {
        or_default(&self.gallery_dl_exe, DEFAULT_GALLERY_DL_EXE)
    }

    /// Seconds between checks at priority `p`.
    pub fn interval_for(&self, p: CheckPriority) -> u64 {
        self.tools.check_every.secs(p, &LIVE_INTERVAL_DEFAULTS).max(MIN_LIVE_INTERVAL_SECS)
    }

    /// Seconds between checks of live streamers, or `None` when they are checked with the rest.
    pub fn live_interval(&self) -> Option<u64> {
        self.tools.check_every_live.map(|s| s.max(MIN_LIVE_INTERVAL_SECS))
    }

    /// The key shared by every site (live or posts) on the same website, so only one check runs at a time.
    pub fn queue_key(&self) -> String {
        crate::checkqueue::key_for(&self.url_template, &format!("live:{}", self.id))
    }

    pub fn end_after_or_default(&self) -> u64 {
        self.end_after_minutes.unwrap_or(DEFAULT_END_AFTER_MINUTES)
    }

    pub fn exists_grace_or_default(&self) -> u64 {
        self.health.file_exists_grace_secs.unwrap_or(DEFAULT_FILE_EXISTS_GRACE_SECS)
    }

    pub fn growth_grace_or_default(&self) -> u64 {
        self.health.growth_grace_secs.unwrap_or(DEFAULT_GROWTH_GRACE_SECS)
    }

    pub fn stall_window_or_default(&self) -> u64 {
        self.health.stall_window_secs.unwrap_or(DEFAULT_STALL_WINDOW_SECS)
    }

    pub fn file_check_or_default(&self) -> u64 {
        self.health.file_check_interval_secs.unwrap_or(DEFAULT_FILE_CHECK_INTERVAL_SECS)
    }

    pub fn quick_check_or_default(&self) -> u64 {
        self.quick_check_secs.unwrap_or(DEFAULT_QUICK_CHECK_SECS)
    }

    pub fn warning_clear_or_default(&self) -> u64 {
        self.warnings.warning_clear_minutes.unwrap_or(DEFAULT_WARNING_CLEAR_MINUTES)
    }

    pub fn restart_threshold_or_default(&self) -> u32 {
        self.health.restart_threshold.unwrap_or(DEFAULT_RESTART_THRESHOLD)
    }

    pub fn notify_cooldown_or_default(&self) -> u64 {
        self.alerts.notify_cooldown_minutes.unwrap_or(DEFAULT_NOTIFY_COOLDOWN_MINUTES)
    }

    pub fn notify_timeout_or_default(&self) -> u64 {
        self.alerts.notify_timeout_secs.unwrap_or(DEFAULT_NOTIFY_TIMEOUT_SECS)
    }

    /// Part length streamers inherit; `None` when splitting is off or no length is set.
    pub fn inherited_split_minutes(&self) -> Option<u64> {
        if self.split.split_enabled { self.split.split_minutes.filter(|m| *m > 0) } else { None }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Streamer {
    pub id: StreamerId,
    pub site_id: SiteId,
    pub name: String,
    pub url: String,
    pub enabled: bool,
    pub options: StreamerOptions,
    /// When the schedule last switched this streamer on or off; owned by the policy layer.
    pub schedule_runs: ScheduleRuns,
}

/// Per-streamer options edited from the streamer's settings panel.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct StreamerOptions {
    /// Write the recorder's stdout to this streamer's log file.
    pub log_stdout: bool,
    /// Write the recorder's stderr to this streamer's log file.
    pub log_stderr: bool,
    /// Overrides the site's subfolder layout; `None` inherits it.
    pub folder_layout: Option<FolderLayout>,
    /// Overrides the site's notification switch; `None` inherits it.
    pub notify: Option<bool>,
    /// Wait `intro_delay_minutes` after the stream goes live before recording.
    pub intro_delay_enabled: bool,
    /// Minutes to wait when the intro delay is enabled; 0 means no delay.
    pub intro_delay_minutes: u64,
    /// Record from the start and split the intro into its own part instead of waiting; `None` is off.
    pub intro_delay_split: Option<bool>,
    /// Overrides the site's split switch; `None` inherits it.
    pub split: Option<bool>,
    /// Minutes per part when splitting is on; blank uses the site's.
    pub split_minutes: Option<u64>,
    /// Overrides the site's auto-suffix switch; `None` inherits it.
    pub auto_suffix: Option<bool>,
    /// Automatic enabling and disabling of the streamer.
    pub schedule: Schedule,
    /// Records even when the recording limit is reached; owned by the Priority tab.
    #[serde(default)]
    pub always_record: bool,
    /// Overrides the site's upgrade-quality switch; `None` inherits it.
    #[serde(default)]
    pub upgrade_quality: Option<bool>,
    /// Overrides the site's quick-check switch; `None` inherits it.
    #[serde(default)]
    pub quick_check: Option<bool>,
    /// How often this streamer is checked; the site sets the seconds for each level.
    #[serde(default)]
    pub priority: CheckPriority,
    /// Stops this streamer from being checked; a recording already running carries on.
    #[serde(default)]
    pub pause_checking: bool,
    /// Replaces the site's recorder arguments for this streamer; blank inherits them.
    #[serde(default)]
    pub recorder_args: String,
}

/// Whether a schedule runs once or repeats weekly.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScheduleMode {
    #[default]
    OneOff,
    Recurring,
}

impl ScheduleMode {
    pub const ALL: [ScheduleMode; 2] = [ScheduleMode::OneOff, ScheduleMode::Recurring];
}

impl std::fmt::Display for ScheduleMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ScheduleMode::OneOff => write!(f, "One-off"),
            ScheduleMode::Recurring => write!(f, "Recurring"),
        }
    }
}

/// Times, in local time, between which a streamer is switched on and off.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Schedule {
    pub enabled: bool,
    pub mode: ScheduleMode,
    pub one_off_start: Option<NaiveDateTime>,
    pub one_off_end: Option<NaiveDateTime>,
    /// Weekdays a recurring schedule runs on, Monday first.
    pub days: [bool; 7],
    pub start_time: Option<NaiveTime>,
    pub end_time: Option<NaiveTime>,
}

/// The last time a schedule switched a streamer on and off.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ScheduleRuns {
    pub last_enable: Option<NaiveDateTime>,
    pub last_disable: Option<NaiveDateTime>,
}

impl StreamerOptions {
    /// The recorder arguments this streamer uses: its own, else the site's.
    pub fn recorder_or_site<'a>(&'a self, site: &'a Site) -> &'a str {
        let own = self.recorder_args.trim();
        if own.is_empty() { site.recorder_or_default() } else { own }
    }

    /// Minutes per part for this streamer; `None` means its recordings are not split.
    pub fn effective_split_minutes(&self, site: &Site) -> Option<u64> {
        match self.split {
            None => site.inherited_split_minutes(),
            Some(false) => None,
            Some(true) => self.split_minutes.filter(|m| *m > 0).or_else(|| site.inherited_split_minutes()),
        }
    }

    /// Minutes the intro is recorded as its own part, when the intro delay splits instead of waiting.
    pub fn intro_split_minutes(&self) -> Option<u64> {
        let on = self.intro_delay_enabled && self.intro_delay_split == Some(true);
        (on && self.intro_delay_minutes > 0).then_some(self.intro_delay_minutes)
    }

    /// Whether a restarted recording of this streamer gets a `_partN` suffix.
    pub fn effective_auto_suffix(&self, site: &Site) -> bool {
        self.auto_suffix.unwrap_or(site.split.auto_suffix)
    }

    /// Whether this streamer's recording is restarted when the stream offers a higher quality.
    pub fn effective_upgrade_quality(&self, site: &Site) -> bool {
        self.upgrade_quality.unwrap_or(site.upgrade_quality)
    }

    /// Whether this streamer is re-checked on its own shortly after its recording ends.
    pub fn effective_quick_check(&self, site: &Site) -> bool {
        self.quick_check.unwrap_or(site.quick_check)
    }
}

/// Notification and warning settings that apply to every site.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GlobalNotify {
    /// Sends no notification of any kind.
    pub disable_notifications: bool,
    /// Shows no warning chips.
    pub disable_warnings: bool,
    /// ntfy topic used by sites whose own topic is blank.
    pub ntfy_topic: String,
}

/// Which kinds of first check wait out part of their interval after the app starts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StartupDelay {
    /// Delays the first livestream checks.
    pub live: bool,
    /// Delays the first post checks.
    pub posts: bool,
}

/// Port the web UI listens on unless changed.
pub const DEFAULT_WEB_PORT: u16 = 8766;

/// Settings of the optional web UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebConfig {
    pub enabled: bool,
    pub port: u16,
    pub user: String,
    /// Salted password hash; blank means no password is set.
    pub pass_hash: String,
}

impl Default for WebConfig {
    fn default() -> Self {
        Self { enabled: false, port: DEFAULT_WEB_PORT, user: String::new(), pass_hash: String::new() }
    }
}

/// In-memory view of the config files (settings.json, sites.json, streamers.json, state.json).
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub next_id: u64,
    pub default_output_dir: String,
    /// Most streamers recorded at once; `None` is unlimited.
    pub max_recordings: Option<u32>,
    /// Global notification and warning switches and the fallback ntfy topic.
    pub notifications: GlobalNotify,
    /// Web UI switch, port and login.
    pub web: WebConfig,
    /// Whether the first livestream and post checks are delayed at startup.
    pub startup_delay: StartupDelay,
    /// Global video and image player commands.
    pub players: Players,
    /// Whether newly added streamers and accounts start with stdout and stderr logging on.
    pub log_new: bool,
    pub sites: Vec<Site>,
    pub streamers: Vec<Streamer>,
}

impl Settings {
    /// Removes the switched-off livestream sites and their streamers.
    pub fn strip_disabled(&mut self) {
        self.sites.retain(|s| !s.is_disabled());
        let sites = &self.sites;
        self.streamers.retain(|st| sites.iter().any(|s| s.id == st.site_id));
    }

    /// A copy without the switched-off livestream sites and their streamers.
    pub fn without_disabled(&self) -> Settings {
        let mut s = self.clone();
        s.strip_disabled();
        s
    }
}

/// The external tools and bundled plugins one workload outside the engine needs, for the setup checks.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ToolNeeds {
    /// The yt-dlp path as typed (blank is the default one); `None` when yt-dlp is not run.
    pub yt_dlp: Option<String>,
    /// The gallery-dl path as typed (blank is the default one); `None` when gallery-dl is not run.
    pub gallery_dl: Option<String>,
    /// Uses the `jjtiktokfeed:` yt-dlp plugin.
    pub tiktok_feed_plugin: bool,
    /// Uses the bundled gallery-dl plugin.
    pub snapchat_rsc_plugin: bool,
}

/// Reads the saved tool needs of the workloads outside the engine; called off the engine's loop.
pub type ToolNeedsSource = fn() -> Vec<ToolNeeds>;

/// What the web server is doing, shown in the Web UI settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WebStatus {
    /// Switched off.
    Off,
    /// Switched on but no username or password is set yet.
    NoLogin,
    Running { port: u16 },
    /// The server could not start; holds the reason.
    Failed(String),
}

/// Who decides when the engine starts recording.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    /// The engine starts a recorder whenever an enabled streamer is live.
    Autonomous,
    /// The engine starts a recorder only when sent `StartRecording`.
    Managed,
}

#[derive(Debug, Clone)]
pub enum Command {
    /// Re-reads the config files and applies them; keeps the current settings if the file is invalid.
    Reload,
    /// The tools needed outside the engine changed; runs the setup checks against these.
    ToolNeedsChanged(Vec<ToolNeeds>),
    /// Starts recording a live streamer that has no recorder running.
    StartRecording { id: StreamerId },
    /// Starts an extra recorder for a streamer that is already recording, for a split.
    StartSegment { id: StreamerId },
    /// Stops one segment's recorder, leaving the streamer's other recorders running.
    StopSegment { id: RecorderId },
    /// Stops a streamer's recorders; an autonomous engine starts them again at the next live check.
    StopRecording { id: StreamerId },
    /// Runs the site's checker for this streamer alone and applies the result to its status.
    QuickCheck { id: StreamerId },
    /// Asks whether a recording streamer is still live; the answer comes back as `Event::LiveProbe`.
    LiveProbe { id: StreamerId },
    /// Replaces a site's checker_args until cleared with `None`.
    #[allow(dead_code)]
    SetCheckerOverride { site_id: SiteId, args: Option<String> },
    /// Replaces a streamer's recorder_args for new recordings until cleared with `None`.
    #[allow(dead_code)]
    SetRecorderOverride { streamer_id: StreamerId, args: Option<String> },
    /// Re-runs the setup checks and clears recording problems shown for streamers.
    Recheck,
    /// Stops all recorders gracefully, then ends the engine.
    Shutdown,
}

/// A video's resolution and frame rate; the frame rate is in thousandths of a frame per second.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Quality {
    pub width: u32,
    pub height: u32,
    pub fps_milli: Option<u32>,
}

impl Quality {
    /// A quality from a frame rate in frames per second; an unusable rate becomes `None`.
    pub fn new(width: u32, height: u32, fps: Option<f64>) -> Self {
        let fps_milli = fps.filter(|f| f.is_finite() && *f > 0.0 && *f < 1000.0).map(|f| (f * 1000.0).round() as u32);
        Self { width, height, fps_milli }
    }

    pub fn area(&self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }

    /// The frame rate rounded to whole frames per second.
    pub fn fps_rounded(&self) -> Option<u32> {
        self.fps_milli.map(|m| m.saturating_add(500) / 1000)
    }
}

impl std::fmt::Display for Quality {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}x{}", self.width, self.height)?;
        match self.fps_rounded() {
            Some(fps) => write!(f, "@{fps}"),
            None => Ok(()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StreamerStatus {
    pub live: bool,
    pub recording: bool,
    /// Unix seconds of the last check that covered this streamer.
    pub last_checked: Option<u64>,
    /// The latest check could not be trusted for this streamer, so it can't prove the stream ended.
    pub check_failed: bool,
    /// Quality of the stream's best format in the latest check; `None` when not live or not reported.
    pub quality: Option<Quality>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecorderState {
    Starting,
    Running,
    Stopping,
    /// Root process exited; waiting for every tracked process to be gone.
    Exited(Option<i32>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProcSample {
    pub pid: u32,
    pub name: String,
    pub cpu_percent: f32,
    pub mem_bytes: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProcessInfo {
    pub id: RecorderId,
    pub streamer_id: StreamerId,
    pub streamer_name: String,
    pub site_name: String,
    pub state: RecorderState,
    pub uptime_secs: u64,
    /// The process we spawned (the PyInstaller bootloader when one is present).
    pub root: Option<ProcSample>,
    /// The real yt-dlp process; equals `root` when there is no bootloader.
    pub ytdlp: Option<ProcSample>,
    pub has_bootloader: bool,
    pub ffmpeg: Vec<ProcSample>,
    /// Every other live process of the recorder's tree, whatever its name.
    pub other: Vec<ProcSample>,
    pub last_line: String,
    pub cmdline: String,
}

/// A setup problem and how to fix it; `command` is shown with a copy button.
#[derive(Debug, Clone, PartialEq)]
pub struct Notice {
    pub title: String,
    pub steps: String,
    pub command: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Event {
    StreamerStatus { id: StreamerId, status: StreamerStatus },
    SiteChecked { id: SiteId, at: u64, ok: bool, problem: Option<String> },
    /// A setup problem blocking a streamer's recording; `None` clears it.
    StreamerIssue { id: StreamerId, issue: Option<String> },
    /// Setup problems found before anything runs; empty means all clear.
    Preflight(Vec<Notice>),
    ProcessUpdate(ProcessInfo),
    ProcessRemoved(RecorderId),
    /// One line of a recorder's output; sent only for sites with output forwarding on.
    Output { id: StreamerId, recorder: RecorderId, line: String },
    /// The answer to a `Command::LiveProbe`: whether the streamer is live, or why that could not be told.
    LiveProbe { id: StreamerId, live: Result<bool, String> },
    /// The streamers a checker is on right now; the full set, sent whenever it changes.
    Checking(Vec<StreamerId>),
    /// The priority check groups waiting for their website's turn; the full set, sent whenever it changes.
    Waiting(Vec<GroupWait>),
    Log(String),
}

/// Most log lines the UI can keep; the saved UI log holds at least this many.
pub const LOG_HISTORY_MAX: usize = 5000;

/// Cheap handle for sending commands to the engine.
#[derive(Clone)]
pub struct EngineClient {
    tx: UnboundedSender<Command>,
}

impl EngineClient {
    pub fn new(tx: UnboundedSender<Command>) -> Self {
        Self { tx }
    }

    pub fn send(&self, cmd: Command) {
        let _ = self.tx.send(cmd);
    }
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_groups_are_named_after_their_site_and_level() {
        assert_eq!(CheckGroup::priority("Twitch", CheckPriority::Highest).to_string(), "Twitch \u{2013} Highest");
        assert_eq!(CheckGroup::live("Twitch").to_string(), "Twitch \u{2013} Live");
        assert_eq!(CheckGroup::account("X", CheckPriority::Normal, "alice").to_string(), "X posts \u{2013} Normal (alice)");
    }

    #[test]
    fn site_key_slugs_are_unique_and_round_trip() {
        for k in SiteKey::ALL {
            assert_eq!(SiteKey::from_slug(k.slug()), Some(k));
        }
        assert_eq!(SiteKey::from_slug(""), None);
        assert_eq!(SiteKey::from_slug("nope"), None);
    }

    #[test]
    fn old_sites_json_without_gallery_dl_fields_loads_as_yt_dlp() {
        let mut v = serde_json::to_value(site_with(false, None)).unwrap();
        for k in ["stream_checker", "gallery_dl_exe", "gallery_dl_args"] {
            v.as_object_mut().unwrap().remove(k);
        }
        let site: Site = serde_json::from_value(v).unwrap();
        assert_eq!(site.tools.stream_checker, StreamChecker::YtDlp);
        assert!(site.gallery_dl_exe.is_empty() && site.gallery_dl_args.is_empty());
        assert_eq!(site.gallery_dl_exe_or_default(), DEFAULT_GALLERY_DL_EXE);
    }

    #[test]
    fn old_sites_json_without_player_fields_loads_blank() {
        let mut v = serde_json::to_value(site_with(false, None)).unwrap();
        for k in ["video_player", "image_player"] {
            v.as_object_mut().unwrap().remove(k);
        }
        let site: Site = serde_json::from_value(v).unwrap();
        assert!(site.players.video_player.is_empty() && site.players.image_player.is_empty());
    }

    #[test]
    fn old_sites_json_without_site_key_still_loads() {
        let mut v = serde_json::to_value(site_with(false, None)).unwrap();
        v.as_object_mut().unwrap().remove("site_key");
        let site: Site = serde_json::from_value(v).unwrap();
        assert!(site.site_key.is_empty() && site.key().is_none());
    }

    fn site_with(split_enabled: bool, split_minutes: Option<u64>) -> Site {
        Site {
            id: 1,
            name: "s".into(),
            site_key: String::new(),
            tools: crate::api::SiteTools {
                exe_path: String::new(),
                check_every: CheckEvery::default(),
                check_every_live: None,
                checker_args: String::new(),
                recorder_args: String::new(),
                stream_checker: StreamChecker::default(),
            },
            url_template: String::new(),
            output_dir: String::new(),
            folder_layout: FolderLayout::default(),
            log_checker_stdout: false,
            log_checker_stderr: false,
            end_after_minutes: None,
            health: crate::api::SiteHealth {
                file_exists_grace_secs: None,
                growth_grace_secs: None,
                stall_window_secs: None,
                file_check_interval_secs: None,
                restart_threshold: None,
                restart_stalled: true,
            },
            warnings: crate::api::SiteWarnings {
                warning_clear_minutes: None,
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
                notify_desktop: false,
                notify_ntfy: false,
                ntfy_topic: String::new(),
                notify_cooldown_minutes: None,
                notify_timeout_secs: None,
                notify_confirmed: false,
                notify_stalled: false,
                notify_restarted: false,
                notify_on_launch: false,
                notify_live: true,
                notify_interrupts: false,
                notify_errors: false,
            },
            split: crate::api::SiteSplit {
                split_enabled,
                split_minutes,
                auto_suffix: true,
            },
            paused: false,
            upgrade_quality: false,
            quick_check: false,
            quick_check_secs: None,
            new_priority: CheckPriority::Normal,
            gallery_dl_exe: String::new(),
            gallery_dl_args: String::new(),
            players: Default::default(),
        }
    }

    #[test]
    fn streamer_split_inherits_overrides_or_turns_off() {
        let site = site_with(true, Some(60));
        let opts = |split, minutes| StreamerOptions { split, split_minutes: minutes, ..Default::default() };
        assert_eq!(opts(None, Some(10)).effective_split_minutes(&site), Some(60));
        assert_eq!(opts(Some(false), Some(10)).effective_split_minutes(&site), None);
        assert_eq!(opts(Some(true), Some(10)).effective_split_minutes(&site), Some(10));
        assert_eq!(opts(Some(true), None).effective_split_minutes(&site), Some(60));
    }

    #[test]
    fn split_needs_a_length_from_somewhere() {
        let off = site_with(false, Some(60));
        let blank = site_with(true, None);
        let on = StreamerOptions { split: Some(true), ..Default::default() };
        assert_eq!(StreamerOptions::default().effective_split_minutes(&off), None);
        assert_eq!(StreamerOptions::default().effective_split_minutes(&blank), None);
        assert_eq!(on.effective_split_minutes(&off), None);
    }

    #[test]
    fn intro_split_needs_the_delay_on_a_length_and_the_switch() {
        let opts = |enabled, minutes, split| StreamerOptions {
            intro_delay_enabled: enabled,
            intro_delay_minutes: minutes,
            intro_delay_split: split,
            ..Default::default()
        };
        assert_eq!(opts(true, 5, Some(true)).intro_split_minutes(), Some(5));
        assert_eq!(opts(false, 5, Some(true)).intro_split_minutes(), None);
        assert_eq!(opts(true, 0, Some(true)).intro_split_minutes(), None);
        assert_eq!(opts(true, 5, None).intro_split_minutes(), None);
    }

    #[test]
    fn auto_suffix_follows_site_unless_overridden() {
        let site = site_with(false, None);
        assert!(StreamerOptions::default().effective_auto_suffix(&site));
        let off = StreamerOptions { auto_suffix: Some(false), ..Default::default() };
        assert!(!off.effective_auto_suffix(&site));
    }

    #[test]
    fn output_kind_is_detected_from_flags() {
        assert_eq!(CheckOutput::detect("--dump-json {urls}"), Some(CheckOutput::Json));
        assert_eq!(CheckOutput::detect("-s --print x {urls}"), Some(CheckOutput::Simulate));
        assert_eq!(CheckOutput::detect("--simulate --dump-json {urls}"), Some(CheckOutput::Json));
        assert_eq!(CheckOutput::detect("--cookies-from-browser firefox {urls}"), None);
    }

    #[test]
    fn site_deserializes_without_the_newer_notification_fields() {
        let mut value = serde_json::to_value(site_with(false, None)).unwrap();
        let map = value.as_object_mut().unwrap();
        for key in ["notify_interrupts", "notify_errors", "warn_stalled", "warn_restarts", "upgrade_quality"] {
            map.remove(key);
        }
        let site: Site = serde_json::from_value(value).unwrap();
        assert!(!site.alerts.notify_interrupts && !site.alerts.notify_errors && !site.warnings.warn_stalled && !site.warnings.warn_restarts && !site.upgrade_quality);
    }

    #[test]
    fn streamer_options_without_priority_are_normal() {
        let mut value = serde_json::to_value(StreamerOptions::default()).unwrap();
        value.as_object_mut().unwrap().remove("priority");
        let opts: StreamerOptions = serde_json::from_value(value).unwrap();
        assert_eq!(opts.priority, CheckPriority::Normal);
    }

    #[test]
    fn old_interval_fields_are_ignored_and_defaults_apply() {
        let mut value = serde_json::to_value(site_with(false, None)).unwrap();
        value.as_object_mut().unwrap().remove("check_every");
        value.as_object_mut().unwrap().insert("interval_secs".into(), serde_json::json!(45));
        let site: Site = serde_json::from_value(value).unwrap();
        let secs: Vec<u64> = CheckPriority::ALL.iter().map(|p| site.interval_for(*p)).collect();
        assert_eq!(secs, vec![60, 120, 180, 300, 900]);
    }

    #[test]
    fn check_every_overrides_one_level_and_raising_stops_at_highest() {
        let mut every = CheckEvery::default();
        every.set(CheckPriority::Low, Some(250));
        assert_eq!(every.secs(CheckPriority::Low, &LIVE_INTERVAL_DEFAULTS), 250);
        assert_eq!(every.secs(CheckPriority::Normal, &LIVE_INTERVAL_DEFAULTS), 180);
        assert_eq!(CheckPriority::Lowest.raised(), CheckPriority::Low);
        assert_eq!(CheckPriority::Highest.raised(), CheckPriority::Highest);
    }

    #[test]
    fn site_without_restart_stalled_keeps_it_on() {
        let mut value = serde_json::to_value(site_with(false, None)).unwrap();
        value.as_object_mut().unwrap().remove("restart_stalled");
        let site: Site = serde_json::from_value(value).unwrap();
        assert!(site.health.restart_stalled);
    }

    #[test]
    fn site_without_live_and_warning_switches_keeps_them_on() {
        let mut value = serde_json::to_value(site_with(false, None)).unwrap();
        for key in ["notify_live", "warnings_enabled", "flash_stalled", "flash_restarts", "flash_interrupts", "flash_errors"] {
            value.as_object_mut().unwrap().remove(key);
        }
        let site: Site = serde_json::from_value(value).unwrap();
        assert!(site.alerts.notify_live && site.warnings.warnings_enabled);
        assert!(site.warnings.flash_stalled && site.warnings.flash_restarts && site.warnings.flash_interrupts && site.warnings.flash_errors);
    }

    #[test]
    fn global_notify_fills_missing_fields_with_defaults() {
        let g: GlobalNotify = serde_json::from_str("{}").unwrap();
        assert_eq!(g, GlobalNotify::default());
    }

    #[test]
    fn streamer_options_without_pause_checking_load_as_off() {
        let mut value = serde_json::to_value(StreamerOptions::default()).unwrap();
        value.as_object_mut().unwrap().remove("pause_checking");
        let o: StreamerOptions = serde_json::from_value(value).unwrap();
        assert!(!o.pause_checking);
    }

    #[test]
    fn streamer_options_without_recorder_args_load_as_blank() {
        let mut value = serde_json::to_value(StreamerOptions::default()).unwrap();
        value.as_object_mut().unwrap().remove("recorder_args");
        let o: StreamerOptions = serde_json::from_value(value).unwrap();
        assert!(o.recorder_args.is_empty());
    }

    #[test]
    fn recorder_args_follow_site_unless_overridden() {
        let site = site_with(false, None);
        let mut o = StreamerOptions::default();
        assert_eq!(o.recorder_or_site(&site), site.recorder_or_default());
        o.recorder_args = "  --x {url} ".into();
        assert_eq!(o.recorder_or_site(&site), "--x {url}");
    }

    #[test]
    fn upgrade_quality_follows_site_unless_overridden() {
        let mut site = site_with(false, None);
        assert!(!StreamerOptions::default().effective_upgrade_quality(&site));
        site.upgrade_quality = true;
        assert!(StreamerOptions::default().effective_upgrade_quality(&site));
        let off = StreamerOptions { upgrade_quality: Some(false), ..Default::default() };
        assert!(!off.effective_upgrade_quality(&site));
        site.upgrade_quality = false;
        let on = StreamerOptions { upgrade_quality: Some(true), ..Default::default() };
        assert!(on.effective_upgrade_quality(&site));
    }

    #[test]
    fn quick_check_follows_site_unless_overridden() {
        let mut site = site_with(false, None);
        assert!(!StreamerOptions::default().effective_quick_check(&site));
        site.quick_check = true;
        assert!(StreamerOptions::default().effective_quick_check(&site));
        let off = StreamerOptions { quick_check: Some(false), ..Default::default() };
        assert!(!off.effective_quick_check(&site));
        site.quick_check = false;
        let on = StreamerOptions { quick_check: Some(true), ..Default::default() };
        assert!(on.effective_quick_check(&site));
    }

    #[test]
    fn live_interval_is_blank_by_default_and_clamped_to_the_minimum() {
        let mut site = site_with(false, None);
        assert_eq!(site.live_interval(), None);
        site.tools.check_every_live = Some(900);
        assert_eq!(site.live_interval(), Some(900));
        site.tools.check_every_live = Some(1);
        assert_eq!(site.live_interval(), Some(MIN_LIVE_INTERVAL_SECS));
    }

    #[test]
    fn old_sites_json_without_check_every_live_still_loads() {
        let mut v = serde_json::to_value(site_with(false, None)).unwrap();
        v.as_object_mut().unwrap().remove("check_every_live");
        let site: Site = serde_json::from_value(v).unwrap();
        assert_eq!(site.tools.check_every_live, None);
    }

    #[test]
    fn quick_check_delay_defaults_when_blank() {
        let mut site = site_with(false, None);
        assert_eq!(site.quick_check_or_default(), DEFAULT_QUICK_CHECK_SECS);
        site.quick_check_secs = Some(12);
        assert_eq!(site.quick_check_or_default(), 12);
    }

    #[test]
    fn old_settings_deserialize_without_the_quick_check_fields() {
        let mut value = serde_json::to_value(site_with(false, None)).unwrap();
        for key in ["quick_check", "quick_check_secs"] {
            value.as_object_mut().unwrap().remove(key);
        }
        let site: Site = serde_json::from_value(value).unwrap();
        assert!(!site.quick_check && site.quick_check_secs.is_none());
        let mut opts = serde_json::to_value(StreamerOptions::default()).unwrap();
        opts.as_object_mut().unwrap().remove("quick_check");
        let opts: StreamerOptions = serde_json::from_value(opts).unwrap();
        assert_eq!(opts.quick_check, None);
    }

    #[test]
    fn quality_rounds_and_prints_its_frame_rate() {
        assert_eq!(Quality::new(1920, 1080, Some(60.039)).to_string(), "1920x1080@60");
        assert_eq!(Quality::new(1280, 720, Some(29.97)).fps_rounded(), Some(30));
        assert_eq!(Quality::new(640, 1280, None).to_string(), "640x1280");
        assert_eq!(Quality::new(640, 1280, Some(0.0)).fps_milli, None);
        assert_eq!(Quality::new(1920, 1080, None).area(), 2_073_600);
    }

    #[test]
    fn streamer_options_deserializes_without_upgrade_quality() {
        let mut value = serde_json::to_value(StreamerOptions::default()).unwrap();
        value.as_object_mut().unwrap().remove("upgrade_quality");
        let opts: StreamerOptions = serde_json::from_value(value).unwrap();
        assert_eq!(opts.upgrade_quality, None);
    }

    #[test]
    fn streamer_options_deserializes_without_always_record() {
        let mut value = serde_json::to_value(StreamerOptions::default()).unwrap();
        value.as_object_mut().unwrap().remove("always_record");
        let opts: StreamerOptions = serde_json::from_value(value).unwrap();
        assert!(!opts.always_record);
    }
}
