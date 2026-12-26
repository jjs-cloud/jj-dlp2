//! The warning chips on streamers' rows: restarts, output warnings and stalls.

use super::{warnings, Instant, PolicyEvent, RestartTracker, StallState, StreamerId, WarnTracker, WarningChip};

#[derive(Default)]
pub(super) struct Chips {
    pub(super) restarts: RestartTracker,
    pub(super) warnings: WarnTracker,
    pub(super) stall: StallState,
}

impl Chips {
    /// The restart counts to send, when they changed since the last call.
    pub(super) fn restarts_change(&mut self) -> Option<PolicyEvent> {
        self.restarts.take_dirty().then(|| self.restarts_event())
    }

    /// The warning counts to send, when they changed since the last call.
    pub(super) fn warnings_change(&mut self) -> Option<PolicyEvent> {
        self.warnings.take_dirty().then(|| self.warnings_event())
    }

    /// The stall counts to send, when they changed since the last call.
    pub(super) fn stalls_change(&mut self) -> Option<PolicyEvent> {
        self.stall.chips.take_dirty().then(|| self.stalls_event())
    }

    /// Everything that changed since the last call, to send in this order.
    pub(super) fn changes(&mut self) -> impl Iterator<Item = PolicyEvent> + use<> {
        [self.restarts_change(), self.warnings_change(), self.stalls_change()].into_iter().flatten()
    }

    /// Every chip as it stands, for a front end that just connected.
    pub(super) fn events(&self) -> [PolicyEvent; 3] {
        [self.restarts_event(), self.warnings_event(), self.stalls_event()]
    }

    fn restarts_event(&self) -> PolicyEvent {
        PolicyEvent::Restarts(self.restarts.counts())
    }

    fn warnings_event(&self) -> PolicyEvent {
        PolicyEvent::Warnings(self.warnings.chip_counts())
    }

    fn stalls_event(&self) -> PolicyEvent {
        PolicyEvent::Stalls(self.stall.chips.counts())
    }

    /// Hides chips older than the auto-clear time `minutes` gives for their streamer.
    pub(super) fn expire(&mut self, now: Instant, minutes: impl Fn(StreamerId) -> u64) {
        self.restarts.expire(now, &minutes);
        self.warnings.expire(now, &minutes);
        self.stall.chips.expire(now, &minutes);
    }

    /// Hides every chip.
    pub(super) fn clear(&mut self) {
        self.restarts.clear();
        self.warnings.clear();
        self.stall.chips.clear();
    }

    /// Hides one chip on one streamer's row.
    pub(super) fn dismiss(&mut self, id: StreamerId, chip: WarningChip) {
        match chip {
            WarningChip::Restarted => self.restarts.clear_one(id),
            WarningChip::Interrupt => self.warnings.clear_kind(id, warnings::WarnKind::Interrupt),
            WarningChip::Error => self.warnings.clear_kind(id, warnings::WarnKind::Error),
            WarningChip::Stalled => self.stall.chips.clear_one(id),
        }
    }

    /// Forgets streamers and sites that no longer exist.
    pub(super) fn retain(&mut self, streamer: impl Fn(StreamerId) -> bool, site: impl Fn(u64) -> bool) {
        self.restarts.retain(&streamer);
        self.warnings.retain(&streamer, &site);
        self.stall.chips.retain(&streamer);
        self.stall.restarts.retain(&streamer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_tracker_has_nothing_to_send_but_answers_a_snapshot() {
        let mut chips = Chips::default();
        assert_eq!(chips.changes().count(), 0);
        let [restarts, warnings, stalls] = chips.events();
        assert!(matches!(restarts, PolicyEvent::Restarts(m) if m.is_empty()));
        assert!(matches!(warnings, PolicyEvent::Warnings(m) if m.is_empty()));
        assert!(matches!(stalls, PolicyEvent::Stalls(m) if m.is_empty()));
    }
}
