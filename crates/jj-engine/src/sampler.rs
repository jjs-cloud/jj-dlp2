//! Samples each recorder's process tree once a second and confirms when it is fully gone.

mod tasks;

use super::pidfile::PidFile;
use super::recorder::SharedTracked;
use super::Internal;
use crate::api::{Event, ProcSample, ProcessInfo, RecorderId, RecorderState};
use std::collections::{HashMap, HashSet};
use std::time::Duration;
use sysinfo::{Pid, ProcessRefreshKind, ProcessStatus, ProcessesToUpdate, System};
use tokio::sync::mpsc::UnboundedSender;

const ORPHAN_GRACE: Duration = Duration::from_secs(20);
/// How long after the main process exited a tree that has not cleared is logged, once.
const STUCK_LOG_AFTER: Duration = Duration::from_secs(60);
/// How long after the main process exited a tree that has not cleared stops being waited for.
const ABANDON_AFTER: Duration = Duration::from_secs(120);
/// Samples between updates for a recorder whose state has not changed.
const IDLE_UPDATE_EVERY: u64 = 2;

pub fn spawn_sampler(
    tracked: SharedTracked,
    events: UnboundedSender<Event>,
    internal: UnboundedSender<Internal>,
) {
    std::thread::Builder::new()
        .name("sampler".into())
        .spawn(move || sampler_loop(tracked, events, internal))
        .expect("spawn sampler thread");
}

/// True while any recorder is still tracked.
fn any_tracked(tracked: &SharedTracked) -> bool {
    tracked.lock().unwrap().values().any(|t| !t.gone_sent)
}

/// What to do about a recorder whose main process exited but whose tree has not cleared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stuck {
    Wait,
    /// Log the processes still running, once.
    Log,
    /// Stop waiting and treat the recorder as gone.
    Abandon,
}

/// Decides from the time since the main process exited; `logged` is true once the log line was sent.
fn stuck_action(waited: Duration, logged: bool) -> Stuck {
    if waited >= ABANDON_AFTER {
        Stuck::Abandon
    } else if waited >= STUCK_LOG_AFTER && !logged {
        Stuck::Log
    } else {
        Stuck::Wait
    }
}

/// The live processes as `name (pid N, status)`, for the log.
fn describe_alive(fresh: &System, alive: &[Pid]) -> String {
    let mut items: Vec<String> = alive
        .iter()
        .map(|pid| match fresh.process(*pid) {
            Some(p) => format!("{} (pid {}, {:?})", p.name().to_string_lossy(), pid.as_u32(), p.status()),
            None => format!("pid {}", pid.as_u32()),
        })
        .collect();
    items.sort();
    items.join(", ")
}

fn sampler_loop(tracked: SharedTracked, events: UnboundedSender<Event>, internal: UnboundedSender<Internal>) {
    let mut sys = System::new();
    let mut pid_file = PidFile::default();
    let mut primed = false;
    let mut tick: u64 = 0;
    let mut last_state: HashMap<RecorderId, RecorderState> = HashMap::new();
    // Recorders whose stuck tree was already logged.
    let mut stuck_logged: HashSet<RecorderId> = HashSet::new();
    // Processes of recorders that were given up on, kept on the list for cleanup at the next launch while they run.
    let mut leftovers: HashMap<RecorderId, Vec<(u32, u64)>> = HashMap::new();
    let mut others = tasks::TaskSampler::default();
    loop {
        std::thread::sleep(Duration::from_secs(1));
        if events.is_closed() {
            return;
        }
        tick += 1;
        let watched = crate::procs::watched();
        let recording = any_tracked(&tracked) || !leftovers.is_empty();
        if !watched {
            others.reset();
        }
        if !recording {
            pid_file.update(std::iter::empty());
            if !watched {
                primed = false;
                continue;
            }
        }
        sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_cpu().with_memory());
        // The other processes are listed only, never written to the pid file: a player must outlive a crash.
        if watched {
            // Listed before the snapshot is read, so each listed process is in it unless it has ended.
            let listed = crate::procs::snapshot();
            let fresh = fresh_system();
            let _ = events.send(Event::TaskProcesses(others.sample(listed, &fresh, &children_map(&fresh), &sys)));
        }
        // The first refresh after idling only seeds CPU readings.
        if !primed {
            primed = true;
            register(&tracked, &mut pid_file);
            continue;
        }
        let fresh = fresh_system();
        let children = children_map(&fresh);
        leftovers.retain(|_, seen| {
            seen.retain(|(pid, start)| {
                fresh.process(Pid::from_u32(*pid)).is_some_and(|p| p.status() != ProcessStatus::Zombie && p.start_time() == *start)
            });
            !seen.is_empty()
        });
        let mut map = tracked.lock().unwrap();
        last_state.retain(|id, _| map.contains_key(id));
        stuck_logged.retain(|id| map.contains_key(id));
        for (&id, t) in map.iter_mut() {
            if t.gone_sent {
                continue;
            }
            let alive = alive_tree(&fresh, &children, t.root_pid, &mut t.seen);
            if t.root_name.is_none() {
                t.root_name = fresh
                    .process(Pid::from_u32(t.root_pid))
                    .map(|p| p.name().to_string_lossy().to_lowercase());
            }
            let (root, ytdlp, has_bootloader, ffmpeg) = classify(&fresh, &sys, &alive, t.root_pid, t.root_name.as_deref());
            let other = unclassified(&fresh, &sys, &alive, [root.as_ref(), ytdlp.as_ref()].into_iter().flatten().chain(&ffmpeg));

            if t.root_exit.is_some() && alive.is_empty() {
                t.gone_sent = true;
                let _ = internal.send(Internal::RecorderGone(id));
                continue;
            }
            if let Some(at) = t.root_exited_at {
                if at.elapsed() > ORPHAN_GRACE && !alive.is_empty() {
                    for pid in &alive {
                        if let Some(p) = fresh.process(*pid) {
                            p.kill();
                        }
                    }
                }
                let waited = at.elapsed();
                match stuck_action(waited, stuck_logged.contains(&id)) {
                    Stuck::Wait => {}
                    Stuck::Log => {
                        stuck_logged.insert(id);
                        let _ = internal.send(Internal::Log(format!(
                            "{}: the recorder's main process exited {}s ago, but these processes are still running and could not be ended: {}",
                            t.streamer_name,
                            waited.as_secs(),
                            describe_alive(&fresh, &alive)
                        )));
                    }
                    Stuck::Abandon => {
                        let _ = internal.send(Internal::Log(format!(
                            "{}: no longer waiting for the recorder's processes to end; the recording is treated as ended: {}",
                            t.streamer_name,
                            describe_alive(&fresh, &alive)
                        )));
                        let left: Vec<(u32, u64)> = t.seen.iter().copied().filter(|(pid, _)| alive.iter().any(|a| a.as_u32() == *pid)).collect();
                        leftovers.insert(id, left);
                        t.gone_sent = true;
                        let _ = internal.send(Internal::RecorderGone(id));
                        continue;
                    }
                }
            }

            let state = match t.root_exit {
                Some(code) => RecorderState::Exited(code),
                None if t.stopping => RecorderState::Stopping,
                None if root.is_none() && ytdlp.is_none() => RecorderState::Starting,
                None => RecorderState::Running,
            };
            if last_state.get(&id) == Some(&state) && tick % IDLE_UPDATE_EVERY != 0 {
                continue;
            }
            last_state.insert(id, state);
            let _ = events.send(Event::ProcessUpdate(ProcessInfo {
                id,
                streamer_id: t.streamer_id,
                streamer_name: t.streamer_name.clone(),
                site_name: t.site_name.clone(),
                state,
                uptime_secs: t.started.elapsed().as_secs(),
                root,
                ytdlp,
                has_bootloader,
                ffmpeg,
                other,
                last_line: t.last_line.clone(),
                cmdline: t.cmdline.clone(),
            }));
        }
        pid_file.update(
            map.values().filter(|t| !t.gone_sent).flat_map(|t| t.seen.iter().copied()).chain(leftovers.values().flatten().copied()),
        );
    }
}

/// Saves the processes of the running recorders so a relaunch can clean up after a crash.
fn register(tracked: &SharedTracked, pid_file: &mut PidFile) {
    let fresh = fresh_system();
    let children = children_map(&fresh);
    let mut map = tracked.lock().unwrap();
    for t in map.values_mut().filter(|t| !t.gone_sent) {
        alive_tree(&fresh, &children, t.root_pid, &mut t.seen);
    }
    pid_file.update(map.values().filter(|t| !t.gone_sent).flat_map(|t| t.seen.iter().copied()));
}

/// Kills a process and everything below it: the packaged yt-dlp does its work in a child of the process that was started.
pub fn kill_tree(root: u32) {
    let sys = fresh_system();
    let children = children_map(&sys);
    let mut stack = vec![Pid::from_u32(root)];
    let mut visited: HashSet<Pid> = HashSet::new();
    while let Some(pid) = stack.pop() {
        if !visited.insert(pid) {
            continue;
        }
        stack.extend(children.get(&pid).into_iter().flatten().copied());
        if let Some(p) = sys.process(pid) {
            p.kill();
        }
    }
}

/// A new `System` read from scratch, so a reused pid never keeps the old process's start time or name.
fn fresh_system() -> System {
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    sys
}

fn children_map(sys: &System) -> HashMap<Pid, Vec<Pid>> {
    let mut m: HashMap<Pid, Vec<Pid>> = HashMap::new();
    for (pid, p) in sys.processes() {
        if let Some(parent) = p.parent() {
            // Skip a link to a pid now held by a process that started after this one.
            let reused = sys.process(parent).is_some_and(|pp| {
                p.start_time() != 0 && pp.start_time() != 0 && p.start_time() < pp.start_time()
            });
            if reused {
                continue;
            }
            m.entry(parent).or_default().push(*pid);
        }
    }
    m
}

/// Returns every live (non-zombie) process in the recorder's tree, remembering pids it has seen.
fn alive_tree(
    sys: &System,
    children: &HashMap<Pid, Vec<Pid>>,
    root_pid: u32,
    seen: &mut Vec<(u32, u64)>,
) -> Vec<Pid> {
    let is_alive = |pid: Pid, start: Option<u64>| {
        sys.process(pid)
            .map(|p| p.status() != ProcessStatus::Zombie && start.is_none_or(|s| s == p.start_time()))
            .unwrap_or(false)
    };
    let mut starts: Vec<Pid> = Vec::new();
    let root = Pid::from_u32(root_pid);
    if sys.process(root).is_some() && !seen.iter().any(|(p, _)| *p == root_pid) {
        seen.push((root_pid, sys.process(root).map(|p| p.start_time()).unwrap_or(0)));
    }
    for (p, st) in seen.iter() {
        if is_alive(Pid::from_u32(*p), Some(*st)) {
            starts.push(Pid::from_u32(*p));
        }
    }
    let mut out: Vec<Pid> = Vec::new();
    let mut stack = starts;
    let mut visited: HashSet<Pid> = HashSet::new();
    while let Some(pid) = stack.pop() {
        if !visited.insert(pid) {
            continue;
        }
        if is_alive(pid, None) {
            out.push(pid);
            if let Some(p) = sys.process(pid) {
                if !seen.contains(&(pid.as_u32(), p.start_time())) {
                    seen.push((pid.as_u32(), p.start_time()));
                }
            }
        }
        if let Some(kids) = children.get(&pid) {
            stack.extend(kids.iter().copied());
        }
    }
    out
}

/// Name from the fresh snapshot; CPU and memory from the long-lived system when it is the same process.
fn sample(fresh: &System, sys: &System, pid: Pid) -> Option<ProcSample> {
    let p = fresh.process(pid)?;
    let live = sys.process(pid).filter(|s| s.start_time() == p.start_time());
    Some(ProcSample {
        pid: pid.as_u32(),
        name: p.name().to_string_lossy().into_owned(),
        cpu_percent: live.map_or(0.0, |s| s.cpu_usage()),
        mem_bytes: live.map_or(0, |s| s.memory()),
    })
}

/// Depth of `pid` below `root` following parent links (root = 0).
fn depth(sys: &System, pid: Pid, root: Pid) -> usize {
    let mut d = 0;
    let mut cur = pid;
    while cur != root && d < 64 {
        match sys.process(cur).and_then(|p| p.parent()) {
            Some(par) => {
                cur = par;
                d += 1;
            }
            None => break,
        }
    }
    d
}

/// Samples of the live processes that are not among `shown`, so no process of the tree is hidden.
fn unclassified<'a>(fresh: &System, sys: &System, alive: &[Pid], shown: impl Iterator<Item = &'a ProcSample>) -> Vec<ProcSample> {
    let shown: HashSet<u32> = shown.map(|s| s.pid).collect();
    let mut out: Vec<ProcSample> =
        alive.iter().filter(|p| !shown.contains(&p.as_u32())).filter_map(|p| sample(fresh, sys, *p)).collect();
    out.sort_by_key(|s| s.pid);
    out
}

/// Picks the real yt-dlp (the deepest process sharing the spawned process's name), the
/// bootloader above it, and any ffmpeg processes.
fn classify(
    fresh: &System,
    sys: &System,
    alive: &[Pid],
    root_pid: u32,
    root_name: Option<&str>,
) -> (Option<ProcSample>, Option<ProcSample>, bool, Vec<ProcSample>) {
    let root = Pid::from_u32(root_pid);
    let name_of = |pid: Pid| {
        fresh.process(pid).map(|p| p.name().to_string_lossy().to_lowercase()).unwrap_or_default()
    };
    let mut same: Vec<Pid> = alive
        .iter()
        .copied()
        .filter(|p| Some(name_of(*p).as_str()) == root_name && !name_of(*p).contains("ffmpeg"))
        .collect();
    same.sort_by_key(|p| depth(fresh, *p, root));
    let has_bootloader = same.len() > 1;
    let ytdlp_pid = same.last().copied();
    let root_sample = if alive.contains(&root) { sample(fresh, sys, root) } else { None };
    let ytdlp = ytdlp_pid.and_then(|p| sample(fresh, sys, p));
    let mut ffmpeg: Vec<ProcSample> = alive
        .iter()
        .filter(|p| name_of(**p).contains("ffmpeg"))
        .filter_map(|p| sample(fresh, sys, *p))
        .collect();
    ffmpeg.sort_by_key(|s| s.pid);
    (root_sample, ytdlp, has_bootloader, ffmpeg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tree_that_does_not_clear_is_logged_once_and_then_given_up_on() {
        assert_eq!(stuck_action(Duration::from_secs(59), false), Stuck::Wait);
        assert_eq!(stuck_action(STUCK_LOG_AFTER, false), Stuck::Log);
        assert_eq!(stuck_action(Duration::from_secs(90), true), Stuck::Wait);
        assert_eq!(stuck_action(ABANDON_AFTER, true), Stuck::Abandon);
        assert_eq!(stuck_action(ABANDON_AFTER, false), Stuck::Abandon);
    }
}
