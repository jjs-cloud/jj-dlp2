//! What a blank setting falls back to.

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

/// Port the web UI listens on unless changed.
pub const DEFAULT_WEB_PORT: u16 = 8766;

/// Most log lines the UI can keep; the saved UI log holds at least this many.
pub const LOG_HISTORY_MAX: usize = 5000;
