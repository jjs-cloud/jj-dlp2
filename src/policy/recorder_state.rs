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

impl RecorderTracking {
    pub(super) fn streamer_of(&self, id: RecorderId) -> Option<StreamerId> {
        self.pids.get(&id).map(|(streamer, _)| *streamer)
    }

    pub(super) fn is_running(&self, id: RecorderId) -> bool {
        self.pids.contains_key(&id)
    }

    /// Whether any recorder is running for the streamer.
    pub(super) fn records(&self, streamer: StreamerId) -> bool {
        self.pids.values().any(|(s, _)| *s == streamer)
    }

    /// Process IDs of the streamer's recorders.
    pub(super) fn pids_of(&self, streamer: StreamerId) -> Vec<u32> {
        self.pids.values().filter(|(s, _)| *s == streamer).map(|(_, pid)| *pid).collect()
    }

    /// Forgets the process of a recorder that has exited.
    pub(super) fn exited(&mut self, id: RecorderId) {
        self.pids.remove(&id);
        self.started.remove(&id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_streamer_is_recorded_until_its_recorder_exits() {
        let mut recorders = RecorderTracking::default();
        recorders.pids.insert(7, (1, 4242));
        assert_eq!(recorders.streamer_of(7), Some(1));
        assert!(recorders.is_running(7) && recorders.records(1));
        assert_eq!(recorders.pids_of(1), vec![4242]);
        recorders.exited(7);
        assert!(!recorders.is_running(7) && !recorders.records(1));
    }
}
