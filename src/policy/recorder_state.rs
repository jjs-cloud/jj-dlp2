//! What the policy layer remembers about each recorder process.

use super::{warnings, HashMap, Instant, RecorderId, RecordingFile, StreamerId};

#[derive(Default)]
pub(super) struct RecorderTracking {
    /// Output lines waiting to be sent to front ends, per recording.
    pub(super) pending_output: HashMap<RecorderId, Vec<String>>,
    pub(super) last_files: HashMap<RecorderId, RecordingFile>,
    /// Running recorders as (streamer id, root pid), used for log toggle markers.
    pub(super) pids: HashMap<RecorderId, (StreamerId, u32)>,
    /// When each running recorder started, for the elapsed time in output log messages.
    pub(super) started: HashMap<RecorderId, Instant>,
    /// Seconds into each recorder's run at which output patterns matched, for the exit summary.
    pub(super) hits: HashMap<RecorderId, warnings::HitTimes>,
}
