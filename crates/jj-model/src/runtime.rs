//! What is measured while the app runs: stream quality, streamer status and recorder processes.

use crate::*;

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

/// A listed process other than a recorder, with the samples of its tree; see `jj_core::procs`.
#[derive(Debug, Clone, PartialEq)]
pub struct TaskProcess {
    pub task: jj_core::procs::Task,
    pub uptime_secs: u64,
    /// The real yt-dlp process of a yt-dlp task.
    pub ytdlp: Option<ProcSample>,
    /// The PyInstaller bootloader above `ytdlp`, when there is one.
    pub bootloader: Option<ProcSample>,
    pub ffmpeg: Vec<ProcSample>,
    pub other: Vec<ProcSample>,
    /// Pids whose CPU use is not known yet, as it takes two samples to measure.
    pub unmeasured: Vec<u32>,
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
