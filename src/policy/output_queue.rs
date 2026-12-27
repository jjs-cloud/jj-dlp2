//! Keeps a front end that falls behind from piling up recorder output without limit. The lines are
//! only for display, so they are the one kind of event that may be dropped; the log files keep them all.

use super::HashMap;
use crate::api::RecorderId;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// Lines that may be on their way to the front end before new batches are dropped.
const MAX_WAITING_LINES: usize = 20_000;

/// New output lines per recording, oldest first. Its lines count as waiting until it is dropped.
#[derive(Debug, Clone)]
pub struct OutputBatch {
    lines: HashMap<RecorderId, Vec<String>>,
    _held: Arc<Held>,
}

impl OutputBatch {
    pub fn into_lines(self) -> HashMap<RecorderId, Vec<String>> {
        self.lines
    }
}

#[derive(Debug)]
struct Held {
    waiting: Arc<AtomicUsize>,
    count: usize,
}

impl Drop for Held {
    fn drop(&mut self) {
        self.waiting.fetch_sub(self.count, Ordering::Relaxed);
    }
}

#[derive(Default)]
pub(super) struct OutputQueue {
    waiting: Arc<AtomicUsize>,
}

impl OutputQueue {
    /// Wraps `lines` for sending, or `None` when the front end already has too many waiting.
    pub(super) fn admit(&self, lines: HashMap<RecorderId, Vec<String>>) -> Option<OutputBatch> {
        if self.waiting.load(Ordering::Relaxed) >= MAX_WAITING_LINES {
            return None;
        }
        let count = lines.values().map(Vec::len).sum();
        self.waiting.fetch_add(count, Ordering::Relaxed);
        Some(OutputBatch { lines, _held: Arc::new(Held { waiting: self.waiting.clone(), count }) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(n: usize) -> HashMap<RecorderId, Vec<String>> {
        HashMap::from([(1, vec![String::new(); n])])
    }

    #[test]
    fn batches_are_dropped_until_the_waiting_ones_are_taken() {
        let queue = OutputQueue::default();
        let first = queue.admit(lines(MAX_WAITING_LINES)).unwrap();
        assert!(queue.admit(lines(1)).is_none());
        let copy = first.clone();
        assert_eq!(first.into_lines().len(), 1);
        assert!(queue.admit(lines(1)).is_none());
        drop(copy);
        assert!(queue.admit(lines(1)).is_some());
    }
}
