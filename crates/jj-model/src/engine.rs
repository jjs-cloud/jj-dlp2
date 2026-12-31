//! The engine API: commands in, events out.

use crate::*;
use tokio::sync::mpsc::UnboundedSender;

/// The external tools and bundled plugins one workload outside the engine needs, for the setup checks.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ToolNeeds {
    /// The yt-dlp path as typed (blank is the default one); `None` when yt-dlp is not run.
    pub yt_dlp: Option<String>,
    /// The gallery-dl path as typed (blank is the default one); `None` when gallery-dl is not run.
    pub gallery_dl: Option<String>,
    /// The bundled plugins it uses.
    pub plugins: Vec<&'static Plugin>,
}

/// Reads the saved tool needs of the workloads outside the engine; called off the engine's loop.
pub type ToolNeedsSource = fn() -> Vec<ToolNeeds>;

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
    /// Applies these settings, which the sender has saved.
    Reload(Box<Settings>),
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

/// A setup problem and how to fix it; `command` is shown with a copy button.
#[derive(Debug, Clone, PartialEq)]
pub struct Notice {
    pub title: String,
    pub steps: String,
    pub command: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Event {
    /// How a streamer is now. Only the latest matters; what happened is reported by the events below.
    StreamerStatus { id: StreamerId, status: StreamerStatus },
    /// A streamer that had no recorder now has one.
    RecordingStarted { id: StreamerId },
    /// The engine asked a recorder to stop, so its exit is on purpose.
    StopRequested { id: StreamerId, recorder: RecorderId },
    /// A streamer's last recorder is gone.
    RecordingEnded { id: StreamerId },
    SiteChecked { id: SiteId, at: u64, ok: bool, problem: Option<String> },
    /// A setup problem blocking a streamer's recording; `None` clears it.
    StreamerIssue { id: StreamerId, issue: Option<String> },
    /// Setup problems found before anything runs; empty means all clear.
    Preflight(Vec<Notice>),
    ProcessUpdate(ProcessInfo),
    ProcessRemoved(RecorderId),
    /// Every listed process other than the recorders; sent only while the list is watched.
    TaskProcesses(Vec<TaskProcess>),
    /// Recorder output is waiting to be taken from the tail.
    Output(OutputTail),
    /// Lines of a recorder's output matched its site's interrupt or error patterns.
    Matched { id: StreamerId, recorder: RecorderId, matches: Matches },
    /// The answer to a `Command::LiveProbe`: whether the streamer is live, or why that could not be told.
    LiveProbe { id: StreamerId, live: Result<bool, String> },
    /// The streamers a checker is on right now; the full set, sent whenever it changes.
    Checking(Vec<StreamerId>),
    /// The priority check groups waiting for their website's turn; the full set, sent whenever it changes.
    Waiting(Vec<GroupWait>),
    Log(String),
}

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
