//! On-demand HLS for the Files tab: ffmpeg re-packages a recording, even one still being written, into segments a browser can play.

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
const LIVE_WINDOW_SECS: u64 = 30;
/// How long ffmpeg waits for a followed file to grow before it finishes the playlist (microseconds).
const FOLLOW_TIMEOUT_US: &str = "30000000";
const SEGMENT_SECS: &str = "2";
const SEGMENT_LEN: f64 = 2.0;
const MAX_SESSIONS: usize = 3;
const MAX_TRANSCODES: usize = 1;
const READY_TIMEOUT: Duration = Duration::from_secs(25);
/// How far ahead of the segments ffmpeg has written a request may be before ffmpeg is restarted there.
const AHEAD_SEGMENTS: u64 = 8;
/// How long a file's size is watched to tell whether it is still growing.
const GROWTH_SAMPLE: Duration = Duration::from_secs(2);
const GROWTH_CACHE: Duration = Duration::from_secs(15);
/// How long a segment request waits for ffmpeg to reach that segment.
const SEGMENT_WAIT: Duration = Duration::from_secs(60);
const READY_POLL: Duration = Duration::from_millis(200);
const IDLE_RUNNING: Duration = Duration::from_secs(45);
const IDLE_FINISHED: Duration = Duration::from_secs(900);
const EVICT_IDLE: Duration = Duration::from_secs(15);
const REAP_EVERY: Duration = Duration::from_secs(5);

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
    container: String,
    video: Option<VideoInfo>,
    audio: Option<String>,
    duration: Option<f64>,
}

impl Probe {
    /// True for MPEG-TS data, which browsers cannot play as a file whatever its extension.
    fn is_mpegts(&self) -> bool {
        self.container.split(',').any(|c| c == "mpegts")
    }
}

/// What ffmpeg will do with a file.
#[derive(Clone, Debug, PartialEq)]
struct Plan {
    growing: bool,
    has_video: bool,
    has_audio: bool,
    copy_video: bool,
    copy_audio: bool,
    /// Segments are fragmented MP4 instead of MPEG-TS.
    fmp4: bool,
    /// The copied video is HEVC, which Safari only plays when tagged `hvc1`.
    hvc1: bool,
    /// The copied audio is AAC, which needs its ADTS headers removed to fit MP4.
    aac_copy: bool,
    duration: Option<f64>,
}

impl Plan {
    /// True when the whole playlist can be published before ffmpeg has finished encoding.
    fn synthetic(&self) -> bool {
        !self.growing && !self.copy_video && self.duration.is_some()
    }
}

/// The segments one ffmpeg run writes: from `start`, up to but not including `limit`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Span {
    start: u64,
    limit: Option<u64>,
}

const WHOLE: Span = Span { start: 0, limit: None };

/// The progress of the ffmpeg run that is writing segments.
struct Run {
    span: Span,
    /// The first segment of the run that does not exist yet.
    frontier: u64,
}

struct Session {
    dir: PathBuf,
    child: Child,
    last_used: Instant,
    transcode: bool,
    input: PathBuf,
    plan: Plan,
    sid: u64,
    /// The number of segments of a file whose playlist is published whole.
    total: u64,
    /// The complete playlist, when it is known before ffmpeg has finished.
    synth: Option<Vec<u8>>,
    run: Run,
    /// The segment most recently asked for that did not exist.
    want: u64,
}

impl Session {
    fn handle(&self) -> Handle {
        Handle { dir: self.dir.clone(), synth: self.synth.clone() }
    }
}

/// What a request needs to know about a session.
struct Handle {
    dir: PathBuf,
    synth: Option<Vec<u8>>,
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

static GROWTH: OnceLock<Mutex<HashMap<PathBuf, (Instant, bool)>>> = OnceLock::new();

/// True when the file was modified recently and its size is still increasing.
fn is_growing(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.modified().is_ok_and(|t| t.elapsed().unwrap_or_default() < Duration::from_secs(LIVE_WINDOW_SECS)) {
        return false;
    }
    let cache = GROWTH.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some((at, verdict)) = cache.lock().unwrap_or_else(|e| e.into_inner()).get(path) {
        if at.elapsed() < GROWTH_CACHE {
            return *verdict;
        }
    }
    let before = meta.len();
    std::thread::sleep(GROWTH_SAMPLE);
    let grew = std::fs::metadata(path).is_ok_and(|m| m.len() > before);
    let mut map = cache.lock().unwrap_or_else(|e| e.into_inner());
    if map.len() > 64 {
        map.clear();
    }
    map.insert(path.to_path_buf(), (Instant::now(), grew));
    grew
}

fn parse_probe(v: &Value) -> Probe {
    let streams: &[Value] = v.get("streams").and_then(Value::as_array).map_or(&[], Vec::as_slice);
    let kind = |s: &Value| s.get("codec_type").and_then(Value::as_str).unwrap_or("").to_string();
    let text = |s: &Value, key: &str| s.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    let cover = |s: &Value| s.get("disposition").and_then(|d| d.get("attached_pic")).and_then(Value::as_i64) == Some(1);
    let video = streams.iter().find(|s| kind(s) == "video" && !cover(s)).map(|s| VideoInfo { codec: text(s, "codec_name"), pix_fmt: text(s, "pix_fmt") });
    let audio = streams.iter().find(|s| kind(s) == "audio").map(|s| text(s, "codec_name"));
    let duration = v
        .get("format")
        .and_then(|f| f.get("duration"))
        .and_then(Value::as_str)
        .and_then(|d| d.parse::<f64>().ok())
        .filter(|d| d.is_finite() && *d > 0.0);
    let container = v.get("format").and_then(|f| f.get("format_name")).and_then(Value::as_str).unwrap_or("").to_string();
    Probe { container, video, audio, duration }
}

/// How a file is played: as it is, or as an HLS stream that copies or re-encodes it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Method {
    Direct,
    Copy,
    Encode,
}

impl Method {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Method::Direct => "direct",
            Method::Copy => "copy",
            Method::Encode => "encode",
        }
    }

    /// The stream methods; `direct` is not one.
    pub(super) fn parse_stream(text: &str) -> Option<Method> {
        match text {
            "copy" => Some(Method::Copy),
            "encode" => Some(Method::Encode),
            _ => None,
        }
    }
}

/// The bit depth and chroma subsampling named by an ffmpeg pixel format.
fn pix_parts(pix_fmt: &str) -> (Option<u8>, Option<&'static str>) {
    match pix_fmt {
        "nv12" | "nv21" => return (Some(8), Some("4:2:0")),
        "p010le" | "p010be" => return (Some(10), Some("4:2:0")),
        _ => {}
    }
    let rest = pix_fmt.strip_prefix("yuvj").or_else(|| pix_fmt.strip_prefix("yuva")).or_else(|| pix_fmt.strip_prefix("yuv"));
    let Some(rest) = rest else {
        return (None, None);
    };
    let chroma = match rest.get(..3) {
        Some("420") => "4:2:0",
        Some("422") => "4:2:2",
        Some("440") => "4:4:0",
        Some("444") => "4:4:4",
        Some("411") => "4:1:1",
        _ => return (None, None),
    };
    let digits: String = rest[3..].chars().skip_while(|c| *c == 'p').take_while(char::is_ascii_digit).collect();
    let depth = if digits.is_empty() { 8 } else { digits.parse().unwrap_or(8) };
    (Some(depth), Some(chroma))
}

/// Video that browsers play without trouble: 8-bit 4:2:0 H.264 and VP9, and 8 or 10-bit 4:2:0 HEVC.
fn friendly(v: &VideoInfo) -> bool {
    let (depth, chroma) = pix_parts(&v.pix_fmt);
    let is_420 = chroma == Some("4:2:0");
    match v.codec.as_str() {
        "h264" | "vp9" => is_420 && depth == Some(8),
        "hevc" => is_420 && matches!(depth, Some(8 | 10)),
        _ => false,
    }
}

/// Video that fits HLS segments without re-encoding.
fn copyable(v: &VideoInfo) -> bool {
    matches!(v.codec.as_str(), "h264" | "hevc" | "vp9" | "av1")
}

/// Audio that can be copied into the segments; Opus only fits fragmented MP4.
fn audio_copies(codec: &str, fmp4: bool) -> bool {
    matches!(codec, "aac" | "mp3") || (fmp4 && codec == "opus")
}

/// True when a browser can normally play the file as it is, without HLS.
fn plays_directly(p: &Probe) -> bool {
    if p.is_mpegts() {
        return false;
    }
    let in_container = |names: &[&str]| p.container.split(',').any(|c| names.contains(&c));
    let audio_in = |names: &[&str]| p.audio.as_deref().is_none_or(|a| names.contains(&a));
    let Some(video) = p.video.as_ref() else {
        return true;
    };
    if !friendly(video) {
        return false;
    }
    match video.codec.as_str() {
        "vp9" => in_container(&["webm", "matroska", "mp4", "mov"]) && audio_in(&["opus", "vorbis", "aac", "mp3"]),
        _ => in_container(&["mp4", "mov"]) && audio_in(&["aac", "mp3"]),
    }
}

/// The method used for a file until the person picks another one.
fn default_method(p: &Probe, growing: bool) -> Method {
    if !growing && plays_directly(p) {
        Method::Direct
    } else if p.video.as_ref().is_none_or(friendly) {
        Method::Copy
    } else {
        Method::Encode
    }
}

/// Chooses copy or re-encode per stream for an HLS `method`; `None` when the file has no audio or video. Copy falls back to re-encoding video that cannot be copied.
fn make_plan(p: &Probe, growing: bool, method: Method) -> Option<Plan> {
    if p.video.is_none() && p.audio.is_none() {
        return None;
    }
    let video = p.video.as_ref();
    let copy_video = video.is_none() || (method == Method::Copy && video.is_some_and(copyable));
    let fmp4 = copy_video && video.is_some_and(|v| v.codec != "h264");
    let hvc1 = copy_video && video.is_some_and(|v| v.codec == "hevc");
    let copy_audio = p.audio.as_deref().is_none_or(|a| audio_copies(a, fmp4));
    let aac_copy = copy_audio && p.audio.as_deref() == Some("aac");
    Some(Plan { growing, has_video: video.is_some(), has_audio: p.audio.is_some(), copy_video, copy_audio, fmp4, hvc1, aac_copy, duration: p.duration })
}

fn codec_name(codec: &str) -> String {
    match codec {
        "h264" => "H.264".to_string(),
        "hevc" => "HEVC".to_string(),
        "vp9" => "VP9".to_string(),
        "vp8" => "VP8".to_string(),
        "av1" => "AV1".to_string(),
        "mpeg4" => "MPEG-4".to_string(),
        "aac" => "AAC".to_string(),
        "mp3" => "MP3".to_string(),
        "opus" => "Opus".to_string(),
        "vorbis" => "Vorbis".to_string(),
        "ac3" => "AC-3".to_string(),
        "eac3" => "E-AC-3".to_string(),
        "flac" => "FLAC".to_string(),
        other => other.to_uppercase(),
    }
}

fn container_label(container: &str, path: &Path) -> String {
    let has = |name: &str| container.split(',').any(|c| c == name);
    if has("mpegts") {
        "MPEG-TS".to_string()
    } else if has("mp4") || has("mov") {
        "MP4".to_string()
    } else if has("matroska") || has("webm") {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        match ext.as_str() {
            "webm" => "WebM".to_string(),
            "mkv" | "mka" => "MKV".to_string(),
            _ => "MKV/WebM".to_string(),
        }
    } else if has("flv") {
        "FLV".to_string()
    } else if has("avi") {
        "AVI".to_string()
    } else {
        container.split(',').next().filter(|c| !c.is_empty()).map_or_else(|| "Unknown".to_string(), str::to_uppercase)
    }
}

/// What a file is sorted by when its playback method is remembered: codecs, bit depth, chroma subsampling, container and whether it is still being written.
struct MediaType {
    key: String,
    label: String,
}

fn media_type(p: &Probe, path: &Path, growing: bool) -> MediaType {
    let mut key: Vec<String> = Vec::new();
    let mut label: Vec<String> = Vec::new();
    match &p.video {
        Some(v) => {
            let (depth, chroma) = pix_parts(&v.pix_fmt);
            key.push(v.codec.clone());
            label.push(codec_name(&v.codec));
            match depth {
                Some(d) => {
                    key.push(format!("{d}bit"));
                    label.push(format!("{d}-bit"));
                }
                None if !v.pix_fmt.is_empty() => {
                    key.push(v.pix_fmt.clone());
                    label.push(v.pix_fmt.clone());
                }
                None => {}
            }
            if let Some(c) = chroma {
                key.push(c.replace(':', ""));
                label.push(c.to_string());
            }
        }
        None => {
            key.push("novideo".to_string());
            label.push("No video".to_string());
        }
    }
    match &p.audio {
        Some(a) => {
            key.push(a.clone());
            label.push(codec_name(a));
        }
        None => {
            key.push("noaudio".to_string());
            label.push("No audio".to_string());
        }
    }
    let container = container_label(&p.container, path);
    key.push(container.to_lowercase().replace(['/', ' '], ""));
    label.push(container);
    if growing {
        key.push("live".to_string());
        label.push("Live".to_string());
    }
    MediaType { key: key.join("|"), label: label.join(" · ") }
}

/// Seconds covered by `n` segments.
fn seg_secs(n: u64) -> u64 {
    (n as f64 * SEGMENT_LEN).round() as u64
}

fn segment_name(sid: u64, index: u64) -> String {
    format!("seg{sid}_{index:05}.ts")
}

fn init_name(sid: u64) -> String {
    format!("seg{sid}_init.mp4")
}

fn ffmpeg_args(input: &Path, dir: &Path, sid: u64, plan: &Plan, span: Span) -> Vec<OsString> {
    let mut a = os(&["-hide_banner", "-loglevel", "error", "-nostdin"]);
    if span.start > 0 {
        let ss = seg_secs(span.start).to_string();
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
            if plan.hvc1 {
                a.extend(os(&["-tag:v", "hvc1"]));
            }
        } else {
            a.extend(os(&["-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p", "-g", "60", "-force_key_frames", "expr:gte(t,n_forced*2)"]));
        }
    }
    if plan.has_audio {
        if plan.copy_audio {
            a.extend(os(&["-c:a", "copy"]));
            if plan.fmp4 && plan.aac_copy {
                a.extend(os(&["-bsf:a", "aac_adtstoasc"]));
            }
        } else {
            a.extend(os(&["-c:a", "aac", "-b:a", "128k", "-ac", "2"]));
        }
    }
    if let Some(limit) = span.limit {
        let t = seg_secs(limit.saturating_sub(span.start)).to_string();
        a.extend(os(&["-t", t.as_str()]));
    }
    if span.start > 0 {
        let number = span.start.to_string();
        let offset = seg_secs(span.start).to_string();
        a.extend(os(&["-start_number", number.as_str(), "-output_ts_offset", offset.as_str()]));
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
    ]));
    if plan.fmp4 {
        a.extend(os(&["-hls_segment_type", "fmp4", "-hls_fmp4_init_filename"]));
        a.push(OsString::from(init_name(sid)));
        a.push(OsString::from("-hls_segment_filename"));
        a.push(dir.join(format!("seg{sid}_%05d.m4s")).into_os_string());
    } else {
        a.push(OsString::from("-hls_segment_filename"));
        a.push(dir.join(format!("seg{sid}_%05d.ts")).into_os_string());
    }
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
    if s.plan.fmp4 {
        // ffmpeg is given the init segment as a bare name, so it can leave a copy in its working folder.
        let _ = std::fs::remove_file(init_name(s.sid));
    }
}

/// The playlist bytes once it lists at least one segment.
fn read_playlist(dir: &Path) -> Option<Vec<u8>> {
    let text = std::fs::read(dir.join("index.m3u8")).ok()?;
    text.windows(8).any(|w| w == b"#EXTINF:").then_some(text)
}

fn has_segments(dir: &Path) -> bool {
    read_playlist(dir).is_some()
}

/// Makes players open a playlist that is still growing at its start instead of its live edge.
fn with_start_at_zero(playlist: &[u8]) -> Vec<u8> {
    let text = String::from_utf8_lossy(playlist);
    if text.contains("#EXT-X-ENDLIST") || text.contains("#EXT-X-START") {
        return playlist.to_vec();
    }
    text.replacen("#EXTM3U\n", "#EXTM3U\n#EXT-X-START:TIME-OFFSET=0\n", 1).into_bytes()
}

/// The full playlist of a re-encode, listing every 2 second segment ffmpeg will write.
fn synthetic_playlist(sid: u64, duration: f64) -> Vec<u8> {
    let count = ((duration / SEGMENT_LEN).ceil() as u64).max(1);
    let mut out = String::from("#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:3\n#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-INDEPENDENT-SEGMENTS\n");
    for i in 0..count {
        let len = if i + 1 == count { (duration - SEGMENT_LEN * (count - 1) as f64).max(0.1) } else { SEGMENT_LEN };
        out.push_str(&format!("#EXTINF:{len:.3},\n{}\n", segment_name(sid, i)));
    }
    out.push_str("#EXT-X-ENDLIST\n");
    out.into_bytes()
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
fn touch(id: &str) -> Option<Handle> {
    let dead = {
        let mut h = hub();
        let s = h.sessions.get_mut(id)?;
        let failed = matches!(s.child.try_wait(), Ok(Some(st)) if !st.success()) && !has_segments(&s.dir);
        if !failed {
            s.last_used = Instant::now();
            return Some(s.handle());
        }
        h.sessions.remove(id)
    };
    if let Some(s) = dead {
        end(s);
    }
    None
}

/// The session for `id`, starting ffmpeg when there is none.
fn ensure_session(id: &str, path: &Path, method: Method) -> Result<Handle, HlsError> {
    if let Some(handle) = touch(id) {
        return Ok(handle);
    }
    let plan = make_plan(&probe(path)?, is_growing(path), method).ok_or_else(|| err(415, "No audio or video found in this file"))?;
    let transcode = !plan.copy_video;
    let mut h = hub();
    if let Some(s) = h.sessions.get_mut(id) {
        s.last_used = Instant::now();
        return Ok(s.handle());
    }
    prepare(&mut h).map_err(|e| err(500, e))?;
    make_room(&mut h, transcode)?;
    let sid = h.next;
    h.next += 1;
    let dir = base_dir().join(format!("s{sid}"));
    std::fs::create_dir_all(&dir).map_err(|e| err(500, format!("could not create the playback folder ({e})")))?;
    let args = ffmpeg_args(path, &dir, sid, &plan, WHOLE);
    let child = match spawn_ffmpeg(&args, &dir, transcode) {
        Ok(child) => child,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(err(500, e));
        }
    };
    let synth = if plan.synthetic() { plan.duration.map(|d| synthetic_playlist(sid, d)) } else { None };
    let total = plan.duration.map_or(0, |d| ((d / SEGMENT_LEN).ceil() as u64).max(1));
    let session = Session {
        dir,
        child,
        last_used: Instant::now(),
        transcode,
        input: path.to_path_buf(),
        plan,
        sid,
        total,
        synth,
        run: Run { span: WHOLE, frontier: 0 },
        want: 0,
    };
    let handle = session.handle();
    h.sessions.insert(id.to_string(), session);
    Ok(handle)
}

/// Waits for ffmpeg to write the first segment, then returns the playlist.
fn wait_playlist(id: &str, dir: &Path) -> Result<Vec<u8>, HlsError> {
    let deadline = Instant::now() + READY_TIMEOUT;
    loop {
        if let Some(text) = read_playlist(dir) {
            return Ok(with_start_at_zero(&text));
        }
        let exited = match hub().sessions.get_mut(id) {
            Some(s) => matches!(s.child.try_wait(), Ok(Some(_))),
            None => return Err(err(410, "Playback was closed")),
        };
        if exited {
            return match read_playlist(dir) {
                Some(text) => Ok(with_start_at_zero(&text)),
                None => Err(err(500, failure_text(dir))),
            };
        }
        if Instant::now() >= deadline {
            return Err(err(504, "Timed out waiting for the stream to start"));
        }
        std::thread::sleep(READY_POLL);
    }
}

/// The HLS playlist for a file, starting ffmpeg on first use. `key` names the session, and `method` is `Copy` or `Encode`.
pub(super) fn playlist(key: &str, path: &Path, method: Method) -> Result<Vec<u8>, HlsError> {
    let handle = ensure_session(key, path, method)?;
    match handle.synth {
        Some(text) => Ok(text),
        None => wait_playlist(key, &handle.dir),
    }
}

/// How a player should play a file, and what kind of file it is.
#[derive(Clone)]
pub(super) struct PlayInfo {
    /// The method to use until the person picks another one.
    pub method: Method,
    pub growing: bool,
    pub duration: Option<f64>,
    /// False when the video cannot be copied into HLS segments, so copy would re-encode it.
    pub can_copy: bool,
    /// Identifies the kind of file, for remembering a method per kind.
    pub media_key: String,
    /// The kind of file in words, such as `HEVC · 10-bit · 4:2:0 · AAC · MP4`.
    pub media_label: String,
}

static PLAY_CACHE: OnceLock<Mutex<HashMap<PathBuf, ((u64, u64), PlayInfo)>>> = OnceLock::new();

/// A file's size and modified time in seconds, which change whenever its contents do.
fn stamp(path: &Path) -> Option<(u64, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    let secs = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    Some((meta.len(), secs))
}

/// Reads a file's format with ffprobe and picks its default playback method.
pub(super) fn play_info(path: &Path) -> PlayInfo {
    let growing = is_growing(path);
    let cache = PLAY_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let now = stamp(path);
    if !growing {
        if let Some((seen, info)) = cache.lock().unwrap_or_else(|e| e.into_inner()).get(path) {
            if Some(*seen) == now {
                return info.clone();
            }
        }
    }
    let probed = probe(path).ok();
    let info = match &probed {
        Some(p) => {
            let kind = media_type(p, path, growing);
            PlayInfo {
                method: default_method(p, growing),
                growing,
                duration: p.duration,
                can_copy: p.video.as_ref().is_none_or(copyable),
                media_key: kind.key,
                media_label: kind.label,
            }
        }
        None => PlayInfo {
            method: if growing { Method::Copy } else { Method::Direct },
            growing,
            duration: None,
            can_copy: true,
            media_key: "unknown".to_string(),
            media_label: "Unknown format".to_string(),
        },
    };
    if !growing && probed.is_some() {
        if let Some(stamp) = now {
            let mut map = cache.lock().unwrap_or_else(|e| e.into_inner());
            if map.len() > 256 {
                map.clear();
            }
            map.insert(path.to_path_buf(), (stamp, info.clone()));
        }
    }
    info
}

/// The session and index in a segment name such as `seg3_00012.ts` or `seg3_00012.m4s`; the index is `None` for an init segment such as `seg3_init.mp4`.
fn parse_segment(name: &str) -> Option<(u64, Option<u64>)> {
    let rest = name.strip_prefix("seg")?;
    let (sid, tail) = rest.split_once('_')?;
    if sid.is_empty() || !sid.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let sid: u64 = sid.parse().ok()?;
    if tail == "init.mp4" {
        return Some((sid, None));
    }
    let index = tail.strip_suffix(".ts").or_else(|| tail.strip_suffix(".m4s"))?;
    if index.is_empty() || !index.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((sid, Some(index.parse().ok()?)))
}

/// The content type of a segment file.
pub(super) fn segment_mime(name: &str) -> &'static str {
    if name.ends_with(".ts") {
        "video/mp2t"
    } else {
        "video/mp4"
    }
}

/// Restarts the ffmpeg of a re-encode at segment `n`, stopping at the next segment that already exists.
fn restart_at(s: &mut Session, n: u64) -> Result<(), String> {
    let limit = (n + 1..s.total).find(|i| s.dir.join(segment_name(s.sid, *i)).is_file());
    let span = Span { start: n, limit };
    let _ = s.child.kill();
    let _ = s.child.wait();
    let args = ffmpeg_args(&s.input, &s.dir, s.sid, &s.plan, span);
    s.child = spawn_ffmpeg(&args, &s.dir, s.transcode)?;
    s.run = Run { span, frontier: n };
    Ok(())
}

/// The path of a segment of the session for `id`. When the playlist was published whole, waits for ffmpeg to write the segment and restarts it there when it is far from the segment.
pub(super) fn segment(id: &str, name: &str) -> Option<PathBuf> {
    let (sid, wanted) = parse_segment(name)?;
    let deadline = Instant::now() + SEGMENT_WAIT;
    let mut first = true;
    loop {
        {
            let mut h = hub();
            let s = h.sessions.get_mut(id)?;
            if s.sid != sid {
                return None;
            }
            s.last_used = Instant::now();
            let running = matches!(s.child.try_wait(), Ok(None));
            let path = s.dir.join(name);
            if path.is_file() {
                return Some(path);
            }
            let index = wanted?;
            if s.synth.is_none() || index >= s.total {
                return None;
            }
            if first {
                s.want = index;
                first = false;
            }
            while s.run.frontier < s.total && s.dir.join(segment_name(s.sid, s.run.frontier)).is_file() {
                s.run.frontier += 1;
            }
            let span = s.run.span;
            let in_run = running && index >= span.start && span.limit.is_none_or(|l| index < l) && index <= s.run.frontier + AHEAD_SEGMENTS;
            if !in_run {
                if s.want != index || restart_at(s, index).is_err() {
                    return None;
                }
            }
        }
        if Instant::now() >= deadline {
            return None;
        }
        std::thread::sleep(READY_POLL);
    }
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

    const MP4: &str = "mov,mp4,m4a,3gp,3g2,mj2";
    const WEBM: &str = "matroska,webm";

    fn probe_of(container: &str, video: Option<(&str, &str)>, audio: Option<&str>, duration: Option<f64>) -> Probe {
        Probe { container: container.into(), video: video.map(|(c, p)| VideoInfo { codec: c.into(), pix_fmt: p.into() }), audio: audio.map(String::from), duration }
    }

    fn plan_args(plan: &Plan, span: Span) -> Vec<String> {
        ffmpeg_args(Path::new("/r/a.ts"), Path::new("/t/s1"), 1, plan, span).iter().map(|a| a.to_string_lossy().into_owned()).collect()
    }

    fn has_pair(args: &[String], a: &str, b: &str) -> bool {
        args.windows(2).any(|w| w[0] == a && w[1] == b)
    }

    #[test]
    fn parses_streams_and_duration() {
        let v = json!({
            "streams": [
                { "codec_type": "video", "codec_name": "hevc", "pix_fmt": "yuv420p10le" },
                { "codec_type": "audio", "codec_name": "aac" }
            ],
            "format": { "duration": "12.5", "format_name": "mpegts" }
        });
        let p = parse_probe(&v);
        assert_eq!(p.video, Some(VideoInfo { codec: "hevc".into(), pix_fmt: "yuv420p10le".into() }));
        assert_eq!(p.audio.as_deref(), Some("aac"));
        assert_eq!(p.duration, Some(12.5));
        assert!(p.is_mpegts());
        assert!(!parse_probe(&json!({ "format": { "format_name": MP4 } })).is_mpegts());
        assert_eq!(parse_probe(&json!({})), Probe { container: String::new(), video: None, audio: None, duration: None });
        let cover = json!({ "streams": [{ "codec_type": "video", "codec_name": "mjpeg", "pix_fmt": "yuvj420p", "disposition": { "attached_pic": 1 } }] });
        assert_eq!(parse_probe(&cover).video, None);
    }

    #[test]
    fn pixel_formats_give_bit_depth_and_chroma() {
        assert_eq!(pix_parts("yuv420p"), (Some(8), Some("4:2:0")));
        assert_eq!(pix_parts("yuvj420p"), (Some(8), Some("4:2:0")));
        assert_eq!(pix_parts("yuv420p10le"), (Some(10), Some("4:2:0")));
        assert_eq!(pix_parts("yuv444p12be"), (Some(12), Some("4:4:4")));
        assert_eq!(pix_parts("yuv422p"), (Some(8), Some("4:2:2")));
        assert_eq!(pix_parts("nv12"), (Some(8), Some("4:2:0")));
        assert_eq!(pix_parts("gbrp"), (None, None));
        assert_eq!(pix_parts(""), (None, None));
    }

    #[test]
    fn media_types_name_everything_that_decides_playback() {
        let p = probe_of(MP4, Some(("hevc", "yuv420p10le")), Some("aac"), None);
        let kind = media_type(&p, Path::new("/r/a.mp4"), false);
        assert_eq!(kind.key, "hevc|10bit|420|aac|mp4");
        assert_eq!(kind.label, "HEVC \u{b7} 10-bit \u{b7} 4:2:0 \u{b7} AAC \u{b7} MP4");
        let live = media_type(&probe_of("mpegts", Some(("h264", "yuv420p")), Some("aac"), None), Path::new("/r/a.mp4"), true);
        assert_eq!(live.key, "h264|8bit|420|aac|mpeg-ts|live");
        assert!(live.label.ends_with("MPEG-TS \u{b7} Live"));
        let webm = media_type(&probe_of(WEBM, Some(("av1", "yuv420p")), None, None), Path::new("/r/a.webm"), false);
        assert_eq!(webm.key, "av1|8bit|420|noaudio|webm");
        assert!(webm.label.contains("No audio") && webm.label.contains("WebM"));
    }

    #[test]
    fn defaults_play_hevc_directly_and_stream_the_rest() {
        let direct = |p: &Probe| default_method(p, false);
        assert_eq!(direct(&probe_of(MP4, Some(("h264", "yuv420p")), Some("aac"), None)), Method::Direct);
        assert_eq!(direct(&probe_of(MP4, Some(("hevc", "yuv420p")), Some("aac"), None)), Method::Direct);
        assert_eq!(direct(&probe_of(MP4, Some(("hevc", "yuv420p10le")), Some("aac"), None)), Method::Direct);
        assert_eq!(direct(&probe_of(WEBM, Some(("vp9", "yuv420p")), Some("opus"), None)), Method::Direct);
        assert_eq!(direct(&probe_of(MP4, None, Some("aac"), None)), Method::Direct);
        assert_eq!(direct(&probe_of("mpegts", Some(("h264", "yuv420p")), Some("aac"), None)), Method::Copy);
        assert_eq!(direct(&probe_of(WEBM, Some(("h264", "yuv420p")), Some("aac"), None)), Method::Copy);
        assert_eq!(direct(&probe_of(MP4, Some(("h264", "yuv420p")), Some("ac3"), None)), Method::Copy);
        assert_eq!(direct(&probe_of(WEBM, Some(("av1", "yuv420p")), Some("opus"), None)), Method::Encode);
        assert_eq!(direct(&probe_of(MP4, Some(("h264", "yuv420p10le")), Some("aac"), None)), Method::Encode);
        assert_eq!(direct(&probe_of(MP4, Some(("hevc", "yuv444p")), Some("aac"), None)), Method::Encode);
        let live = |p: &Probe| default_method(p, true);
        assert_eq!(live(&probe_of(MP4, Some(("hevc", "yuv420p")), Some("aac"), None)), Method::Copy);
        assert_eq!(live(&probe_of(WEBM, Some(("vp9", "yuv420p")), Some("opus"), None)), Method::Copy);
        assert_eq!(live(&probe_of(WEBM, Some(("av1", "yuv420p")), Some("opus"), None)), Method::Encode);
    }

    #[test]
    fn copy_keeps_the_video_and_encode_never_does() {
        let hevc = probe_of("mpegts", Some(("hevc", "yuv420p10le")), Some("aac"), Some(60.0));
        let copy = make_plan(&hevc, false, Method::Copy).unwrap();
        assert!(copy.copy_video && copy.copy_audio && copy.fmp4 && copy.hvc1 && copy.aac_copy);
        let encode = make_plan(&hevc, false, Method::Encode).unwrap();
        assert!(!encode.copy_video && encode.copy_audio && !encode.fmp4 && !encode.hvc1);
        let h264 = make_plan(&probe_of("mpegts", Some(("h264", "yuv420p")), Some("aac"), None), false, Method::Copy).unwrap();
        assert!(h264.copy_video && !h264.fmp4 && !h264.hvc1);
        let opus = make_plan(&probe_of(WEBM, Some(("vp9", "yuv420p")), Some("opus"), None), true, Method::Copy).unwrap();
        assert!(opus.copy_video && opus.copy_audio && opus.fmp4 && !opus.aac_copy);
        let ac3 = make_plan(&probe_of(MP4, Some(("h264", "yuv420p")), Some("ac3"), None), false, Method::Copy).unwrap();
        assert!(ac3.copy_video && !ac3.copy_audio);
        let odd = make_plan(&probe_of(MP4, Some(("mpeg4", "yuv420p")), Some("aac"), None), false, Method::Copy).unwrap();
        assert!(!odd.copy_video);
        assert_eq!(make_plan(&probe_of(MP4, None, None, None), false, Method::Copy), None);
    }

    #[test]
    fn only_a_finished_encode_gets_a_full_playlist_up_front() {
        let hevc = probe_of(MP4, Some(("hevc", "yuv420p")), Some("aac"), Some(3600.0));
        assert!(make_plan(&hevc, false, Method::Encode).unwrap().synthetic());
        assert!(!make_plan(&hevc, true, Method::Encode).unwrap().synthetic());
        assert!(!make_plan(&hevc, false, Method::Copy).unwrap().synthetic());
        let unknown = probe_of(MP4, Some(("hevc", "yuv420p")), Some("aac"), None);
        assert!(!make_plan(&unknown, false, Method::Encode).unwrap().synthetic());
    }

    #[test]
    fn synthetic_playlist_lists_every_segment() {
        let text = String::from_utf8(synthetic_playlist(7, 5.0)).unwrap();
        assert!(text.contains("#EXT-X-PLAYLIST-TYPE:VOD"));
        assert!(text.contains("seg7_00000.ts") && text.contains("seg7_00002.ts"));
        assert!(!text.contains("seg7_00003.ts"));
        assert!(text.contains("#EXTINF:1.000,\nseg7_00002.ts"));
        assert!(text.ends_with("#EXT-X-ENDLIST\n"));
        assert!(String::from_utf8(synthetic_playlist(1, 0.0)).unwrap().contains("seg1_00000.ts"));
    }

    #[test]
    fn args_follow_growing_files_and_pick_codecs() {
        let copy = make_plan(&probe_of("mpegts", Some(("h264", "yuv420p")), Some("aac"), None), true, Method::Copy).unwrap();
        let a = plan_args(&copy, WHOLE);
        assert!(has_pair(&a, "-follow", "1"));
        assert!(has_pair(&a, "-c:v", "copy"));
        assert!(has_pair(&a, "-c:a", "copy"));
        assert!(!a.iter().any(|x| x == "-bsf:a" || x == "-tag:v"));
        assert!(a.iter().any(|x| x.ends_with("seg1_%05d.ts")));
        let enc = make_plan(&probe_of(MP4, Some(("av1", "yuv420p")), Some("opus"), Some(90.0)), false, Method::Encode).unwrap();
        let a = plan_args(&enc, WHOLE);
        assert!(!a.iter().any(|x| x == "-follow" || x == "-ss"));
        assert!(has_pair(&a, "-preset", "ultrafast"));
        assert!(has_pair(&a, "-c:a", "aac"));
    }

    #[test]
    fn copied_hevc_is_tagged_and_its_aac_is_fixed_for_mp4() {
        let hevc = make_plan(&probe_of("mpegts", Some(("hevc", "yuv420p")), Some("aac"), None), false, Method::Copy).unwrap();
        let a = plan_args(&hevc, WHOLE);
        assert!(has_pair(&a, "-tag:v", "hvc1"));
        assert!(has_pair(&a, "-bsf:a", "aac_adtstoasc"));
        assert!(has_pair(&a, "-hls_segment_type", "fmp4"));
        assert!(a.iter().any(|x| x.ends_with("seg1_%05d.m4s")));
    }

    #[test]
    fn a_restart_seeks_and_numbers_its_segments() {
        let plan = make_plan(&probe_of(MP4, Some(("av1", "yuv420p")), Some("aac"), Some(300.0)), false, Method::Encode).unwrap();
        let a = plan_args(&plan, Span { start: 20, limit: Some(25) });
        assert!(has_pair(&a, "-ss", "40"));
        assert!(has_pair(&a, "-t", "10"));
        assert!(has_pair(&a, "-start_number", "20"));
        assert!(has_pair(&a, "-output_ts_offset", "40"));
        let first = plan_args(&plan, WHOLE);
        assert!(!first.iter().any(|x| x == "-ss" || x == "-t" || x == "-start_number"));
    }

    #[test]
    fn growing_playlists_start_at_zero() {
        let live = b"#EXTM3U\n#EXT-X-VERSION:6\n#EXTINF:2.0,\nseg1_00000.ts\n";
        assert!(String::from_utf8(with_start_at_zero(live)).unwrap().starts_with("#EXTM3U\n#EXT-X-START:TIME-OFFSET=0\n"));
        let done = b"#EXTM3U\n#EXTINF:2.0,\nseg1_00000.ts\n#EXT-X-ENDLIST\n";
        assert_eq!(with_start_at_zero(done), done.to_vec());
    }

    #[test]
    fn segment_names_are_checked() {
        assert_eq!(parse_segment("seg12_00034.ts"), Some((12, Some(34))));
        assert_eq!(parse_segment("seg12_00034.m4s"), Some((12, Some(34))));
        assert_eq!(parse_segment("seg12_init.mp4"), Some((12, None)));
        assert_eq!(parse_segment("seg12_init.mp4.tmp"), None);
        assert_eq!(parse_segment("seg12_00034.ts.tmp"), None);
        assert_eq!(parse_segment("../seg1_00001.ts"), None);
        assert_eq!(parse_segment("seg_00001.ts"), None);
        assert_eq!(parse_segment("index.m3u8"), None);
    }
}
