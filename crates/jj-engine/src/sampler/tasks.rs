//! Samples the listed processes that are not recorders.

use super::{alive_tree, classify, sample, unclassified};
use crate::api::{ProcSample, TaskProcess};
use crate::procs::{Task, Tool};
use std::collections::{HashMap, HashSet};
use std::time::Instant;
use sysinfo::{Pid, System};

/// What is remembered about each listed process between samples.
#[derive(Default)]
pub(super) struct TaskSampler {
    /// Pids seen in each running task's tree, with their start times.
    seen: HashMap<u64, Vec<(u32, u64)>>,
    /// The latest result for each task, kept for showing it after it ends.
    last: HashMap<u64, TaskProcess>,
    /// Pids sampled last time, so their CPU use has been measured.
    measured: HashSet<u32>,
}

impl TaskSampler {
    pub(super) fn reset(&mut self) {
        *self = TaskSampler::default();
    }

    pub(super) fn sample(&mut self, listed: Vec<Task>, fresh: &System, children: &HashMap<Pid, Vec<Pid>>, sys: &System) -> Vec<TaskProcess> {
        let now = Instant::now();
        let ids: HashSet<u64> = listed.iter().map(|t| t.id).collect();
        self.seen.retain(|id, _| ids.contains(id));
        self.last.retain(|id, _| ids.contains(id));
        let mut sampled = HashSet::new();
        let mut out = Vec::with_capacity(listed.len());
        for task in listed {
            let uptime_secs = task.ended.unwrap_or(now).saturating_duration_since(task.started).as_secs();
            let mut entry = TaskProcess { task, uptime_secs, ytdlp: None, bootloader: None, ffmpeg: Vec::new(), other: Vec::new(), unmeasured: Vec::new() };
            let mut alive = Vec::new();
            if entry.task.ended.is_none() {
                let seen = self.seen.entry(entry.task.id).or_default();
                alive = alive_tree(fresh, children, entry.task.pid, seen);
                // A process nothing waits for, such as a finished playback ffmpeg, is noticed here.
                if alive.is_empty() {
                    crate::procs::end(entry.task.id);
                    entry.task.ended = Some(now);
                }
            }
            if alive.is_empty() {
                // Ended: the last samples stay on screen.
                if let Some(before) = self.last.get(&entry.task.id) {
                    let (task, uptime_secs) = (entry.task, entry.uptime_secs);
                    entry = TaskProcess { task, uptime_secs, ..before.clone() };
                }
            } else {
                fill(&mut entry, fresh, sys, &alive);
                let pids = entry.bootloader.iter().chain(&entry.ytdlp).chain(&entry.ffmpeg).chain(&entry.other).map(|p| p.pid);
                entry.unmeasured = pids.clone().filter(|pid| !self.measured.contains(pid)).collect();
                sampled.extend(pids);
                self.last.insert(entry.task.id, entry.clone());
            }
            out.push(entry);
        }
        self.measured = sampled;
        out
    }
}

/// Sorts a running task's processes into the columns, going by the tool that was started.
fn fill(entry: &mut TaskProcess, fresh: &System, sys: &System, alive: &[Pid]) {
    let pid = entry.task.pid;
    let name_of = |p: &ProcSample| p.name.to_lowercase();
    match entry.task.tool {
        Tool::YtDlp => {
            let root_name = fresh.process(Pid::from_u32(pid)).map(|p| p.name().to_string_lossy().to_lowercase());
            let (root, ytdlp, has_bootloader, ffmpeg) = classify(fresh, sys, alive, pid, root_name.as_deref());
            entry.other = unclassified(fresh, sys, alive, [root.as_ref(), ytdlp.as_ref()].into_iter().flatten().chain(&ffmpeg));
            entry.bootloader = if has_bootloader { root } else { None };
            entry.ytdlp = ytdlp;
            entry.ffmpeg = ffmpeg;
        }
        Tool::Ffmpeg => entry.ffmpeg = alive.iter().filter_map(|p| sample(fresh, sys, *p)).collect(),
        Tool::Other => {
            (entry.ffmpeg, entry.other) = alive.iter().filter_map(|p| sample(fresh, sys, *p)).partition(|p| name_of(p).contains("ffmpeg"));
        }
    }
}
