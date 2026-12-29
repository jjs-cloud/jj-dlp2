//! Tracks live spans and each streamer's most recent live sighting, persisted in live.json.

use crate::api::{Settings, SiteId, StreamerId};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Contents of live.json.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct LiveFile {
    /// Unix seconds each current live span started.
    spans: HashMap<StreamerId, u64>,
    /// Unix seconds of each streamer's most recent live sighting.
    last_live: HashMap<StreamerId, u64>,
    /// Unix seconds of the last Twitch GQL lookup attempt.
    gql_checked_at: Option<u64>,
    /// Each streamer's current recording part within its live span.
    parts: HashMap<StreamerId, PartRecord>,
    /// Start of the live span each streamer's quality was upgraded in.
    upgraded: HashMap<StreamerId, u64>,
    /// Streamers paused by "Skip this stream" until their live span ends.
    skips: HashSet<StreamerId>,
}

/// Where a streamer is in its `_partN` numbering during one live span.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartRecord {
    /// Start of the live span this record belongs to.
    pub span: u64,
    /// Number of the current part.
    pub part: u32,
    /// Path of part 1 while it still lacks its `_part1` suffix.
    pub file: Option<String>,
    /// The part's recorder ended without creating a file, so the next start reuses this number.
    #[serde(default)]
    pub unused: bool,
    /// Path of the earlier part 1 file still waiting for its `_part1` suffix until this part is confirmed growing.
    #[serde(default)]
    pub pending_one: Option<String>,
}

#[derive(Default)]
pub struct LiveTracker {
    spans: HashMap<StreamerId, u64>,
    last_live: HashMap<StreamerId, u64>,
    gql_checked_at: Option<u64>,
    parts: HashMap<StreamerId, PartRecord>,
    upgraded: HashMap<StreamerId, u64>,
    skips: HashSet<StreamerId>,
    seen_check: HashMap<StreamerId, u64>,
    check_failed: HashSet<StreamerId>,
    dirty: bool,
    span_changed: bool,
    last_live_changed: bool,
    skips_changed: bool,
}

/// The streamer's site id and its end-after threshold in seconds.
pub fn lookup(settings: &Settings, id: StreamerId) -> Option<(SiteId, u64)> {
    let site_id = settings.streamers.iter().find(|s| s.id == id)?.site_id;
    let site = settings.sites.iter().find(|s| s.id == site_id)?;
    Some((site_id, site.end_after_or_default().saturating_mul(60)))
}

impl LiveTracker {
    /// Loads live.json, dropping unknown streamers and spans already past their end-after window.
    pub fn load(settings: &Settings, now: u64) -> Self {
        let LiveFile { mut spans, mut last_live, gql_checked_at, mut parts, mut upgraded, mut skips } = read();
        spans.retain(|id, _| {
            lookup(settings, *id)
                .is_some_and(|(_, secs)| last_live.get(id).is_some_and(|l| now.saturating_sub(*l) < secs))
        });
        last_live.retain(|id, _| lookup(settings, *id).is_some());
        parts.retain(|id, p| spans.get(id) == Some(&p.span));
        upgraded.retain(|id, span| spans.get(id) == Some(span));
        skips.retain(|id| lookup(settings, *id).is_some());
        Self { spans, last_live, gql_checked_at, parts, upgraded, skips, ..Default::default() }
    }

    /// Keeps only the streamers the predicate accepts.
    pub fn retain(&mut self, mut keep: impl FnMut(StreamerId) -> bool) {
        let (spans, last_live) = (self.spans.len(), self.last_live.len());
        self.spans.retain(|id, _| keep(*id));
        self.last_live.retain(|id, _| keep(*id));
        self.parts.retain(|id, _| keep(*id));
        self.upgraded.retain(|id, _| keep(*id));
        self.check_failed.retain(|id| keep(*id));
        let skips = self.skips.len();
        self.skips.retain(|id| keep(*id));
        if self.skips.len() != skips {
            self.dirty = true;
            self.skips_changed = true;
        }
        if self.spans.len() != spans {
            self.dirty = true;
            self.span_changed = true;
        }
        if self.last_live.len() != last_live {
            self.dirty = true;
            self.last_live_changed = true;
        }
    }

    /// Records whether a streamer's latest check succeeded; failed checks can't prove a stream ended.
    pub fn streamer_checked(&mut self, id: StreamerId, ok: bool) {
        if ok {
            self.check_failed.remove(&id);
        } else {
            self.check_failed.insert(id);
        }
    }

    /// Applies one check's result for a streamer; repeats of the same check are ignored. Returns true when a live span began.
    pub fn status(&mut self, id: StreamerId, checked: u64, live: bool, end_after_secs: u64) -> bool {
        if self.seen_check.insert(id, checked) == Some(checked) {
            return false;
        }
        let mut started = false;
        if live {
            if !self.spans.contains_key(&id) {
                self.spans.insert(id, checked);
                self.dirty = true;
                self.span_changed = true;
                started = true;
            }
            if self.last_live.get(&id).is_none_or(|l| checked > *l) {
                self.last_live.insert(id, checked);
                self.dirty = true;
                self.last_live_changed = true;
            }
        } else if !self.check_failed.contains(&id) && self.spans.contains_key(&id) {
            let last = self.last_live.get(&id).copied().unwrap_or(0);
            if checked.saturating_sub(last) >= end_after_secs {
                self.spans.remove(&id);
                self.parts.remove(&id);
                self.upgraded.remove(&id);
                self.dirty = true;
                self.span_changed = true;
            }
        }
        started
    }

    /// Records a live sighting at `at` unless a later one is already stored.
    pub fn stamp_live(&mut self, id: StreamerId, at: u64) {
        if self.last_live.get(&id).is_none_or(|l| at > *l) {
            self.last_live.insert(id, at);
            self.dirty = true;
            self.last_live_changed = true;
        }
    }

    /// Adds last-live times for streamers that have none; returns how many were added.
    pub fn backfill(&mut self, found: HashMap<StreamerId, u64>) -> usize {
        let mut added = 0;
        for (id, at) in found {
            if let std::collections::hash_map::Entry::Vacant(e) = self.last_live.entry(id) {
                e.insert(at);
                added += 1;
            }
        }
        if added > 0 {
            self.dirty = true;
            self.last_live_changed = true;
        }
        added
    }

    /// Ends the streamer's live span now, whatever the last check said.
    pub fn end_span(&mut self, id: StreamerId) {
        if self.spans.remove(&id).is_some() {
            self.parts.remove(&id);
            self.upgraded.remove(&id);
            self.dirty = true;
            self.span_changed = true;
        }
    }

    /// Unix seconds of the streamer's most recent live sighting.
    pub fn last_live_at(&self, id: StreamerId) -> Option<u64> {
        self.last_live.get(&id).copied()
    }

    /// Marks the streamer as skipping its current stream.
    pub fn skip(&mut self, id: StreamerId) {
        if self.skips.insert(id) {
            self.dirty = true;
            self.skips_changed = true;
        }
    }

    /// Clears the streamer's skip; returns true when it was skipping.
    pub fn unskip(&mut self, id: StreamerId) -> bool {
        let was = self.skips.remove(&id);
        if was {
            self.dirty = true;
            self.skips_changed = true;
        }
        was
    }

    /// True when the streamer is skipping its current stream.
    pub fn skipping(&self, id: StreamerId) -> bool {
        self.skips.contains(&id)
    }

    /// Every streamer that is skipping its current stream.
    pub fn skips(&self) -> HashSet<StreamerId> {
        self.skips.clone()
    }

    /// True once after any change to which streamers are skipping.
    pub fn take_skips_changed(&mut self) -> bool {
        std::mem::take(&mut self.skips_changed)
    }

    /// True when the streamer has a stored last-live time.
    pub fn has_last_live(&self, id: StreamerId) -> bool {
        self.last_live.contains_key(&id)
    }

    /// Unix seconds of the last Twitch GQL lookup attempt.
    pub fn gql_checked_at(&self) -> Option<u64> {
        self.gql_checked_at
    }

    /// Records a Twitch GQL lookup attempt.
    pub fn set_gql_checked_at(&mut self, at: u64) {
        self.gql_checked_at = Some(at);
        self.dirty = true;
    }

    /// Streamer id to the time it was first seen live in its current span.
    pub fn live_since(&self) -> HashMap<StreamerId, u64> {
        self.spans.clone()
    }

    /// The time the streamer was first seen live in its current span, if it has one.
    pub fn span_start(&self, id: StreamerId) -> Option<u64> {
        self.spans.get(&id).copied()
    }

    /// The streamer's part record for its current live span.
    pub fn part(&self, id: StreamerId) -> Option<&PartRecord> {
        self.parts.get(&id).filter(|p| self.spans.get(&id) == Some(&p.span))
    }

    /// Stores the streamer's part record.
    pub fn set_part(&mut self, id: StreamerId, record: PartRecord) {
        if self.parts.get(&id) != Some(&record) {
            self.parts.insert(id, record);
            self.dirty = true;
        }
    }

    /// True when the streamer's current live span has already had its quality upgrade.
    pub fn upgraded(&self, id: StreamerId) -> bool {
        self.spans.get(&id).is_some_and(|span| self.upgraded.get(&id) == Some(span))
    }

    /// Marks the streamer's current live span as upgraded.
    pub fn mark_upgraded(&mut self, id: StreamerId) {
        if let Some(span) = self.spans.get(&id).copied() {
            self.upgraded.insert(id, span);
            self.dirty = true;
        }
    }

    /// Streamer id to the time it was most recently seen live.
    pub fn last_live(&self) -> HashMap<StreamerId, u64> {
        self.last_live.clone()
    }

    /// True once after any change that needs writing to live.json.
    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    /// True once after any change to which streamers have a live span.
    pub fn take_span_changed(&mut self) -> bool {
        std::mem::take(&mut self.span_changed)
    }

    /// True once after any change to the last-live times.
    pub fn take_last_live_changed(&mut self) -> bool {
        std::mem::take(&mut self.last_live_changed)
    }

    /// Queues live.json for the background writer.
    pub fn save(&self) -> std::io::Result<()> {
        let file = LiveFile {
            spans: self.spans.clone(),
            last_live: self.last_live.clone(),
            gql_checked_at: self.gql_checked_at,
            parts: self.parts.clone(),
            upgraded: self.upgraded.clone(),
            skips: self.skips.clone(),
        };
        crate::persist::save_json(path(), file, true);
        Ok(())
    }
}

fn path() -> std::path::PathBuf {
    crate::settings::config_dir().join("live.json")
}

/// Reads live.json, returning defaults when it is missing or invalid.
fn read() -> LiveFile {
    std::fs::read_to_string(path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const END: u64 = 1800;

    #[test]
    fn first_live_sighting_starts_the_span() {
        let mut t = LiveTracker::default();
        t.status(1, 100, true, END);
        t.status(1, 160, true, END);
        assert_eq!(t.live_since().get(&1), Some(&100));
        assert_eq!(t.last_live().get(&1), Some(&160));
    }

    #[test]
    fn stamping_a_live_sighting_keeps_the_span_open_for_the_end_after_window() {
        let mut t = LiveTracker::default();
        t.status(1, 100, true, END);
        t.stamp_live(1, 1000);
        t.status(1, 1100, false, END);
        assert_eq!(t.live_since().get(&1), Some(&100));
        t.stamp_live(1, 500);
        assert_eq!(t.last_live().get(&1), Some(&1000));
    }

    #[test]
    fn repeated_check_is_ignored() {
        let mut t = LiveTracker::default();
        t.status(1, 100, true, END);
        t.status(1, 100, false, END);
        assert_eq!(t.live_since().get(&1), Some(&100));
    }

    #[test]
    fn short_offline_gap_keeps_the_span() {
        let mut t = LiveTracker::default();
        t.status(1, 100, true, END);
        t.status(1, 160, false, END);
        t.status(1, 220, true, END);
        assert_eq!(t.live_since().get(&1), Some(&100));
    }

    #[test]
    fn long_offline_gap_ends_the_span() {
        let mut t = LiveTracker::default();
        t.status(1, 100, true, END);
        t.status(1, 160, false, END);
        t.status(1, 100 + END, false, END);
        assert!(t.live_since().is_empty());
        t.status(1, 100 + END + 60, true, END);
        assert_eq!(t.live_since().get(&1), Some(&(100 + END + 60)));
    }

    #[test]
    fn failed_check_only_blocks_its_own_streamer() {
        let mut t = LiveTracker::default();
        t.status(1, 100, true, END);
        t.status(2, 100, true, END);
        t.streamer_checked(1, false);
        t.streamer_checked(2, true);
        t.status(1, 100 + END + 600, false, END);
        t.status(2, 100 + END + 600, false, END);
        assert!(t.live_since().contains_key(&1));
        assert!(!t.live_since().contains_key(&2));
    }

    #[test]
    fn failed_check_cannot_end_the_span() {
        let mut t = LiveTracker::default();
        t.status(1, 100, true, END);
        t.streamer_checked(1, false);
        t.status(1, 100 + END + 600, false, END);
        assert_eq!(t.live_since().get(&1), Some(&100));
    }

    #[test]
    fn last_live_outlives_the_span() {
        let mut t = LiveTracker::default();
        t.status(1, 100, true, END);
        t.status(1, 160, true, END);
        t.status(1, 160 + END, false, END);
        assert!(t.live_since().is_empty());
        assert_eq!(t.last_live().get(&1), Some(&160));
    }

    #[test]
    fn backfill_only_fills_missing_entries() {
        let mut t = LiveTracker::default();
        t.status(1, 500, true, END);
        t.take_dirty();
        t.take_last_live_changed();
        let added = t.backfill(HashMap::from([(1, 100), (2, 200)]));
        assert_eq!(added, 1);
        assert_eq!(t.last_live().get(&1), Some(&500));
        assert_eq!(t.last_live().get(&2), Some(&200));
        assert!(t.take_dirty() && t.take_last_live_changed());
        assert_eq!(t.backfill(HashMap::from([(2, 300)])), 0);
        assert!(!t.take_dirty());
    }

    #[test]
    fn live_sighting_overrides_a_backfilled_time() {
        let mut t = LiveTracker::default();
        t.backfill(HashMap::from([(1, 100)]));
        t.status(1, 500, true, END);
        assert_eq!(t.last_live().get(&1), Some(&500));
    }

    #[test]
    fn gql_attempt_is_stored_and_marks_dirty() {
        let mut t = LiveTracker::default();
        assert_eq!(t.gql_checked_at(), None);
        t.set_gql_checked_at(42);
        assert_eq!(t.gql_checked_at(), Some(42));
        assert!(t.take_dirty());
    }

    #[test]
    fn part_record_lives_and_dies_with_its_span() {
        let mut t = LiveTracker::default();
        t.status(1, 100, true, END);
        t.set_part(1, PartRecord { span: 100, part: 2, file: None, unused: false, pending_one: None });
        assert_eq!(t.part(1).map(|p| p.part), Some(2));
        t.status(1, 160, false, END);
        t.status(1, 100 + END, false, END);
        assert!(t.part(1).is_none());
    }

    #[test]
    fn part_record_from_an_older_span_is_ignored() {
        let mut t = LiveTracker::default();
        t.status(1, 500, true, END);
        t.set_part(1, PartRecord { span: 100, part: 3, file: None, unused: false, pending_one: None });
        assert!(t.part(1).is_none());
    }

    #[test]
    fn upgrade_flag_lasts_for_one_span() {
        let mut t = LiveTracker::default();
        t.mark_upgraded(1);
        assert!(!t.upgraded(1));
        t.status(1, 100, true, END);
        t.take_dirty();
        t.mark_upgraded(1);
        assert!(t.upgraded(1) && t.take_dirty());
        t.status(1, 160, false, END);
        t.status(1, 100 + END, false, END);
        t.status(1, 100 + END + 60, true, END);
        assert!(!t.upgraded(1));
    }

    #[test]
    fn live_file_without_the_upgrade_map_loads() {
        let file: LiveFile = serde_json::from_str(r#"{"spans":{"1":100}}"#).unwrap();
        assert!(file.upgraded.is_empty());
        assert_eq!(file.spans.get(&1), Some(&100));
    }

    #[test]
    fn live_file_without_skips_loads() {
        let file: LiveFile = serde_json::from_str(r#"{"spans":{"1":100}}"#).unwrap();
        assert!(file.skips.is_empty());
    }

    #[test]
    fn end_span_drops_the_span_and_flags_the_change() {
        let mut t = LiveTracker::default();
        t.status(1, 100, true, 600);
        t.take_dirty();
        t.take_span_changed();
        t.end_span(1);
        assert!(t.span_start(1).is_none() && t.take_dirty() && t.take_span_changed());
        assert_eq!(t.last_live_at(1), Some(100));
        t.end_span(1);
        assert!(!t.take_dirty());
    }

    #[test]
    fn skip_and_unskip_flag_changes() {
        let mut t = LiveTracker::default();
        t.skip(1);
        assert!(t.skipping(1) && t.take_skips_changed() && t.take_dirty());
        t.skip(1);
        assert!(!t.take_skips_changed());
        assert!(t.unskip(1) && !t.skipping(1) && t.take_skips_changed());
        assert!(!t.unskip(1) && !t.take_skips_changed());
    }

    #[test]
    fn retain_drops_streamers_and_flags_changes() {
        let mut t = LiveTracker::default();
        t.status(1, 100, true, END);
        t.status(2, 100, true, END);
        t.take_dirty();
        t.take_span_changed();
        t.take_last_live_changed();
        t.retain(|id| id == 1);
        assert_eq!(t.live_since().len(), 1);
        assert_eq!(t.last_live().len(), 1);
        assert!(t.take_dirty() && t.take_span_changed() && t.take_last_live_changed());
    }
}
