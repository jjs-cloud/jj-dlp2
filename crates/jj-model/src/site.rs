//! A livestream site and the groups of settings it is made of.

use crate::*;
use serde::{Deserialize, Serialize};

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
    /// Blank uses `DEFAULT_GALLERY_DL_EXE`; only used with the gallery-dl stream checker.
    #[serde(default)]
    pub gallery_dl_exe: String,
    /// gallery-dl listing arguments (`{url}` = the profile's posts URL); no fallback, required with the gallery-dl stream checker.
    #[serde(default)]
    pub gallery_dl_args: String,
}

/// When a site is checked, and what is logged while it is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SiteChecking {
    /// Skip checks for this site's streamers; recordings already running continue.
    pub paused: bool,
    /// Minutes without a live sighting after which a stream counts as ended.
    pub end_after_minutes: Option<u64>,
    /// Re-check a streamer alone shortly after its recording ends, to catch a quick restart.
    #[serde(default)]
    pub quick_check: bool,
    /// Seconds to wait after a recording ends before the quick check; blank uses the default.
    #[serde(default)]
    pub quick_check_secs: Option<u64>,
    /// The check priority a streamer added to this site starts with.
    #[serde(default)]
    pub new_priority: CheckPriority,
    /// Write the checker's stdout to this site's checker log file.
    pub log_checker_stdout: bool,
    /// Write the checker's stderr to this site's checker log file.
    pub log_checker_stderr: bool,
}

/// Where and at what quality a site records.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SiteRecording {
    /// Empty means use the global output directory.
    pub output_dir: String,
    /// Subfolders recordings are placed in below the output folder.
    pub folder_layout: FolderLayout,
    /// Restart a recording once per live span when the stream offers a higher quality than is being recorded.
    #[serde(default)]
    pub upgrade_quality: bool,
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
    /// Stored as keys of the site itself, not as a nested object.
    #[serde(flatten)]
    pub checking: SiteChecking,
    /// Stored as keys of the site itself, not as a nested object.
    #[serde(flatten)]
    pub recording: SiteRecording,
    /// Stream URL pattern; `{username}` is replaced with the name typed when adding a streamer.
    pub url_template: String,
    /// Stored as keys of the site itself, not as a nested object.
    #[serde(flatten)]
    pub health: SiteHealth,
    /// Stored as keys of the site itself, not as a nested object.
    #[serde(flatten)]
    pub warnings: SiteWarnings,
    /// Site colour as `#RRGGBB`; `None` uses the theme's secondary accent.
    pub color: Option<String>,
    /// Stored as keys of the site itself, not as a nested object.
    #[serde(flatten)]
    pub alerts: SiteAlerts,
    /// Stored as keys of the site itself, not as a nested object.
    #[serde(flatten)]
    pub split: SiteSplit,
    /// Stored as keys of the site itself, not as a nested object.
    #[serde(flatten)]
    pub players: SitePlayers,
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
    /// The same site under `id`; a site being created has id 0 until one is given to it.
    pub fn with_id(self, id: SiteId) -> Site {
        Site { id, ..self }
    }

    /// The built-in site this is, if any.
    pub fn key(&self) -> Option<SiteKey> {
        SiteKey::from_slug(&self.site_key)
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
        or_default(&self.tools.gallery_dl_exe, DEFAULT_GALLERY_DL_EXE)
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
        jj_core::checkqueue::key_for(&self.url_template, &format!("live:{}", self.id))
    }

    pub fn end_after_or_default(&self) -> u64 {
        self.checking.end_after_minutes.unwrap_or(DEFAULT_END_AFTER_MINUTES)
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
        self.checking.quick_check_secs.unwrap_or(DEFAULT_QUICK_CHECK_SECS)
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
