//! Recordings stopped to make room for a higher-priority one.

use super::{HashMap, HashSet, StreamerId};

#[derive(Default)]
pub(super) struct Evictions {
    /// Streamers already told to stop for a higher-priority one, so the stop is logged once.
    pub(super) stopping: HashSet<StreamerId>,
    /// Names of the streamers evicted for a held live notification, by the streamer it is for.
    pub(super) notes: HashMap<StreamerId, Vec<String>>,
}

impl Evictions {
    /// Notes that the streamer is being stopped; true the first time, which is when to log it.
    pub(super) fn first_stop(&mut self, id: StreamerId) -> bool {
        self.stopping.insert(id)
    }

    pub(super) fn recording_ended(&mut self, id: StreamerId) {
        self.stopping.remove(&id);
    }

    /// Keeps the evicted names until the live notification of `id` is sent.
    pub(super) fn hold_note(&mut self, id: StreamerId, evicted: Vec<String>) {
        self.notes.insert(id, evicted);
    }

    pub(super) fn take_note(&mut self, id: StreamerId) -> Vec<String> {
        self.notes.remove(&id).unwrap_or_default()
    }

    /// Drops streamers that `keep` rejects.
    pub(super) fn retain(&mut self, keep: impl Fn(StreamerId) -> bool) {
        self.stopping.retain(|id| keep(*id));
        self.notes.retain(|id, _| keep(*id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stop_is_logged_once_and_a_note_is_taken_once() {
        let mut evictions = Evictions::default();
        assert!(evictions.first_stop(1));
        assert!(!evictions.first_stop(1));
        evictions.recording_ended(1);
        assert!(evictions.first_stop(1));
        evictions.hold_note(2, vec!["a".to_string()]);
        assert_eq!(evictions.take_note(2), vec!["a".to_string()]);
        assert!(evictions.take_note(2).is_empty());
    }
}
