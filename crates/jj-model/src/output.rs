//! Recorder output on its way to front ends, and the pattern matches the engine found in it.

use crate::RecorderId;
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};

/// Longest output line, in characters, kept for front ends.
pub const MAX_OUTPUT_LINE_CHARS: usize = 2000;

/// Lines kept per recorder until a front end takes them; the oldest go first.
pub const MAX_TAIL_LINES: usize = 1000;

/// The line cut to `MAX_OUTPUT_LINE_CHARS` characters.
pub fn clip_line(line: &str) -> String {
    match line.char_indices().nth(MAX_OUTPUT_LINE_CHARS) {
        Some((end, _)) => line[..end].to_string(),
        None => line.to_string(),
    }
}

#[derive(Debug, Default)]
struct Tail {
    lines: HashMap<RecorderId, VecDeque<String>>,
    /// True from the push that asked for a front end's attention until the lines are taken.
    signalled: bool,
}

/// The newest output lines of each running recorder that no front end has taken yet. It is bounded,
/// so a front end that falls behind, or none at all, never makes it grow without limit.
#[derive(Debug, Clone, Default)]
pub struct OutputTail(Arc<Mutex<Tail>>);

impl OutputTail {
    fn lock(&self) -> MutexGuard<'_, Tail> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Starts keeping lines for a recorder.
    pub fn open(&self, id: RecorderId) {
        self.lock().lines.entry(id).or_default();
    }

    /// Forgets a recorder and its lines.
    pub fn close(&self, id: RecorderId) {
        self.lock().lines.remove(&id);
    }

    /// Adds a line; true when front ends must be told there is something to take.
    pub fn push(&self, id: RecorderId, line: &str) -> bool {
        let mut tail = self.lock();
        let Some(lines) = tail.lines.get_mut(&id) else { return false };
        if lines.len() >= MAX_TAIL_LINES {
            lines.pop_front();
        }
        lines.push_back(clip_line(line));
        !std::mem::replace(&mut tail.signalled, true)
    }

    /// Removes and returns the waiting lines of every recorder, oldest first.
    pub fn take(&self) -> HashMap<RecorderId, Vec<String>> {
        let mut tail = self.lock();
        tail.signalled = false;
        tail.lines.iter_mut().filter(|(_, l)| !l.is_empty()).map(|(id, l)| (*id, l.drain(..).collect())).collect()
    }
}

/// What a matched output line flagged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WarnKind {
    Interrupt,
    Error,
}

/// The matches of one kind that have not been reported yet.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MatchTally {
    pub count: u32,
    /// The pattern of the first match.
    pub pattern: String,
    /// Seconds into the recorder's run at which lines matched.
    pub at_secs: BTreeSet<u64>,
}

impl MatchTally {
    pub fn add(&mut self, pattern: &str, secs: u64) {
        if self.count == 0 {
            self.pattern = pattern.to_string();
        }
        self.count = self.count.saturating_add(1);
        self.at_secs.insert(secs);
    }
}

/// One recorder's matches since the last report. Reports add up rather than queue, so none is lost.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Matches {
    pub interrupts: MatchTally,
    pub errors: MatchTally,
}

impl Matches {
    pub fn is_empty(&self) -> bool {
        self.interrupts.count == 0 && self.errors.count == 0
    }

    pub fn add(&mut self, kind: WarnKind, pattern: &str, secs: u64) {
        match kind {
            WarnKind::Interrupt => self.interrupts.add(pattern, secs),
            WarnKind::Error => self.errors.add(pattern, secs),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_cut_on_a_char_boundary() {
        let long = "é".repeat(MAX_OUTPUT_LINE_CHARS + 5);
        assert_eq!(clip_line(&long).chars().count(), MAX_OUTPUT_LINE_CHARS);
        assert_eq!(clip_line("short"), "short");
    }

    #[test]
    fn a_full_tail_keeps_the_newest_lines_and_signals_once() {
        let tail = OutputTail::default();
        assert!(!tail.push(1, "not open"));
        tail.open(1);
        assert!(tail.push(1, "0"));
        for n in 1..=MAX_TAIL_LINES {
            assert!(!tail.push(1, &n.to_string()));
        }
        let lines = tail.take().remove(&1).unwrap();
        assert_eq!(lines.len(), MAX_TAIL_LINES);
        assert_eq!(lines[0], "1");
        assert!(tail.push(1, "again"));
        tail.close(1);
        assert!(tail.take().is_empty());
    }
}
