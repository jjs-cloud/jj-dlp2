//! A one-off verbose run of a check that counts its real requests.

use super::args::Tool;
use super::scan;
use super::store::{Calibration, RowKey};
use crate::api::now_secs;
use std::process::Stdio;
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;

const PROBE_TIMEOUT: Duration = Duration::from_secs(150);
const KEEP_BYTES: usize = 8 * 1024 * 1024;
const KEEP_LINES: usize = 40;

/// What to run.
#[derive(Clone, Debug)]
pub struct ProbeSpec {
    pub key: RowKey,
    pub tool: Tool,
    pub exe: String,
    pub args: Vec<String>,
    pub subject: String,
    pub args_hash: u64,
}

/// Reads a pipe to the end, keeping the first `KEEP_BYTES` and counting all of it.
async fn drain<R: AsyncRead + Unpin>(mut pipe: R) -> (Vec<u8>, u64) {
    let (mut buf, mut total) = (Vec::new(), 0u64);
    let mut chunk = [0u8; 16 * 1024];
    loop {
        match pipe.read(&mut chunk).await {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                total += n as u64;
                let room = KEEP_BYTES.saturating_sub(buf.len());
                buf.extend_from_slice(&chunk[..n.min(room)]);
            }
        }
    }
    (buf, total)
}

fn failed(spec: &ProbeSpec, secs: f64, error: String) -> Calibration {
    Calibration { at: now_secs(), args_hash: spec.args_hash, subject: spec.subject.clone(), requests: 0, secs, sleep_secs: 0.0, entries: 0, bytes: 0, active: false, lines: Vec::new(), error: Some(error) }
}

/// Runs the probe with verbose output and counts the request lines.
pub async fn probe(spec: ProbeSpec) -> (RowKey, Calibration) {
    let mut args = spec.args.clone();
    let verbose = if spec.tool == Tool::YtDlp { "--no-quiet" } else { "-v" };
    args.insert(0, verbose.to_string());
    let exe = crate::engine::exepath::resolve(&spec.exe).exe;
    let mut cmd = Command::new(&exe);
    cmd.args(&args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    crate::engine::hide_window(&mut cmd);
    let started = Instant::now();
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return (spec.key, failed(&spec, 0.0, format!("failed to start '{exe}': {e}"))),
    };
    let (Some(out_pipe), Some(err_pipe)) = (child.stdout.take(), child.stderr.take()) else {
        return (spec.key, failed(&spec, 0.0, "could not read the process output".into()));
    };
    let run = async move {
        let ((out, out_total), (err, err_total), _) = tokio::join!(drain(out_pipe), drain(err_pipe), child.wait());
        (out, out_total, err, err_total)
    };
    let (out, out_total, err, err_total) = match tokio::time::timeout(PROBE_TIMEOUT, run).await {
        Ok(r) => r,
        Err(_) => return (spec.key, failed(&spec, started.elapsed().as_secs_f64(), format!("the probe was stopped after {}s; the command takes far longer than a check should", PROBE_TIMEOUT.as_secs()))),
    };
    let secs = started.elapsed().as_secs_f64();
    let mut counts = scan::count(&out);
    counts.bytes = out_total;
    let text = format!("{}\n{}", String::from_utf8_lossy(&out), String::from_utf8_lossy(&err));
    let (requests, sleep_secs, lines) = count_requests(spec.tool, &text);
    let _ = err_total;
    let cal = Calibration { at: now_secs(), args_hash: spec.args_hash, subject: spec.subject.clone(), requests, secs, sleep_secs, entries: counts.entries(), bytes: counts.bytes, active: counts.entries() > 0, lines, error: None };
    (spec.key, cal)
}

/// Counts the request lines in verbose output, returning the count, the seconds slept and the lines.
pub fn count_requests(tool: Tool, text: &str) -> (u32, f64, Vec<String>) {
    let (mut requests, mut slept) = (0u32, 0.0f64);
    let mut lines = Vec::new();
    for line in text.lines() {
        let l = line.trim();
        let is_request = match tool {
            Tool::YtDlp => l.starts_with('[') && l.contains("Downloading") && !l.starts_with("[download]") && !l.contains("Downloading item") && !l.contains(" items of "),
            Tool::GalleryDl => l.contains(" HTTP/1.1\"") || l.contains(" HTTP/2\""),
        };
        if is_request {
            requests += 1;
        }
        if let Some(pos) = l.find("Sleeping ") {
            let rest = &l[pos + "Sleeping ".len()..];
            if let Some(v) = rest.split_whitespace().next().and_then(|v| v.parse::<f64>().ok()) {
                slept += v;
            }
        }
        if (is_request || l.contains("Sleeping ")) && lines.len() < KEEP_LINES {
            lines.push(l.chars().take(160).collect());
        }
    }
    (requests, slept, lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_ytdlp_request_notes() {
        let text = "[twitch:stream] x: Downloading stream GraphQL\n[download] Downloading item 1 of 2\n[youtube:tab] x: Downloading webpage\n[generic] Sleeping 1.5 seconds ...\n{\"id\": 1}\n";
        let (n, slept, lines) = count_requests(Tool::YtDlp, text);
        assert_eq!(n, 2);
        assert_eq!(slept, 1.5);
        assert_eq!(lines.len(), 3);
    }

    #[test]
    fn counts_gallery_requests() {
        let text = "[urllib3.connectionpool][debug] https://www.instagram.com:443 \"POST /graphql/query HTTP/1.1\" 200 None\n[instagram][debug] Sleeping 8.45 seconds (request)\n";
        let (n, slept, _) = count_requests(Tool::GalleryDl, text);
        assert_eq!(n, 1);
        assert!((slept - 8.45).abs() < 1e-9);
    }
}
