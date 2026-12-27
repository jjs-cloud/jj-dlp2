//! What a check result means for what the policy layer is following.

use super::restarts::Change;
use crate::api::StreamerStatus;

/// What a check result brings to an end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Closed {
    /// A part that was prepared is no longer waiting for its recorder.
    pub(super) pending_part: bool,
    /// Nothing is recording the streamer.
    pub(super) recording: bool,
    /// The live span is over: the streamer is offline and nothing is recording it.
    pub(super) span: bool,
}

pub(super) fn closed_by(status: &StreamerStatus) -> Closed {
    Closed {
        pending_part: status.recording || !status.live,
        recording: !status.recording,
        span: !status.live && !status.recording,
    }
}

/// Whether a live span that has just started is announced. A streamer already live at the first
/// check since launch is announced only when the site asks for that.
pub(super) fn announces_live(started: bool, first_check: bool, notify_on_launch: bool) -> bool {
    started && (!first_check || notify_on_launch)
}

/// What to do about the quick check after a change of the recording flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum QuickStep {
    Cancel,
    Schedule,
    Keep,
}

pub(super) fn quick_step(change: Change) -> QuickStep {
    match change {
        Change::Started | Change::Ended { unexpected: false } => QuickStep::Cancel,
        Change::Ended { unexpected: true } => QuickStep::Schedule,
        Change::None => QuickStep::Keep,
    }
}

/// True when a count has just risen to `threshold`.
pub(super) fn reached(before: u32, after: u32, threshold: u32) -> bool {
    before < threshold && after >= threshold
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(live: bool, recording: bool) -> StreamerStatus {
        StreamerStatus { live, recording, last_checked: None, check_failed: false, quality: None }
    }

    #[test]
    fn the_span_ends_only_once_offline_and_not_recording() {
        assert!(closed_by(&status(false, false)).span);
        assert!(!closed_by(&status(false, true)).span);
        assert!(!closed_by(&status(true, false)).span);
        assert!(!closed_by(&status(true, false)).pending_part);
        assert!(closed_by(&status(true, true)).pending_part);
        assert!(!closed_by(&status(true, true)).recording);
    }

    #[test]
    fn a_stream_found_at_launch_is_announced_only_on_request() {
        assert!(announces_live(true, false, false));
        assert!(!announces_live(true, true, false));
        assert!(announces_live(true, true, true));
        assert!(!announces_live(false, false, true));
    }

    #[test]
    fn only_an_unexpected_end_schedules_a_quick_check() {
        assert_eq!(quick_step(Change::Ended { unexpected: true }), QuickStep::Schedule);
        assert_eq!(quick_step(Change::Ended { unexpected: false }), QuickStep::Cancel);
        assert_eq!(quick_step(Change::Started), QuickStep::Cancel);
        assert_eq!(quick_step(Change::None), QuickStep::Keep);
    }

    #[test]
    fn a_threshold_is_reached_once() {
        assert!(reached(1, 2, 2));
        assert!(!reached(2, 3, 2));
        assert!(!reached(0, 1, 2));
    }
}
