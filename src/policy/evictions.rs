//! Recordings stopped to make room for a higher-priority one.

use super::{HashMap, HashSet, StreamerId};

#[derive(Default)]
pub(super) struct Evictions {
    /// Streamers already told to stop for a higher-priority one, so the stop is logged once.
    pub(super) stopping: HashSet<StreamerId>,
    /// Names of the streamers evicted for a held live notification, by the streamer it is for.
    pub(super) notes: HashMap<StreamerId, Vec<String>>,
}
