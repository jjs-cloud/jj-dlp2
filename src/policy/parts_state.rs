//! State for splitting a recording into parts. Only the policy layer touches it.

use super::{HashMap, HashSet, Instant, PathBuf, RecorderId, Splitter, Step, StreamerId};

#[derive(Default)]
pub(super) struct PartsState {
    /// Streamers whose current part was prepared but whose recorder has not started yet.
    pub(super) pending: HashSet<StreamerId>,
    /// Follows each streamer's recorders and the split in flight.
    pub(super) splitter: Splitter,
    /// Recorders stopped on purpose by a split, so their exit is not a restart.
    pub(super) retiring: HashSet<RecorderId>,
    /// Part-1 files to rename once the recorder writing them has exited.
    pub(super) rename_on_exit: HashMap<RecorderId, (StreamerId, PathBuf)>,
    /// The part number in the recorder arguments last sent to the engine for each streamer.
    pub(super) override_part: HashMap<StreamerId, u32>,
}

/// What the policy layer still has to do after a recorder has exited.
pub(super) struct PartExit {
    /// A split stopped this recorder, so the exit is not a restart.
    pub(super) was_retiring: bool,
    /// The streamer and part-1 file that can be renamed now.
    pub(super) rename: Option<(StreamerId, PathBuf)>,
    /// The next step of a split that was waiting for this exit.
    pub(super) step: Option<Step>,
}

impl PartsState {
    /// Whether the engine has to be sent new recorder arguments to record `part`.
    pub(super) fn needs_override(&self, id: StreamerId, part: u32) -> bool {
        self.override_part.get(&id).copied().unwrap_or(1) != part
    }

    pub(super) fn recorder_exited(&mut self, id: RecorderId, now: Instant) -> PartExit {
        PartExit {
            was_retiring: self.retiring.remove(&id),
            rename: self.rename_on_exit.remove(&id),
            step: self.splitter.on_gone(id, now),
        }
    }
}
