//! Which streamers may record at one moment, given their priority order and the recording limit, and what
//! that means for each recording. Pure: nothing here starts, stops or saves anything.

use super::decision::{self, Decision};
use super::notify::NotRecordingReason;
use super::priority;
use crate::api::{Settings, Streamer, StreamerId, StreamerStatus};
use std::collections::{HashMap, HashSet};

/// What the recording decisions are made from.
pub(crate) struct Admission<'a, F> {
    pub(crate) settings: &'a Settings,
    pub(crate) statuses: &'a HashMap<StreamerId, StreamerStatus>,
    /// When a streamer's current live span started, while it has one.
    pub(crate) live_since: F,
    pub(crate) now: u64,
}

impl<F: Fn(StreamerId) -> Option<u64>> Admission<'_, F> {
    /// The decision for a streamer on its own, before priority and the limit.
    fn alone(&self, streamer: &Streamer) -> Decision {
        decision::decide(streamer, (self.live_since)(streamer.id), self.now)
    }

    fn recording(&self, id: StreamerId) -> bool {
        self.statuses.get(&id).is_some_and(|s| s.recording)
    }

    /// Streamers that want a recording slot: enabled ones recording now, or live and past any intro delay.
    pub(crate) fn wanting(&self) -> HashSet<StreamerId> {
        let wants = |s: &&Streamer| {
            let st = self.statuses.get(&s.id).copied().unwrap_or_default();
            s.enabled && (st.recording || (st.live && self.alone(s) == Decision::Record))
        };
        self.settings.streamers.iter().filter(wants).map(|s| s.id).collect()
    }

    /// The streamers among `wanting` that the priority order and recording limit allow to record.
    pub(crate) fn admitted(&self, wanting: &HashSet<StreamerId>) -> HashSet<StreamerId> {
        let order: Vec<priority::Ranked> = self.settings.streamers.iter().map(|s| (s.id, s.options.always_record)).collect();
        priority::admitted(&order, wanting, self.settings.max_recordings)
    }

    /// Names of the streamers recording now that the priority order no longer lets record, other than `id`.
    pub(crate) fn evicted_by(&self, id: StreamerId) -> Vec<String> {
        let wanting = self.wanting();
        let admitted = self.admitted(&wanting);
        let out = |s: &&Streamer| s.id != id && wanting.contains(&s.id) && !admitted.contains(&s.id) && self.recording(s.id);
        self.settings.streamers.iter().filter(out).map(|s| s.name.clone()).collect()
    }

    /// The recording decision for a streamer.
    pub(crate) fn decision_for(&self, streamer: &Streamer) -> Decision {
        let base = self.alone(streamer);
        let wanting = self.wanting();
        if base != Decision::Record || !wanting.contains(&streamer.id) || self.admitted(&wanting).contains(&streamer.id) {
            return base;
        }
        Decision::NotRecording(NotRecordingReason::LowerPriority)
    }
}

/// What a decision asks of a streamer's recording.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    Start,
    Stop(NotRecordingReason),
    Leave,
}

pub(crate) fn action(decision: Decision, status: StreamerStatus) -> Action {
    match decision {
        Decision::Record if status.live && !status.recording => Action::Start,
        Decision::NotRecording(reason) if status.recording && !reason.only_delays_start() => Action::Stop(reason),
        _ => Action::Leave,
    }
}

/// True when a live stream is being held back for a reason that will clear, so its recording notice is owed.
pub(crate) fn holds_back(decision: Decision, status: StreamerStatus) -> bool {
    let delayed = matches!(decision, Decision::NotRecording(reason) if reason.defers_notice());
    status.live && !status.recording && delayed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn streamer(id: StreamerId) -> Streamer {
        Streamer {
            id,
            site_id: 1,
            name: format!("s{id}"),
            url: "u".into(),
            enabled: true,
            options: Default::default(),
            schedule_runs: Default::default(),
        }
    }

    fn settings(max: u32) -> Settings {
        let mut s = crate::settings::default_settings();
        s.streamers = vec![streamer(1), streamer(2)];
        s.max_recordings = Some(max);
        s
    }

    fn status(live: bool, recording: bool) -> StreamerStatus {
        StreamerStatus { live, recording, ..Default::default() }
    }

    #[test]
    fn the_limit_holds_back_the_lower_priority_stream() {
        let settings = settings(1);
        let statuses = HashMap::from([(1, status(true, false)), (2, status(true, true))]);
        let a = Admission { settings: &settings, statuses: &statuses, live_since: |_| Some(0), now: 100 };
        assert_eq!(a.decision_for(&settings.streamers[0]), Decision::Record);
        assert_eq!(a.decision_for(&settings.streamers[1]), Decision::NotRecording(NotRecordingReason::LowerPriority));
        assert_eq!(a.evicted_by(1), vec!["s2".to_string()]);
    }

    #[test]
    fn a_running_recording_survives_a_reason_that_only_delays_the_start() {
        let held = Decision::NotRecording(NotRecordingReason::IntroDelay);
        assert_eq!(action(held, status(true, true)), Action::Leave);
        assert!(holds_back(held, status(true, false)));
        assert_eq!(action(Decision::Record, status(true, false)), Action::Start);
        assert_eq!(
            action(Decision::NotRecording(NotRecordingReason::Disabled), status(true, true)),
            Action::Stop(NotRecordingReason::Disabled)
        );
    }
}
