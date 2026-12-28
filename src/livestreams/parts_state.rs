//! State for splitting a recording into parts. Only the policy layer touches it.

use super::{HashMap, HashSet, Instant, PartRecord, PathBuf, RecorderId, Splitter, Step, StreamerId};

#[derive(Default)]
pub(crate) struct PartsState {
    /// Streamers whose current part was prepared but whose recorder has not started yet.
    pub(crate) pending: HashSet<StreamerId>,
    /// Follows each streamer's recorders and the split in flight.
    pub(crate) splitter: Splitter,
    /// Recorders stopped on purpose by a split, so their exit is not a restart.
    pub(crate) retiring: HashSet<RecorderId>,
    /// Part-1 files to rename once the recorder writing them has exited.
    pub(crate) rename_on_exit: HashMap<RecorderId, (StreamerId, PathBuf)>,
    /// The part number in the recorder arguments last sent to the engine for each streamer.
    pub(crate) override_part: HashMap<StreamerId, u32>,
}

/// What the policy layer still has to do after a recorder has exited.
pub(crate) struct PartExit {
    /// A split stopped this recorder, so the exit is not a restart.
    pub(crate) was_retiring: bool,
    /// The streamer and part-1 file that can be renamed now.
    pub(crate) rename: Option<(StreamerId, PathBuf)>,
    /// The next step of a split that was waiting for this exit.
    pub(crate) step: Option<Step>,
}

/// What to do about the recorder of the part that has just been replaced.
#[derive(Debug, PartialEq)]
pub(crate) enum OldPart {
    /// It is still running: stop it.
    Stop,
    /// It has already exited: rename its file now.
    Rename(PathBuf),
    /// It has already exited and there is nothing to rename.
    Gone,
}

/// The part a starting recorder writes, given the live span's record so far, and the record to store when
/// it changes. `continuing` is true when a restarted recording moves on to a new numbered part.
pub(crate) fn next_part(previous: Option<&PartRecord>, span: u64, continuing: bool) -> (u32, Option<PartRecord>) {
    let fresh = |part, pending_one| PartRecord { span, part, file: None, unused: false, pending_one };
    match previous {
        None => (1, Some(fresh(1, None))),
        Some(rec) if rec.unused => (rec.part, Some(PartRecord { unused: false, ..rec.clone() })),
        Some(rec) if continuing => {
            let part = rec.part + 1;
            (part, Some(fresh(part, rec.file.clone().or_else(|| rec.pending_one.clone()))))
        }
        Some(rec) => (rec.part, None),
    }
}

impl PartsState {
    /// Whether the engine has to be sent new recorder arguments to record `part`.
    pub(crate) fn needs_override(&self, id: StreamerId, part: u32) -> bool {
        self.override_part.get(&id).copied().unwrap_or(1) != part
    }

    /// Once the new part is confirmed: notes what has to happen to the recorder of the old one.
    /// `first` is the old file if it was part 1 and so still needs its part name.
    pub(crate) fn end_old_part(&mut self, streamer: StreamerId, old: RecorderId, running: bool, first: Option<PathBuf>) -> OldPart {
        if !running {
            return first.map_or(OldPart::Gone, OldPart::Rename);
        }
        self.retiring.insert(old);
        if let Some(file) = first {
            self.rename_on_exit.insert(old, (streamer, file));
        }
        OldPart::Stop
    }

    pub(crate) fn recorder_exited(&mut self, id: RecorderId, now: Instant) -> PartExit {
        PartExit {
            was_retiring: self.retiring.remove(&id),
            rename: self.rename_on_exit.remove(&id),
            step: self.splitter.on_gone(id, now),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_restart_moves_on_a_part_and_keeps_part_one_to_rename() {
        let (part, stored) = next_part(None, 10, true);
        assert_eq!(part, 1);
        let first = PartRecord { file: Some("a.mp4".into()), ..stored.unwrap() };
        let (part, stored) = next_part(Some(&first), 10, true);
        assert_eq!(part, 2);
        assert_eq!(stored.unwrap().pending_one.as_deref(), Some("a.mp4"));
        assert_eq!(next_part(Some(&first), 10, false), (1, None));
    }

    #[test]
    fn an_unused_part_number_is_used_again() {
        let unused = PartRecord { span: 10, part: 3, file: None, unused: true, pending_one: None };
        let (part, stored) = next_part(Some(&unused), 10, true);
        assert_eq!(part, 3);
        assert!(!stored.unwrap().unused);
    }

    #[test]
    fn override_is_needed_only_when_the_part_changes() {
        let mut parts = PartsState::default();
        assert!(!parts.needs_override(1, 1));
        assert!(parts.needs_override(1, 2));
        parts.override_part.insert(1, 2);
        assert!(!parts.needs_override(1, 2));
    }

    #[test]
    fn running_part_one_is_stopped_then_renamed_on_exit() {
        let mut parts = PartsState::default();
        assert_eq!(parts.end_old_part(1, 7, true, Some(PathBuf::from("a.mp4"))), OldPart::Stop);
        let exit = parts.recorder_exited(7, Instant::now());
        assert!(exit.was_retiring);
        assert_eq!(exit.rename, Some((1, PathBuf::from("a.mp4"))));
    }

    #[test]
    fn exited_part_one_is_renamed_at_once() {
        let mut parts = PartsState::default();
        let file = PathBuf::from("a.mp4");
        assert_eq!(parts.end_old_part(1, 7, false, Some(file.clone())), OldPart::Rename(file));
        assert!(!parts.recorder_exited(7, Instant::now()).was_retiring);
    }
}
