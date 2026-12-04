//! Rolling per-check history and the baseline the app learns from it.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// Runs kept per check.
pub const KEEP: usize = 120;
/// Successful runs needed before a baseline is trusted.
pub const MIN_SAMPLES: usize = 8;
/// Runs needed before a slowing trend is reported.
pub const TREND_MIN: usize = 20;

/// Flag bits stored on a run.
pub const FLAG_SLOW: u8 = 1;
pub const FLAG_BIG: u8 = 2;
pub const FLAG_MANY: u8 = 4;
pub const FLAG_TIMEOUT: u8 = 8;
pub const FLAG_FAILED: u8 = 16;

/// One finished process.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RunRec {
    pub at: u64,
    pub secs: f32,
    pub bytes: u64,
    pub entries: u32,
    pub items: u32,
    pub ok: bool,
    pub timed_out: bool,
    #[serde(default)]
    pub req: f32,
    #[serde(default)]
    pub flags: u8,
    #[serde(default)]
    pub subject: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Series {
    pub recs: VecDeque<RunRec>,
    pub total_runs: u64,
    pub total_failed: u64,
    pub total_timeouts: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Metric {
    Secs,
    Bytes,
    Entries,
}

/// What is normal for one metric.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Baseline {
    pub n: usize,
    pub median: f64,
    pub spread: f64,
    pub limit: f64,
}

impl Baseline {
    pub fn ready(&self) -> bool {
        self.n >= MIN_SAMPLES
    }

    /// True when `v` is above the limit and the baseline is trusted.
    pub fn exceeds(&self, v: f64) -> bool {
        self.ready() && v > self.limit
    }
}

impl Series {
    pub fn push(&mut self, rec: RunRec) {
        self.total_runs += 1;
        if !rec.ok {
            self.total_failed += 1;
        }
        if rec.timed_out {
            self.total_timeouts += 1;
        }
        self.recs.push_back(rec);
        while self.recs.len() > KEEP {
            self.recs.pop_front();
        }
    }

    /// Per-item values of `metric` over the successful runs, oldest first.
    fn values(&self, metric: Metric, skip_newest: usize) -> Vec<f64> {
        let keep = self.recs.len().saturating_sub(skip_newest);
        self.recs
            .iter()
            .take(keep)
            .filter(|r| r.ok && !r.timed_out)
            .map(|r| {
                let items = r.items.max(1) as f64;
                match metric {
                    Metric::Secs => r.secs as f64 / items,
                    Metric::Bytes => r.bytes as f64 / items,
                    Metric::Entries => r.entries as f64 / items,
                }
            })
            .collect()
    }

    pub fn baseline(&self, metric: Metric) -> Baseline {
        baseline_of(self.values(metric, 0), metric)
    }

    /// The ratio of the last five runs' median time per item to the older baseline, once enough runs exist.
    pub fn slowing(&self) -> Option<f64> {
        if self.recs.iter().filter(|r| r.ok && !r.timed_out).count() < TREND_MIN {
            return None;
        }
        let base = baseline_of(self.values(Metric::Secs, 5), Metric::Secs);
        if !base.ready() || base.median <= 0.0 {
            return None;
        }
        let mut recent: Vec<f64> = self.recs.iter().rev().filter(|r| r.ok && !r.timed_out).take(5).map(|r| r.secs as f64 / r.items.max(1) as f64).collect();
        if recent.len() < 5 {
            return None;
        }
        Some(median(&mut recent) / base.median)
    }

    /// Runs and estimated requests started in the hour before `now`.
    pub fn last_hour(&self, now: u64) -> (u32, f64) {
        self.recs.iter().rev().take_while(|r| r.at + 3600 >= now).fold((0, 0.0), |(n, q), r| (n + 1, q + r.req as f64))
    }

    /// Average seconds per item over the successful runs.
    pub fn avg_secs(&self) -> Option<f64> {
        let v = self.values(Metric::Secs, 0);
        (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64)
    }

    /// Failures among the last `n` runs.
    pub fn recent_failures(&self, n: usize) -> (usize, usize) {
        let recent: Vec<&RunRec> = self.recs.iter().rev().take(n).collect();
        (recent.iter().filter(|r| !r.ok).count(), recent.len())
    }
}

fn baseline_of(mut v: Vec<f64>, metric: Metric) -> Baseline {
    let n = v.len();
    if n == 0 {
        return Baseline::default();
    }
    let med = median(&mut v);
    let mut dev: Vec<f64> = v.iter().map(|x| (x - med).abs()).collect();
    let spread = median(&mut dev) * 1.4826;
    let limit = match metric {
        Metric::Secs => med + (3.0 * spread).max(0.5 * med).max(1.0),
        Metric::Bytes => med + (3.0 * spread).max(2.0 * med).max(16.0 * 1024.0),
        Metric::Entries => med + (3.0 * spread).max(med).max(3.0),
    };
    Baseline { n, median: med, spread, limit }
}

/// The median of `v`, sorting it.
pub fn median(v: &mut Vec<f64>) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mid = v.len() / 2;
    if v.len() % 2 == 1 { v[mid] } else { (v[mid - 1] + v[mid]) / 2.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(at: u64, secs: f32, bytes: u64) -> RunRec {
        RunRec { at, secs, bytes, entries: 5, items: 1, ok: true, timed_out: false, req: 3.0, flags: 0, subject: String::new() }
    }

    #[test]
    fn baseline_ignores_one_outlier_and_flags_the_next() {
        let mut s = Series::default();
        for i in 0..10 {
            s.push(rec(i, 2.0 + (i % 3) as f32 * 0.1, 4000));
        }
        s.push(rec(11, 60.0, 4000));
        let b = s.baseline(Metric::Secs);
        assert!(b.ready());
        assert!(b.median < 2.5);
        assert!(b.exceeds(30.0));
        assert!(!b.exceeds(2.4));
    }

    #[test]
    fn size_limit_catches_a_runaway_listing() {
        let mut s = Series::default();
        for i in 0..10 {
            s.push(rec(i, 2.0, 4000 + i * 10));
        }
        let b = s.baseline(Metric::Bytes);
        assert!(b.exceeds(6_000_000.0));
        assert!(!b.exceeds(9_000.0));
    }

    #[test]
    fn not_ready_until_enough_samples() {
        let mut s = Series::default();
        for i in 0..3 {
            s.push(rec(i, 2.0, 100));
        }
        assert!(!s.baseline(Metric::Secs).exceeds(500.0));
    }

    #[test]
    fn counts_the_last_hour() {
        let mut s = Series::default();
        s.push(rec(100, 1.0, 1));
        s.push(rec(5000, 1.0, 1));
        s.push(rec(5100, 1.0, 1));
        assert_eq!(s.last_hour(5200), (2, 6.0));
    }

    #[test]
    fn history_is_capped() {
        let mut s = Series::default();
        for i in 0..(KEEP as u64 + 30) {
            s.push(rec(i, 1.0, 1));
        }
        assert_eq!(s.recs.len(), KEEP);
        assert_eq!(s.total_runs, KEEP as u64 + 30);
    }
}
