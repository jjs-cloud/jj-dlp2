//! Launches a yt-dlp recorder, captures its output, and stops it (SIGINT on Unix, Ctrl+C on Windows).

use super::matcher::Matcher;
use super::{diagnose, Internal};
use crate::logfile;
use crate::api::{Matches, OutputTail, RecorderId, StreamerId};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tokio::io::AsyncReadExt;
use tokio::process::Command;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::oneshot;

const GRACEFUL_STOP_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);

/// How many recent ERROR lines are kept for the exit report.
const MAX_ERRORS: usize = 8;

type Notes = Option<(UnboundedSender<Internal>, StreamerId)>;

/// The log file an output stream is currently written to; `None` means not logging.
pub type LogSink = Arc<Mutex<Option<PathBuf>>>;

pub struct RecorderSpec {
    pub id: RecorderId,
    pub streamer_id: StreamerId,
    pub streamer_name: String,
    pub site_name: String,
    pub exe: String,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    /// Files that receive the process's stdout/stderr lines when logging is enabled.
    pub log_stdout: Option<PathBuf>,
    pub log_stderr: Option<PathBuf>,
    /// Channel for one-off notes found in the process output.
    pub internal: UnboundedSender<Internal>,
    /// The site's patterns to match output lines against.
    pub matcher: Matcher,
    /// Where output lines are kept for front ends.
    pub output: OutputTail,
}

/// State shared between the recorder tasks, the engine and the sampler thread.
pub struct Tracked {
    pub streamer_id: StreamerId,
    pub streamer_name: String,
    pub site_name: String,
    pub started: Instant,
    pub root_pid: u32,
    pub root_name: Option<String>,
    pub seen: Vec<(u32, u64)>,
    pub root_exit: Option<Option<i32>>,
    pub root_exited_at: Option<Instant>,
    pub stopping: bool,
    pub gone_sent: bool,
    pub last_line: String,
    pub cmdline: String,
    /// Recent ERROR lines from the process output, oldest first.
    pub errors: Vec<String>,
    /// Current log targets for stdout and stderr, updated when the streamer's options change.
    pub log_stdout: LogSink,
    pub log_stderr: LogSink,
    /// The site's patterns, replaced when settings change.
    pub matcher: Arc<Matcher>,
    /// Matches not yet reported to the engine's listener.
    pub matches: Matches,
    pub output: OutputTail,
}

pub type SharedTracked = Arc<Mutex<HashMap<RecorderId, Tracked>>>;

pub struct RecorderHandle {
    pub streamer_id: StreamerId,
    pub stop_tx: Option<oneshot::Sender<()>>,
}

pub fn spawn_recorder(spec: RecorderSpec, tracked: &SharedTracked) -> Result<RecorderHandle, String> {
    std::fs::create_dir_all(&spec.cwd).map_err(|e| format!("cannot create {}: {e}", spec.cwd.display()))?;
    let mut cmd = Command::new(&spec.exe);
    cmd.args(&spec.args)
        .current_dir(&spec.cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    cmd.process_group(0);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW, no new process group so Ctrl+C is delivered
    let mut child = cmd.spawn().map_err(|e| format!("failed to start '{}': {e}", spec.exe))?;
    let pid = child.id().ok_or("process exited immediately")?;

    let cmdline = logfile::cmdline(&spec.exe, &spec.args);
    let logs: Vec<PathBuf> = [&spec.log_stdout, &spec.log_stderr].into_iter().flatten().cloned().collect();
    for path in &logs {
        logfile::line(path, &format!("start: {cmdline} (cwd {}, pid {pid})", spec.cwd.display()));
    }
    let log_stdout: LogSink = Arc::new(Mutex::new(spec.log_stdout.clone()));
    let log_stderr: LogSink = Arc::new(Mutex::new(spec.log_stderr.clone()));
    spec.output.open(spec.id);
    tracked.lock().unwrap().insert(
        spec.id,
        Tracked {
            streamer_id: spec.streamer_id,
            streamer_name: spec.streamer_name,
            site_name: spec.site_name,
            started: Instant::now(),
            root_pid: pid,
            root_name: None,
            seen: Vec::new(),
            root_exit: None,
            root_exited_at: None,
            stopping: false,
            gone_sent: false,
            last_line: String::new(),
            cmdline,
            errors: Vec::new(),
            log_stdout: log_stdout.clone(),
            log_stderr: log_stderr.clone(),
            matcher: Arc::new(spec.matcher),
            matches: Matches::default(),
            output: spec.output.clone(),
        },
    );

    let notes: Notes = Some((spec.internal.clone(), spec.streamer_id));
    if let Some(out) = child.stdout.take() {
        tokio::spawn(read_lines(out, spec.id, tracked.clone(), log_stdout.clone(), notes.clone()));
    }
    if let Some(err) = child.stderr.take() {
        tokio::spawn(read_lines(err, spec.id, tracked.clone(), log_stderr.clone(), notes));
    }

    // What the helper processes that stop this recorder are listed as working on.
    let subject = {
        let map = tracked.lock().unwrap();
        let of = map.get(&spec.id);
        crate::procs::Subject { name: of.map(|t| t.streamer_name.clone()), site: of.map(|t| t.site_name.clone()), ..Default::default() }
    };
    let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
    let tracked = tracked.clone();
    let id = spec.id;
    let started = Instant::now();
    let sinks = [log_stdout, log_stderr];
    tokio::spawn(async move {
        let status = tokio::select! {
            s = child.wait() => s,
            _ = &mut stop_rx => stop_child(&mut child, pid, subject).await,
        };
        let code = status.ok().and_then(|s| s.code());
        if let Some(t) = tracked.lock().unwrap().get_mut(&id) {
            t.root_exit = Some(code);
            t.root_exited_at = Some(Instant::now());
        }
        let code = code.map_or("none".to_string(), |c| c.to_string());
        for sink in &sinks {
            let path = sink.lock().unwrap().clone();
            if let Some(path) = path {
                logfile::line(&path, &format!("exit: code {code} after {}s", started.elapsed().as_secs()));
            }
        }
    });

    Ok(RecorderHandle { streamer_id: spec.streamer_id, stop_tx: Some(stop_tx) })
}

/// Sends SIGINT to the process group, then SIGKILL if it is still running after the timeout.
#[cfg(unix)]
async fn stop_child(child: &mut tokio::process::Child, pid: u32, _subject: crate::procs::Subject) -> std::io::Result<std::process::ExitStatus> {
    interrupt(pid);
    match tokio::time::timeout(GRACEFUL_STOP_TIMEOUT, child.wait()).await {
        Ok(s) => s,
        Err(_) => {
            force_kill(pid);
            child.wait().await
        }
    }
}

/// Sends Ctrl+C to the recorder's console, then kills the process tree if it is still running after the timeout.
#[cfg(windows)]
async fn stop_child(child: &mut tokio::process::Child, pid: u32, subject: crate::procs::Subject) -> std::io::Result<std::process::ExitStatus> {
    let helper = subject.clone();
    if tokio::task::spawn_blocking(move || interrupt(pid, helper)).await.unwrap_or(false) {
        if let Ok(status) = tokio::time::timeout(GRACEFUL_STOP_TIMEOUT, child.wait()).await {
            return status;
        }
    }
    let _ = tokio::task::spawn_blocking(move || force_kill(pid, subject)).await;
    child.wait().await
}

/// Marks the recorder as stopping and signals its task to interrupt the process.
pub fn request_stop(handle: &mut RecorderHandle, id: RecorderId, tracked: &SharedTracked) {
    if let Some(t) = tracked.lock().unwrap().get_mut(&id) {
        t.stopping = true;
    }
    if let Some(tx) = handle.stop_tx.take() {
        let _ = tx.send(());
    }
}

/// Keeps the newest output line (split on '\n' and '\r') and appends each '\n'-ended line to `log`.
async fn read_lines<R: tokio::io::AsyncRead + Unpin>(
    mut r: R,
    id: RecorderId,
    tracked: SharedTracked,
    log: LogSink,
    notes: Notes,
) {
    let mut buf = [0u8; 4096];
    let mut line = Vec::<u8>::new();
    // Text ended by a '\r'; it counts as a real line only if a '\n' follows at once (CRLF).
    let mut after_cr: Option<String> = None;
    loop {
        let n = match r.read(&mut buf).await {
            Ok(0) | Err(_) => return,
            Ok(n) => n,
        };
        for &b in &buf[..n] {
            if b != b'\n' && b != b'\r' {
                after_cr = None;
                line.push(b);
                continue;
            }
            let text = String::from_utf8_lossy(&line).trim().to_string();
            line.clear();
            if !text.is_empty() {
                if let Some(t) = tracked.lock().unwrap().get_mut(&id) {
                    t.last_line = text.clone();
                }
            }
            let finished = if b == b'\n' {
                if text.is_empty() { after_cr.take() } else { Some(text) }
            } else {
                after_cr = (!text.is_empty()).then_some(text);
                None
            };
            if let Some(text) = finished {
                inspect(&text, id, &tracked, &notes);
                let path = log.lock().unwrap().clone();
                if let Some(path) = path {
                    logfile::line(&path, &text);
                }
            }
        }
        if line.len() > 8192 {
            line.clear();
        }
    }
}

/// Stores ERROR lines for the exit report, matches the line against the site's patterns, keeps it for
/// front ends, and sends the engine any notes found.
fn inspect(text: &str, id: RecorderId, tracked: &SharedTracked, notes: &Notes) {
    let is_error = diagnose::is_error(text);
    let found = tracked.lock().unwrap().get(&id).map(|t| (t.matcher.clone(), t.output.clone(), t.started));
    let Some((matcher, output, started)) = found else { return };
    let hits = matcher.matches(text);
    let mut report_matches = false;
    if is_error || !hits.is_empty() {
        if let Some(t) = tracked.lock().unwrap().get_mut(&id) {
            if is_error {
                if t.errors.len() >= MAX_ERRORS {
                    t.errors.remove(0);
                }
                t.errors.push(text.to_string());
            }
            if !hits.is_empty() {
                // One report is on its way while matches wait; later ones add to it.
                report_matches = t.matches.is_empty();
                let secs = started.elapsed().as_secs();
                for (kind, pattern) in &hits {
                    t.matches.add(*kind, pattern, secs);
                }
            }
        }
    }
    let report_output = output.push(id, text);
    let Some((tx, streamer_id)) = notes else { return };
    if report_matches {
        let _ = tx.send(Internal::Matched(id));
    }
    if report_output {
        let _ = tx.send(Internal::OutputReady);
    }
    if let Some(note) = diagnose::note(text) {
        let _ = tx.send(Internal::Note { streamer_id: *streamer_id, text: note });
    }
    if diagnose::is_post_live(text) {
        let _ = tx.send(Internal::PostLive { streamer_id: *streamer_id, recorder: id });
    }
}

#[cfg(unix)]
fn interrupt(pid: u32) {
    unsafe { libc::kill(-(pid as i32), libc::SIGINT) };
}

#[cfg(unix)]
fn force_kill(pid: u32) {
    unsafe { libc::kill(-(pid as i32), libc::SIGKILL) };
}

/// Runs this exe as a helper that sends Ctrl+C to the console of `pid`; true if it succeeded.
#[cfg(windows)]
fn interrupt(pid: u32, subject: crate::procs::Subject) -> bool {
    use std::os::windows::process::CommandExt;
    let Ok(exe) = std::env::current_exe() else { return false };
    let mut cmd = std::process::Command::new(exe);
    cmd.args(["--send-ctrl-c", &pid.to_string()])
        .creation_flags(0x0800_0000)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    crate::procs::status_blocking(&mut cmd, crate::procs::Tool::Other, "STOPPING", subject).is_ok_and(|s| s.success())
}

/// Helper-process entry point: attaches to the console of `pid` and sends it Ctrl+C; returns the exit code.
#[cfg(windows)]
pub fn send_ctrl_c(pid: u32) -> i32 {
    use windows_sys::Win32::System::Console::{AttachConsole, FreeConsole, GenerateConsoleCtrlEvent, SetConsoleCtrlHandler, CTRL_C_EVENT};
    unsafe {
        FreeConsole();
        if AttachConsole(pid) == 0 {
            return 2;
        }
        SetConsoleCtrlHandler(None, 1);
        let sent = GenerateConsoleCtrlEvent(CTRL_C_EVENT, 0);
        std::thread::sleep(std::time::Duration::from_secs(1));
        FreeConsole();
        if sent == 0 { 3 } else { 0 }
    }
}

#[cfg(windows)]
fn force_kill(pid: u32, subject: crate::procs::Subject) {
    use std::os::windows::process::CommandExt;
    let mut cmd = std::process::Command::new("taskkill");
    cmd.args(["/PID", &pid.to_string(), "/T", "/F"]).creation_flags(0x0800_0000);
    let _ = crate::procs::status_blocking(&mut cmd, crate::procs::Tool::Other, "STOPPING", subject);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sites::{new_site, Preset};

    #[tokio::test]
    async fn logs_only_newline_ended_lines() {
        let path = std::env::temp_dir().join(format!("jj-readlines-{}.log", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let input: &[u8] = b"one\r\ntwo\rthree\n\nfour";
        let tracked: SharedTracked = Arc::new(Mutex::new(HashMap::new()));
        read_lines(input, 1, tracked, Arc::new(Mutex::new(Some(path.clone()))), None).await;
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.lines().map(|l| l.split_once("  ").unwrap().1).collect();
        assert_eq!(lines, ["one", "three"]);
        let _ = std::fs::remove_file(&path);
    }

    #[tokio::test]
    async fn matches_add_up_behind_one_report() {
        let mut site = new_site(Preset::Twitch);
        site.warnings.error_patterns = "boom".into();
        site.warnings.warn_errors = true;
        let output = OutputTail::default();
        output.open(1);
        let tracked: SharedTracked = Arc::new(Mutex::new(HashMap::from([(1, tracked_with(Matcher::of(&site), output.clone()))])));
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let input: &[u8] = b"boom one\nfine\nboom two\n";
        read_lines(input, 1, tracked.clone(), Arc::new(Mutex::new(None)), Some((tx, 7))).await;
        let mut reports = 0;
        while let Ok(m) = rx.try_recv() {
            reports += usize::from(matches!(m, Internal::Matched(1)));
        }
        assert_eq!(reports, 1);
        assert_eq!(tracked.lock().unwrap()[&1].matches.errors.count, 2);
        assert_eq!(output.take()[&1], ["boom one", "fine", "boom two"]);
    }

    fn tracked_with(matcher: Matcher, output: OutputTail) -> Tracked {
        Tracked {
            streamer_id: 7,
            streamer_name: String::new(),
            site_name: String::new(),
            started: Instant::now(),
            root_pid: 0,
            root_name: None,
            seen: Vec::new(),
            root_exit: None,
            root_exited_at: None,
            stopping: false,
            gone_sent: false,
            last_line: String::new(),
            cmdline: String::new(),
            errors: Vec::new(),
            log_stdout: Arc::new(Mutex::new(None)),
            log_stderr: Arc::new(Mutex::new(None)),
            matcher: Arc::new(matcher),
            matches: Matches::default(),
            output,
        }
    }
}
