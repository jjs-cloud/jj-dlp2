//! State for splitting a recording into parts. Only the policy layer touches it.

use super::{HashMap, HashSet, PathBuf, RecorderId, Splitter, StreamerId};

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
