//! Per-streamer INTERRUPT and ERROR counts, matched against recorder output lines.

use crate::api::{Matches, Site, StreamerId, WarnKind};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::time::{Duration, Instant};

/// A streamer's warning counts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Warnings {
    pub interrupts: u32,
    pub errors: u32,
}

/// Log line shown the first time a kind is flagged in a live span.
pub fn log_text(kind: WarnKind) -> &'static str {
    match kind {
        WarnKind::Interrupt => "recorder output matched an interrupt pattern",
        WarnKind::Error => "recorder output matched an error pattern",
    }
}

/// One kind's matches in a report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub kind: WarnKind,
    pub pattern: String,
    /// Seconds into the recorder's run of the first match reported.
    pub secs: u64,
    /// First of its kind in the live span, so worth a log line.
    pub fresh: bool,
}

/// Seconds into one recorder's run at which each kind matched.
#[derive(Debug, Default)]
pub struct HitTimes {
    pub streamer: StreamerId,
    pub interrupts: BTreeSet<u64>,
    pub errors: BTreeSet<u64>,
}

const MAX_LISTED: usize = 20;
const THIN_MINUTES: [u64; 2] = [5, 30];

/// Keeps the first of `secs` and each later one at least `gap` seconds after the last kept.
fn thin(secs: &[u64], gap: u64) -> Vec<u64> {
    let mut out: Vec<u64> = Vec::new();
    for &s in secs {
        if out.last().is_none_or(|&last| s - last >= gap) {
            out.push(s);
        }
    }
    out
}

fn hms(secs: u64) -> String {
    format!("{:02}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
}

/// Lists match times as `HH:MM:SS`, thinned to 5 then 30 minute gaps and capped at 20 when there are too many.
pub fn summarize(times: &BTreeSet<u64>) -> String {
    let all: Vec<u64> = times.iter().copied().collect();
    let join = |v: &[u64]| v.iter().map(|&s| hms(s)).collect::<Vec<_>>().join(", ");
    if all.len() <= MAX_LISTED {
        return join(&all);
    }
    let total = all.len();
    let mut shown = all;
    let mut note = String::new();
    for minutes in THIN_MINUTES {
        shown = thin(&shown, minutes * 60);
        note = format!("1 per {minutes} min");
        if shown.len() <= MAX_LISTED {
            return format!("{} ({total} total, {note})", join(&shown));
        }
    }
    shown.truncate(MAX_LISTED);
    format!("{} ({total} total, {note}, first {MAX_LISTED} shown)", join(&shown))
}

/// One kind's count for a streamer; the count outlives the chip being hidden.
struct Tally {
    span: Option<u64>,
    count: u32,
    /// False once the chip is dismissed or timed out.
    shown: bool,
}

#[derive(Default)]
pub struct WarnTracker {
    counts: HashMap<(StreamerId, WarnKind), Tally>,
    /// Kinds already logged in each streamer's current live span.
    logged: HashSet<(StreamerId, WarnKind)>,
    /// When each counted kind last matched, for auto-clearing.
    last_hit: HashMap<(StreamerId, WarnKind), Instant>,
    dirty: bool,
}

impl WarnTracker {
    /// Counts the kinds whose warning is on; returns every kind in the report.
    /// A count starts over when its kind matches again in a new live `span`.
    pub fn on_matches(&mut self, id: StreamerId, span: Option<u64>, site: &Site, matches: &Matches) -> Vec<Hit> {
        let kinds = [
            (WarnKind::Interrupt, &matches.interrupts, site.warnings.warn_interrupts),
            (WarnKind::Error, &matches.errors, site.warnings.warn_errors),
        ];
        let mut found = Vec::new();
        for (kind, matched, counted) in kinds.into_iter().filter(|(_, m, _)| m.count > 0) {
            if counted {
                let tally = self.counts.entry((id, kind)).or_insert(Tally { span, count: 0, shown: false });
                if tally.span != span {
                    tally.span = span;
                    tally.count = 0;
                }
                tally.count = tally.count.saturating_add(matched.count);
                tally.shown = true;
                self.last_hit.insert((id, kind), Instant::now());
                self.dirty = true;
            }
            let fresh = self.logged.insert((id, kind));
            let secs = matched.at_secs.first().copied().unwrap_or_default();
            found.push(Hit { kind, pattern: matched.pattern.clone(), secs, fresh });
        }
        found
    }

    /// Lets each kind be logged again for the streamer; called when its live span ends.
    pub fn end_span(&mut self, id: StreamerId) {
        self.logged.retain(|(sid, _)| *sid != id);
    }

    /// Hides every chip, keeping the counts.
    pub fn clear(&mut self) {
        for t in self.counts.values_mut().filter(|t| t.shown) {
            t.shown = false;
            self.dirty = true;
        }
        self.last_hit.clear();
    }

    /// Hides counts whose latest match is older than the streamer's auto-clear minutes, keeping them; 0 never clears.
    pub fn expire(&mut self, now: Instant, clear_minutes: impl Fn(StreamerId) -> u64) {
        let due: Vec<(StreamerId, WarnKind)> = self
            .last_hit
            .iter()
            .filter(|((id, _), at)| {
                let minutes = clear_minutes(*id);
                minutes > 0 && now.duration_since(**at) >= Duration::from_secs(minutes * 60)
            })
            .map(|(key, _)| *key)
            .collect();
        for (id, kind) in due {
            self.clear_kind(id, kind);
        }
    }

    /// Hides one kind's chip for the streamer, keeping its count.
    pub fn clear_kind(&mut self, id: StreamerId, kind: WarnKind) {
        self.last_hit.remove(&(id, kind));
        if let Some(t) = self.counts.get_mut(&(id, kind)).filter(|t| t.shown) {
            t.shown = false;
            self.dirty = true;
        }
    }

    /// Keeps only the streamers the predicate accepts.
    pub fn retain(&mut self, mut keep_streamer: impl FnMut(StreamerId) -> bool) {
        let shown = self.counts.values().filter(|t| t.shown).count();
        self.counts.retain(|(id, _), _| keep_streamer(*id));
        self.logged.retain(|(id, _)| keep_streamer(*id));
        self.last_hit.retain(|(id, _), _| keep_streamer(*id));
        if self.counts.values().filter(|t| t.shown).count() != shown {
            self.dirty = true;
        }
    }

    /// Streamer id to the counts of its showing chips, leaving out streamers with none.
    pub fn counts(&self) -> HashMap<StreamerId, Warnings> {
        let mut out: HashMap<StreamerId, Warnings> = HashMap::new();
        for ((id, kind), t) in self.counts.iter().filter(|(_, t)| t.shown) {
            let w = out.entry(*id).or_default();
            match kind {
                WarnKind::Interrupt => w.interrupts = t.count,
                WarnKind::Error => w.errors = t.count,
            }
        }
        out
    }

    /// Like `counts`, but drops Error when Interrupt also fired in the same live span, even if its chip was dismissed.
    pub fn chip_counts(&self) -> HashMap<StreamerId, Warnings> {
        let mut out = self.counts();
        for (id, w) in out.iter_mut() {
            if let (Some(i), Some(e)) = (self.counts.get(&(*id, WarnKind::Interrupt)), self.counts.get(&(*id, WarnKind::Error))) {
                if i.span == e.span {
                    w.errors = 0;
                }
            }
        }
        out.retain(|_, w| w.interrupts > 0 || w.errors > 0);
        out
    }

    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Matcher;

    /// Matches one line as the engine does, then counts it.
    fn on_line(t: &mut WarnTracker, id: StreamerId, span: Option<u64>, site: &Site, line: &str) -> Vec<Hit> {
        let mut matches = Matches::default();
        for (kind, pattern) in Matcher::of(site).matches(line) {
            matches.add(kind, pattern, 0);
        }
        t.on_matches(id, span, site, &matches)
    }
    use crate::sites::{new_site, Preset};

    fn twitch() -> Site {
        new_site(Preset::Twitch).with_id(1)
    }

    /// The matches that were new to their live span, as kind and pattern.
    fn fresh(hits: Vec<Hit>) -> Vec<(WarnKind, String)> {
        hits.into_iter().filter(|h| h.fresh).map(|h| (h.kind, h.pattern)).collect()
    }

    const PACKET: &str = "[mpegts @ 000002b60c2f6b80] Packet corrupt (stream = 1, dts = 835343848).";
    const DISCONT: &str = "[aist#0:0/aac @ 000002b60c3045c0] timestamp discontinuity (stream id=0): 24000001";
    const AD_TAG: &str = "[in#0/hls @ 0x1] Skip ('#EXT-X-DISCONTINUITY')";
    const SEGMENT: &str = "[https @ 0x2] Opening 'https://x.hls.ttvnw.net/v1/segment/abc.ts' for reading";

    fn times(v: impl IntoIterator<Item = u64>) -> BTreeSet<u64> {
        v.into_iter().collect()
    }

    /// How many times a summary lists, leaving out the note after them (which has commas of its own).
    fn listed(summary: &str) -> usize {
        summary.split(" (").next().map_or(0, |times| times.split(", ").count())
    }

    #[test]
    fn summary_lists_up_to_twenty_times_in_full() {
        assert_eq!(summarize(&times([872, 70])), "00:01:10, 00:14:32");
        let twenty = summarize(&times((0..20).map(|i| i * 10)));
        assert_eq!(twenty.split(", ").count(), 20);
        assert!(!twenty.contains('('));
    }

    #[test]
    fn summary_thins_to_five_then_thirty_minute_gaps() {
        let by_minute = summarize(&times((1..=25).map(|i| i * 60)));
        assert_eq!(by_minute, "00:01:00, 00:06:00, 00:11:00, 00:16:00, 00:21:00 (25 total, 1 per 5 min)");
        let by_five = summarize(&times((0..100).map(|i| i * 300)));
        assert!(by_five.ends_with("(100 total, 1 per 30 min)"));
        assert_eq!(listed(&by_five), 17);
    }

    #[test]
    fn summary_caps_at_twenty_when_still_too_many() {
        let capped = summarize(&times((0..30).map(|i| i * 1800)));
        assert!(capped.ends_with("(30 total, 1 per 30 min, first 20 shown)"));
        assert_eq!(listed(&capped), 20);
        assert!(capped.starts_with("00:00:00, 00:30:00"));
    }

    #[test]
    fn counts_matches_per_kind_ignoring_case() {
        let (mut t, site) = (WarnTracker::default(), twitch());
        on_line(&mut t, 1, None, &site, PACKET);
        on_line(&mut t, 1, None, &site, DISCONT);
        on_line(&mut t, 1, None, &site, AD_TAG);
        on_line(&mut t, 1, None, &site, SEGMENT);
        on_line(&mut t, 2, None, &site, &PACKET.to_uppercase());
        assert_eq!(t.counts().get(&1), Some(&Warnings { interrupts: 1, errors: 2 }));
        assert_eq!(t.counts().get(&2), Some(&Warnings { interrupts: 0, errors: 1 }));
        assert!(t.take_dirty() && !t.take_dirty());
    }

    #[test]
    fn clear_kind_resets_only_that_kind() {
        let (mut t, site) = (WarnTracker::default(), twitch());
        on_line(&mut t, 1, None, &site, "Packet corrupt in /ad/ segment");
        t.take_dirty();
        t.clear_kind(1, WarnKind::Error);
        assert_eq!(t.counts().get(&1), Some(&Warnings { interrupts: 1, errors: 0 }));
        assert!(t.take_dirty());
        t.clear_kind(1, WarnKind::Interrupt);
        assert!(t.counts().is_empty());
    }

    #[test]
    fn hidden_counts_continue_in_the_same_span_and_start_over_in_a_new_one() {
        let (mut t, site) = (WarnTracker::default(), twitch());
        on_line(&mut t, 1, Some(100), &site, PACKET);
        on_line(&mut t, 1, Some(100), &site, PACKET);
        on_line(&mut t, 1, Some(100), &site, AD_TAG);
        t.clear_kind(1, WarnKind::Error);
        assert_eq!(t.counts().get(&1), Some(&Warnings { interrupts: 1, errors: 0 }));
        on_line(&mut t, 1, Some(100), &site, PACKET);
        assert_eq!(t.counts().get(&1), Some(&Warnings { interrupts: 1, errors: 3 }));
        t.clear();
        assert!(t.counts().is_empty());
        on_line(&mut t, 1, Some(200), &site, PACKET);
        assert_eq!(t.counts().get(&1), Some(&Warnings { interrupts: 0, errors: 1 }));
        on_line(&mut t, 1, Some(200), &site, AD_TAG);
        assert_eq!(t.counts().get(&1), Some(&Warnings { interrupts: 1, errors: 1 }));
    }

    #[test]
    fn error_stays_hidden_after_its_interrupt_is_dismissed_in_the_same_span() {
        let (mut t, site) = (WarnTracker::default(), twitch());
        on_line(&mut t, 1, Some(100), &site, PACKET);
        on_line(&mut t, 1, Some(100), &site, AD_TAG);
        assert_eq!(t.chip_counts().get(&1), Some(&Warnings { interrupts: 1, errors: 0 }));
        t.clear_kind(1, WarnKind::Interrupt);
        assert!(t.chip_counts().is_empty());
        on_line(&mut t, 1, Some(200), &site, PACKET);
        assert_eq!(t.chip_counts().get(&1), Some(&Warnings { interrupts: 0, errors: 1 }));
    }

    #[test]
    fn expiring_hides_a_count_without_resetting_it() {
        let (mut t, site) = (WarnTracker::default(), twitch());
        on_line(&mut t, 1, Some(100), &site, PACKET);
        t.expire(Instant::now() + Duration::from_secs(61 * 60), |_| 60);
        assert!(t.counts().is_empty());
        on_line(&mut t, 1, Some(100), &site, PACKET);
        assert_eq!(t.counts().get(&1), Some(&Warnings { interrupts: 0, errors: 2 }));
    }

    #[test]
    fn a_line_matching_both_kinds_counts_both() {
        let (mut t, site) = (WarnTracker::default(), twitch());
        on_line(&mut t, 1, None, &site, "Packet corrupt in /ad/ segment");
        assert_eq!(t.counts().get(&1), Some(&Warnings { interrupts: 1, errors: 1 }));
    }

    #[test]
    fn blank_patterns_turn_a_kind_off() {
        let (mut t, mut site) = (WarnTracker::default(), twitch());
        site.warnings.interrupt_patterns.clear();
        on_line(&mut t, 1, None, &site, AD_TAG);
        assert!(t.counts().is_empty());
        site.warnings.error_patterns.clear();
        on_line(&mut t, 1, None, &site, PACKET);
        assert!(t.counts().is_empty() && !t.take_dirty());
    }

    #[test]
    fn warn_toggles_turn_a_kind_off() {
        let (mut t, mut site) = (WarnTracker::default(), twitch());
        site.warnings.warn_interrupts = false;
        on_line(&mut t, 1, None, &site, AD_TAG);
        assert!(t.counts().is_empty());
        site.warnings.warn_errors = false;
        on_line(&mut t, 1, None, &site, PACKET);
        assert!(t.counts().is_empty() && !t.take_dirty());
    }

    #[test]
    fn notify_alone_matches_without_counting() {
        let (mut t, mut site) = (WarnTracker::default(), twitch());
        site.warnings.warn_errors = false;
        site.alerts.notify_errors = true;
        let hits = on_line(&mut t, 1, None, &site, PACKET);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].kind, WarnKind::Error);
        assert!(t.counts().is_empty() && !t.take_dirty());
    }

    #[test]
    fn edited_patterns_apply_to_the_next_line() {
        let (mut t, mut site) = (WarnTracker::default(), twitch());
        on_line(&mut t, 1, None, &site, "custom marker");
        assert!(t.counts().is_empty());
        site.warnings.error_patterns = "Custom Marker".into();
        on_line(&mut t, 1, None, &site, "custom marker");
        assert_eq!(t.counts().get(&1), Some(&Warnings { interrupts: 0, errors: 1 }));
    }

    #[test]
    fn each_kind_is_logged_once_per_live_span() {
        let (mut t, site) = (WarnTracker::default(), twitch());
        assert_eq!(fresh(on_line(&mut t, 1, None, &site, PACKET)), [(WarnKind::Error, "packet corrupt".to_string())]);
        assert!(fresh(on_line(&mut t, 1, None, &site, DISCONT)).is_empty());
        assert_eq!(fresh(on_line(&mut t, 1, None, &site, AD_TAG)), [(WarnKind::Interrupt, "ext-x-discontinuity".to_string())]);
        assert_eq!(fresh(on_line(&mut t, 2, None, &site, PACKET)), [(WarnKind::Error, "packet corrupt".to_string())]);
        t.end_span(1);
        assert_eq!(fresh(on_line(&mut t, 1, None, &site, PACKET)), [(WarnKind::Error, "packet corrupt".to_string())]);
        assert!(fresh(on_line(&mut t, 2, None, &site, PACKET)).is_empty());
    }

    #[test]
    fn expire_clears_a_kind_after_its_minutes_since_the_latest_match() {
        let (mut t, site) = (WarnTracker::default(), twitch());
        on_line(&mut t, 1, None, &site, PACKET);
        on_line(&mut t, 1, None, &site, AD_TAG);
        t.take_dirty();
        let now = Instant::now();
        t.expire(now + Duration::from_secs(59 * 60), |_| 60);
        assert!(!t.take_dirty());
        t.expire(now + Duration::from_secs(61 * 60), |_| 60);
        assert!(t.take_dirty() && t.counts().is_empty());
    }

    #[test]
    fn expire_with_zero_minutes_never_clears() {
        let (mut t, site) = (WarnTracker::default(), twitch());
        on_line(&mut t, 1, None, &site, PACKET);
        t.take_dirty();
        t.expire(Instant::now() + Duration::from_secs(10 * 24 * 3600), |_| 0);
        assert!(!t.take_dirty() && t.counts().len() == 1);
    }

    #[test]
    fn clear_and_retain_reset_counts() {
        let (mut t, site) = (WarnTracker::default(), twitch());
        on_line(&mut t, 1, None, &site, PACKET);
        on_line(&mut t, 2, None, &site, PACKET);
        t.take_dirty();
        t.retain(|id| id == 1);
        assert!(t.take_dirty() && t.counts().len() == 1);
        t.clear();
        assert!(t.take_dirty() && t.counts().is_empty());
        t.clear();
        assert!(!t.take_dirty());
    }
}
