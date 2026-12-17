//! On-demand HLS for the Files tab: ffmpeg re-packages a recording, even one still being written, into segments a browser can play.

use super::state::Shared;
use serde_json::Value;
use std::collections::HashMap;
use std::ffi::OsString;
use std::fs::File;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

/// A file modified within this many seconds counts as still being recorded.
pub const LIVE_WINDOW_SECS: u64 = 30;
/// How long ffmpeg waits for a followed file to grow before it finishes the playlist (microseconds).
const FOLLOW_TIMEOUT_US: &str = "30000000";
const SEGMENT_SECS: &str = "2";
const MAX_SESSIONS: usize = 3;
const MAX_TRANSCODES: usize = 1;
const READY_TIMEOUT: Duration = Duration::from_secs(25);
const READY_POLL: Duration = Duration::from_millis(200);
const IDLE_RUNNING: Duration = Duration::from_secs(45);
const IDLE_FINISHED: Duration = Duration::from_secs(900);
const EVICT_IDLE: Duration = Duration::from_secs(15);
const REAP_EVERY: Duration = Duration::from_secs(5);
/// How much of a growing recording is packaged when the video can be copied.
const COPY_TAIL_SECS: f64 = 1800.0;
/// How much of a growing recording is packaged when the video must be re-encoded.
const TRANSCODE_TAIL_SECS: f64 = 180.0;
/// Where players start, in seconds before the end of a playlist that is still growing.
const START_OFFSET_SECS: u32 = 6;

/// An HTTP status and a plain-text message.
pub(super) type HlsError = (u16, String);

fn err(status: u16, message: impl Into<String>) -> HlsError {
    (status, message.into())
}

#[derive(Debug, PartialEq)]
struct VideoInfo {
    codec: String,
    pix_fmt: String,
}

#[derive(Debug, PartialEq)]
struct Probe {
    video: Option<VideoInfo>,
    audio: Option<String>,
    duration: Option<f64>,
}

/// What ffmpeg will do with a file.
#[derive(Debug, PartialEq)]
struct Plan {
    growing: bool,
    has_video: bool,
    has_audio: bool,
    copy_video: bool,
    copy_audio: bool,
    start_secs: Option<u64>,
}

struct Session {
    dir: PathBuf,
    child: Child,
    last_used: Instant,
    transcode: bool,
}

struct Hub {
    sessions: HashMap<String, Session>,
    next: u64,
    ready: bool,
}

static HUB: OnceLock<Mutex<Hub>> = OnceLock::new();

fn hub() -> MutexGuard<'static, Hub> {
    HUB.get_or_init(|| Mutex::new(Hub { sessions: HashMap::new(), next: 1, ready: false })).lock().unwrap_or_else(|e| e.into_inner())
}

fn base_dir() -> PathBuf {
    std::env::temp_dir().join("jj-dlp-hls")
}

fn os(parts: &[&str]) -> Vec<OsString> {
    parts.iter().map(|p| OsString::from(*p)).collect()
}

/// True when a file's modified time (unix seconds) is recent enough for it to still be recording.
pub fn is_live(mtime_secs: u64) -> bool {
    crate::api::now_secs().saturating_sub(mtime_secs) < LIVE_WINDOW_SECS
}

fn is_growing(path: &Path) -> bool {
    std::fs::metadata(path).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().unwrap_or_default() < Duration::from_secs(LIVE_WINDOW_SECS))
}

fn parse_probe(v: &Value) -> Probe {
    let streams: &[Value] = v.get("streams").and_then(Value::as_array).map_or(&[], Vec::as_slice);
    let kind = |s: &Value| s.get("codec_type").and_then(Value::as_str).unwrap_or("").to_string();
    let text = |s: &Value, key: &str| s.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    let video = streams.iter().find(|s| kind(s) == "video").map(|s| VideoInfo { codec: text(s, "codec_name"), pix_fmt: text(s, "pix_fmt") });
    let audio = streams.iter().find(|s| kind(s) == "audio").map(|s| text(s, "codec_name"));
    let duration = v
        .get("format")
        .and_then(|f| f.get("duration"))
        .and_then(Value::as_str)
        .and_then(|d| d.parse::<f64>().ok())
        .filter(|d| d.is_finite() && *d > 0.0);
    Probe { video, audio, duration }
}

/// Browsers decode 8-bit 4:2:0 H.264 only; 10-bit and 4:4:4 variants fail.
fn video_plays(v: &VideoInfo) -> bool {
    v.codec == "h264" && matches!(v.pix_fmt.as_str(), "yuv420p" | "yuvj420p")
}

fn audio_plays(codec: &str) -> bool {
    matches!(codec, "aac" | "mp3")
}

/// Chooses copy or re-encode per stream; `None` when the file has no audio or video.
fn make_plan(p: &Probe, growing: bool) -> Option<Plan> {
    if p.video.is_none() && p.audio.is_none() {
        return None;
    }
    let copy_video = p.video.as_ref().is_none_or(video_plays);
    let copy_audio = p.audio.as_deref().is_none_or(audio_plays);
    let tail = if copy_video { COPY_TAIL_SECS } else { TRANSCODE_TAIL_SECS };
    let start_secs = growing.then_some(p.duration).flatten().filter(|d| *d > tail + 30.0).map(|d| (d - tail) as u64);
    Some(Plan { growing, has_video: p.video.is_some(), has_audio: p.audio.is_some(), copy_video, copy_audio, start_secs })
}

fn ffmpeg_args(input: &Path, dir: &Path, sid: u64, plan: &Plan) -> Vec<OsString> {
    let mut a = os(&["-hide_banner", "-loglevel", "error", "-nostdin"]);
    if let Some(s) = plan.start_secs {
        let ss = s.to_string();
        a.extend(os(&["-ss", ss.as_str()]));
    }
    if plan.growing {
        a.extend(os(&["-follow", "1", "-rw_timeout", FOLLOW_TIMEOUT_US]));
    }
    a.push(OsString::from("-i"));
    a.push(input.as_os_str().to_owned());
    if plan.has_video {
        a.extend(os(&["-map", "0:v:0"]));
    }
    if plan.has_audio {
        a.extend(os(&["-map", "0:a:0"]));
    }
    if plan.has_video {
        if plan.copy_video {
            a.extend(os(&["-c:v", "copy"]));
        } else {
            a.extend(os(&["-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p", "-g", "60", "-force_key_frames", "expr:gte(t,n_forced*2)"]));
        }
    }
    if plan.has_audio {
        if plan.copy_audio {
            a.extend(os(&["-c:a", "copy"]));
        } else {
            a.extend(os(&["-c:a", "aac", "-b:a", "128k", "-ac", "2"]));
        }
    }
    a.extend(os(&[
        "-f",
        "hls",
        "-hls_time",
        SEGMENT_SECS,
        "-hls_list_size",
        "0",
        "-hls_playlist_type",
        "event",
        "-hls_flags",
        "independent_segments+temp_file",
        "-hls_segment_filename",
    ]));
    a.push(dir.join(format!("seg{sid}_%05d.ts")).into_os_string());
    a.push(dir.join("index.m3u8").into_os_string());
    a
}

fn probe(path: &Path) -> Result<Probe, HlsError> {
    let mut cmd = Command::new("ffprobe");
    cmd.args(["-v", "error", "-print_format", "json", "-show_streams", "-show_format"]).arg(path).stdin(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().map_err(|e| {
        if e.kind() == ErrorKind::NotFound {
            err(500, "ffprobe not found in PATH")
        } else {
            err(500, format!("could not run ffprobe ({e})"))
        }
    })?;
    let json: Value = serde_json::from_slice(&out.stdout).map_err(|_| err(415, "ffprobe could not read this file"))?;
    Ok(parse_probe(&json))
}

/// An ffmpeg command, niced when `low_priority`.
#[cfg(unix)]
fn command(low_priority: bool) -> Command {
    if low_priority {
        let mut c = Command::new("nice");
        c.args(["-n", "10", "ffmpeg"]);
        c
    } else {
        Command::new("ffmpeg")
    }
}

/// An ffmpeg command without a console window, at below-normal priority when `low_priority`.
#[cfg(windows)]
fn command(low_priority: bool) -> Command {
    use std::os::windows::process::CommandExt;
    let mut c = Command::new("ffmpeg");
    c.creation_flags(0x0800_0000 | 0x0000_0200 | if low_priority { 0x0000_4000 } else { 0 });
    c
}

fn spawn_message(e: std::io::Error) -> String {
    if e.kind() == ErrorKind::NotFound {
        crate::filemgr::jobs::NO_FFMPEG.to_string()
    } else {
        format!("could not run ffmpeg ({e})")
    }
}

fn spawn_ffmpeg(args: &[OsString], dir: &Path, low_priority: bool) -> Result<Child, String> {
    let launch = |nice: bool| -> std::io::Result<Child> {
        let log = File::create(dir.join("ffmpeg.log"))?;
        command(nice).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::from(log)).spawn()
    };
    match launch(low_priority) {
        Ok(child) => Ok(child),
        Err(e) if low_priority && e.kind() == ErrorKind::NotFound => launch(false).map_err(spawn_message),
        Err(e) => Err(spawn_message(e)),
    }
}

/// Stops a session's ffmpeg and deletes its segments.
fn end(mut s: Session) {
    let _ = s.child.kill();
    let _ = s.child.wait();
    let _ = std::fs::remove_dir_all(&s.dir);
}

/// The playlist bytes once it lists at least one segment.
fn read_playlist(dir: &Path) -> Option<Vec<u8>> {
    let text = std::fs::read(dir.join("index.m3u8")).ok()?;
    text.windows(8).any(|w| w == b"#EXTINF:").then_some(text)
}

fn has_segments(dir: &Path) -> bool {
    read_playlist(dir).is_some()
}

/// Adds a start offset to a playlist that is still growing, so players open near the live edge.
fn with_start_offset(playlist: &[u8]) -> Vec<u8> {
    let text = String::from_utf8_lossy(playlist);
    if text.contains("#EXT-X-ENDLIST") || text.contains("#EXT-X-START") {
        return playlist.to_vec();
    }
    text.replacen("#EXTM3U\n", &format!("#EXTM3U\n#EXT-X-START:TIME-OFFSET=-{START_OFFSET_SECS}\n"), 1).into_bytes()
}

fn failure_text(dir: &Path) -> String {
    let log = std::fs::read(dir.join("ffmpeg.log")).unwrap_or_default();
    String::from_utf8_lossy(&log).lines().map(str::trim).filter(|l| !l.is_empty()).last().map_or_else(|| "ffmpeg could not start this stream".to_string(), str::to_string)
}

fn prepare(h: &mut Hub) -> Result<(), String> {
    if h.ready {
        return Ok(());
    }
    let base = base_dir();
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).map_err(|e| format!("could not create the playback folder ({e})"))?;
    let _ = std::thread::Builder::new().name("web-hls-reaper".into()).spawn(reap_loop);
    h.ready = true;
    Ok(())
}

/// Ends sessions nobody has asked for in a while.
fn reap_loop() {
    loop {
        std::thread::sleep(REAP_EVERY);
        let dead: Vec<Session> = {
            let mut h = hub();
            let now = Instant::now();
            let stale: Vec<String> = h
                .sessions
                .iter_mut()
                .filter_map(|(id, s)| {
                    let running = matches!(s.child.try_wait(), Ok(None));
                    let limit = if running { IDLE_RUNNING } else { IDLE_FINISHED };
                    (now.duration_since(s.last_used) > limit).then(|| id.clone())
                })
                .collect();
            stale.iter().filter_map(|id| h.sessions.remove(id)).collect()
        };
        for s in dead {
            end(s);
        }
    }
}

/// Frees a slot for a new session by ending the longest-idle one, or fails when every session is in use.
fn make_room(h: &mut Hub, transcode: bool) -> Result<(), HlsError> {
    let over = |h: &Hub| h.sessions.len() >= MAX_SESSIONS || (transcode && h.sessions.values().filter(|s| s.transcode).count() >= MAX_TRANSCODES);
    while over(h) {
        let now = Instant::now();
        let oldest = h.sessions.iter().filter(|(_, s)| now.duration_since(s.last_used) > EVICT_IDLE).min_by_key(|(_, s)| s.last_used).map(|(id, _)| id.clone());
        let Some(id) = oldest else {
            return Err(err(429, "Too many live playbacks are open on the host - close one first"));
        };
        if let Some(s) = h.sessions.remove(&id) {
            end(s);
        }
    }
    Ok(())
}

/// Marks a session as just used; a session whose ffmpeg failed before writing anything is dropped so it can restart.
fn touch(id: &str) -> Option<PathBuf> {
    let dead = {
        let mut h = hub();
        let s = h.sessions.get_mut(id)?;
        let failed = matches!(s.child.try_wait(), Ok(Some(st)) if !st.success()) && !has_segments(&s.dir);
        if !failed {
            s.last_used = Instant::now();
            return Some(s.dir.clone());
        }
        h.sessions.remove(id)
    };
    if let Some(s) = dead {
        end(s);
    }
    None
}

/// The folder of the session for `id`, starting ffmpeg when there is none.
fn ensure_session(id: &str, path: &Path) -> Result<PathBuf, HlsError> {
    if let Some(dir) = touch(id) {
        return Ok(dir);
    }
    let plan = make_plan(&probe(path)?, is_growing(path)).ok_or_else(|| err(415, "No audio or video found in this file"))?;
    let transcode = !plan.copy_video;
    let mut h = hub();
    if let Some(s) = h.sessions.get_mut(id) {
        s.last_used = Instant::now();
        return Ok(s.dir.clone());
    }
    prepare(&mut h).map_err(|e| err(500, e))?;
    make_room(&mut h, transcode)?;
    let sid = h.next;
    h.next += 1;
    let dir = base_dir().join(format!("s{sid}"));
    std::fs::create_dir_all(&dir).map_err(|e| err(500, format!("could not create the playback folder ({e})")))?;
    let args = ffmpeg_args(path, &dir, sid, &plan);
    let child = match spawn_ffmpeg(&args, &dir, transcode) {
        Ok(child) => child,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(err(500, e));
        }
    };
    h.sessions.insert(id.to_string(), Session { dir: dir.clone(), child, last_used: Instant::now(), transcode });
    Ok(dir)
}

/// Waits for ffmpeg to write the first segment, then returns the playlist.
fn wait_playlist(id: &str, dir: &Path) -> Result<Vec<u8>, HlsError> {
    let deadline = Instant::now() + READY_TIMEOUT;
    loop {
        if let Some(text) = read_playlist(dir) {
            return Ok(with_start_offset(&text));
        }
        let exited = match hub().sessions.get_mut(id) {
            Some(s) => matches!(s.child.try_wait(), Ok(Some(_))),
            None => return Err(err(410, "Playback was closed")),
        };
        if exited {
            return match read_playlist(dir) {
                Some(text) => Ok(with_start_offset(&text)),
                None => Err(err(500, failure_text(dir))),
            };
        }
        if Instant::now() >= deadline {
            return Err(err(504, "Timed out waiting for the stream to start"));
        }
        std::thread::sleep(READY_POLL);
    }
}

/// The HLS playlist for a file, starting ffmpeg on first use.
pub(super) fn playlist(shared: &Shared, id: &str) -> Result<Vec<u8>, HlsError> {
    let path = super::files::resolve(shared, id).ok_or_else(|| err(404, "file not found"))?;
    let dir = ensure_session(id, &path)?;
    wait_playlist(id, &dir)
}

fn valid_segment_name(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("seg").and_then(|r| r.strip_suffix(".ts")) else {
        return false;
    };
    let Some((sid, index)) = rest.split_once('_') else {
        return false;
    };
    !sid.is_empty() && !index.is_empty() && sid.bytes().all(|b| b.is_ascii_digit()) && index.bytes().all(|b| b.is_ascii_digit())
}

/// The path of a finished segment of the session for `id`.
pub(super) fn segment(id: &str, name: &str) -> Option<PathBuf> {
    if !valid_segment_name(name) {
        return None;
    }
    let mut h = hub();
    let s = h.sessions.get_mut(id)?;
    s.last_used = Instant::now();
    let path = s.dir.join(name);
    path.is_file().then_some(path)
}

/// Ends the session for `id` and deletes its segments.
pub(super) fn stop(id: &str) {
    let found = hub().sessions.remove(id);
    if let Some(s) = found {
        end(s);
    }
}

/// Ends every session; used when the web servers stop.
pub fn stop_all() {
    let all: Vec<Session> = hub().sessions.drain().map(|(_, s)| s).collect();
    for s in all {
        end(s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn probe_of(video: Option<(&str, &str)>, audio: Option<&str>, duration: Option<f64>) -> Probe {
        Probe { video: video.map(|(c, p)| VideoInfo { codec: c.into(), pix_fmt: p.into() }), audio: audio.map(String::from), duration }
    }

    fn args_text(plan: &Plan) -> Vec<String> {
        ffmpeg_args(Path::new("/r/a.ts"), Path::new("/t/s1"), 1, plan).iter().map(|a| a.to_string_lossy().into_owned()).collect()
    }

    #[test]
    fn parses_streams_and_duration() {
        let v = json!({
            "streams": [
                { "codec_type": "video", "codec_name": "hevc", "pix_fmt": "yuv420p10le" },
                { "codec_type": "audio", "codec_name": "aac" }
            ],
            "format": { "duration": "12.5" }
        });
        let p = parse_probe(&v);
        assert_eq!(p.video, Some(VideoInfo { codec: "hevc".into(), pix_fmt: "yuv420p10le".into() }));
        assert_eq!(p.audio.as_deref(), Some("aac"));
        assert_eq!(p.duration, Some(12.5));
        assert_eq!(parse_probe(&json!({})), Probe { video: None, audio: None, duration: None });
    }

    #[test]
    fn copies_plain_h264_and_reencodes_the_rest() {
        let plan = make_plan(&probe_of(Some(("h264", "yuv420p")), Some("aac"), None), false).unwrap();
        assert!(plan.copy_video && plan.copy_audio);
        let hevc = make_plan(&probe_of(Some(("hevc", "yuv420p")), Some("aac"), None), false).unwrap();
        assert!(!hevc.copy_video);
        let ten_bit = make_plan(&probe_of(Some(("h264", "yuv420p10le")), None, None), false).unwrap();
        assert!(!ten_bit.copy_video && !ten_bit.has_audio);
        let opus = make_plan(&probe_of(Some(("h264", "yuv420p")), Some("opus"), None), false).unwrap();
        assert!(opus.copy_video && !opus.copy_audio);
        assert_eq!(make_plan(&probe_of(None, None, None), false), None);
    }

    #[test]
    fn growing_files_start_near_the_end() {
        let long = probe_of(Some(("hevc", "yuv420p")), Some("aac"), Some(3600.0));
        assert_eq!(make_plan(&long, true).unwrap().start_secs, Some(3420));
        assert_eq!(make_plan(&long, false).unwrap().start_secs, None);
        let short = probe_of(Some(("hevc", "yuv420p")), Some("aac"), Some(100.0));
        assert_eq!(make_plan(&short, true).unwrap().start_secs, None);
        let copy = probe_of(Some(("h264", "yuv420p")), Some("aac"), Some(3600.0));
        assert_eq!(make_plan(&copy, true).unwrap().start_secs, Some(1800));
    }

    #[test]
    fn args_follow_growing_files_and_pick_codecs() {
        let copy = Plan { growing: true, has_video: true, has_audio: true, copy_video: true, copy_audio: true, start_secs: None };
        let a = args_text(&copy);
        assert!(a.windows(2).any(|w| w == ["-follow", "1"]));
        assert!(a.windows(2).any(|w| w == ["-c:v", "copy"]));
        assert!(a.windows(2).any(|w| w == ["-c:a", "copy"]));
        let enc = Plan { growing: false, has_video: true, has_audio: true, copy_video: false, copy_audio: false, start_secs: Some(90) };
        let a = args_text(&enc);
        assert!(!a.iter().any(|x| x == "-follow"));
        assert!(a.windows(2).any(|w| w == ["-ss", "90"]));
        assert!(a.windows(2).any(|w| w == ["-preset", "ultrafast"]));
        assert!(a.windows(2).any(|w| w == ["-c:a", "aac"]));
    }

    #[test]
    fn growing_playlists_get_a_start_offset() {
        let live = b"#EXTM3U\n#EXT-X-VERSION:6\n#EXTINF:2.0,\nseg1_00000.ts\n";
        assert!(String::from_utf8(with_start_offset(live)).unwrap().starts_with("#EXTM3U\n#EXT-X-START:TIME-OFFSET=-6\n"));
        let done = b"#EXTM3U\n#EXTINF:2.0,\nseg1_00000.ts\n#EXT-X-ENDLIST\n";
        assert_eq!(with_start_offset(done), done.to_vec());
    }

    #[test]
    fn segment_names_are_checked() {
        assert!(valid_segment_name("seg12_00034.ts"));
        assert!(!valid_segment_name("seg12_00034.ts.tmp"));
        assert!(!valid_segment_name("../seg1_00001.ts"));
        assert!(!valid_segment_name("seg_00001.ts"));
        assert!(!valid_segment_name("index.m3u8"));
    }
}
