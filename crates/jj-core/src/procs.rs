//! Every process the app starts other than recorders, for the Processes tab. An entry is added when the
//! process starts and leaves `LINGER` after it ends.

use std::io;
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Output};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// How long an ended process stays listed, so that even a very short one is seen.
pub const LINGER: Duration = Duration::from_secs(15);

/// What was started, which decides the column its CPU and memory are shown in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    YtDlp,
    Ffmpeg,
    Other,
}

/// What a process works on; whatever is not known stays empty.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Subject {
    /// A streamer or account.
    pub name: Option<String>,
    pub site: Option<String>,
    /// Streamer pages a livestream check covers.
    pub urls: Vec<String>,
    /// The file read or opened.
    pub file: Option<PathBuf>,
}

impl Subject {
    pub fn file(path: &Path) -> Self {
        Subject { file: Some(path.to_path_buf()), ..Default::default() }
    }
}

/// One listed process.
#[derive(Debug, Clone, PartialEq)]
pub struct Task {
    pub id: u64,
    pub pid: u32,
    pub tool: Tool,
    /// What it is doing, as a short label.
    pub action: &'static str,
    pub subject: Subject,
    pub cmdline: String,
    pub started: Instant,
    pub ended: Option<Instant>,
    pub exit: Option<i32>,
}

static TASKS: Mutex<Vec<Task>> = Mutex::new(Vec::new());
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static WATCHED: AtomicBool = AtomicBool::new(false);

fn tasks() -> MutexGuard<'static, Vec<Task>> {
    TASKS.lock().unwrap_or_else(|e| e.into_inner())
}

fn prune(list: &mut Vec<Task>, now: Instant) {
    list.retain(|t| t.ended.is_none_or(|at| now.saturating_duration_since(at) < LINGER));
}

fn finish(id: u64, code: Option<i32>) {
    if let Some(t) = tasks().iter_mut().find(|t| t.id == id && t.ended.is_none()) {
        t.ended = Some(Instant::now());
        t.exit = code;
    }
}

/// Keeps a process listed as running; dropping it marks the process as ended.
#[derive(Debug)]
pub struct Running(Option<u64>);

impl Running {
    /// Marks the process as ended with its exit code.
    pub fn exited(self, code: Option<i32>) {
        if let Some(id) = self.0 {
            finish(id, code);
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(id) = self.0 {
            finish(id, None);
        }
    }
}

/// Lists a process that was just started with `cmd`; a `None` pid lists nothing.
pub fn register(pid: Option<u32>, cmd: &std::process::Command, tool: Tool, action: &'static str, subject: Subject) -> Running {
    let Some(pid) = pid else { return Running(None) };
    let cmdline = std::iter::once(cmd.get_program()).chain(cmd.get_args()).map(|a| a.to_string_lossy().into_owned()).collect::<Vec<_>>().join(" ");
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let now = Instant::now();
    let mut list = tasks();
    prune(&mut list, now);
    list.push(Task { id, pid, tool, action, subject, cmdline, started: now, ended: None, exit: None });
    Running(Some(id))
}

/// Marks a process found to be gone as ended.
pub fn end(id: u64) {
    finish(id, None);
}

/// The running and just ended processes, oldest first.
pub fn snapshot() -> Vec<Task> {
    let mut list = tasks();
    prune(&mut list, Instant::now());
    list.clone()
}

/// Says whether a front end is showing the list, so that the processes are only measured then.
pub fn set_watched(on: bool) {
    WATCHED.store(on, Ordering::Relaxed);
}

pub fn watched() -> bool {
    WATCHED.load(Ordering::Relaxed)
}

/// `Command::output`, listed while it runs. Set the output pipes on `cmd` first.
pub async fn output(cmd: &mut tokio::process::Command, tool: Tool, action: &'static str, subject: Subject) -> io::Result<Output> {
    let child = cmd.spawn()?;
    let running = register(child.id(), cmd.as_std(), tool, action, subject);
    let out = child.wait_with_output().await?;
    running.exited(out.status.code());
    Ok(out)
}

/// `Command::status`, listed while it runs.
pub async fn status(cmd: &mut tokio::process::Command, tool: Tool, action: &'static str, subject: Subject) -> io::Result<ExitStatus> {
    let mut child = cmd.spawn()?;
    let running = register(child.id(), cmd.as_std(), tool, action, subject);
    let status = child.wait().await?;
    running.exited(status.code());
    Ok(status)
}

/// `std::process::Command::output`, listed while it runs. Set the output pipes on `cmd` first.
pub fn output_blocking(cmd: &mut std::process::Command, tool: Tool, action: &'static str, subject: Subject) -> io::Result<Output> {
    let child = cmd.spawn()?;
    let running = register(Some(child.id()), cmd, tool, action, subject);
    let out = child.wait_with_output()?;
    running.exited(out.status.code());
    Ok(out)
}

/// `std::process::Command::status`, listed while it runs.
pub fn status_blocking(cmd: &mut std::process::Command, tool: Tool, action: &'static str, subject: Subject) -> io::Result<ExitStatus> {
    let mut child = cmd.spawn()?;
    let running = register(Some(child.id()), cmd, tool, action, subject);
    let status = child.wait()?;
    running.exited(status.code());
    Ok(status)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ended_process_stays_listed_for_a_while() {
        let cmd = std::process::Command::new("tool");
        let running = register(Some(7), &cmd, Tool::Other, "TEST", Subject::default());
        let id = running.0.unwrap();
        running.exited(Some(2));
        let mut list = snapshot();
        let task = list.iter().find(|t| t.id == id).unwrap();
        assert_eq!(task.exit, Some(2));
        let ended = task.ended.unwrap();
        prune(&mut list, ended + LINGER);
        assert!(list.iter().all(|t| t.id != id));
    }
}
