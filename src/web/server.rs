//! The HTTP listener: authentication, routing and the JSON/media API for legacy and Next.js Web UIs.

use super::auth::{self, Sessions, SESSION_TTL};
use super::page::{INDEX_HTML, MANIFEST_JSON};
use super::state::Shared;
use crate::api::{now_secs, CheckPriority, SiteKey};
use crate::policy::posts::{Post, PostState, PostsCommand, Preset};
use crate::policy::{PolicyClient, PolicyCommand};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

const MAX_USERNAME: usize = 100;
const MAX_INFLIGHT: usize = 32;
const MAX_MEDIA_INFLIGHT: usize = 8;
const MEDIA_PREFIX: &str = "/api/posts/media/";
const FILES_MEDIA_PREFIX: &str = "/api/files/media/";
const FILES_HLS_PREFIX: &str = "/api/files/hls/";
const FILES_PLAY_PREFIX: &str = "/api/files/play/";
const POSTS_HLS_PREFIX: &str = "/api/posts/hls/";
const POSTS_PLAY_PREFIX: &str = "/api/posts/play/";
const SECURITY_HEADERS: [(&str, &str); 3] =
    [("X-Frame-Options", "DENY"), ("Content-Security-Policy", "frame-ancestors 'none'"), ("Referrer-Policy", "no-referrer")];

/// Selects which surface a listener serves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerMode {
    /// Built-in mobile HTML page for Livestreams.
    Legacy,
    /// JSON + media API for the mirrored Next.js Web GUI (Livestreams, Posts and Files).
    NextGui,
}

/// The session cookie name; each listener has its own so both can share one host.
fn cookie_name(mode: ServerMode) -> &'static str {
    match mode {
        ServerMode::Legacy => "jj_dlp_session",
        ServerMode::NextGui => "jj_dlp_gui_session",
    }
}

/// The Set-Cookie value that starts a session.
fn session_cookie(mode: ServerMode, token: &str) -> String {
    format!("{}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={SESSION_TTL}", cookie_name(mode))
}

/// The largest JSON request body a listener accepts.
fn max_body(mode: ServerMode) -> usize {
    match mode {
        ServerMode::Legacy => 4_096,
        ServerMode::NextGui => 65_536,
    }
}

/// Everything a request handler needs.
pub struct Ctx {
    pub mode: ServerMode,
    pub shared: Arc<Shared>,
    pub sessions: Arc<Sessions>,
    pub user: String,
    pub pass_hash: String,
    pub client: PolicyClient,
}

/// A running listener that stops when `stop` is set.
pub struct Listener {
    stop: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

impl Listener {
    /// Stops accepting connections and waits for the listener to close.
    pub fn stop(self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.thread.join();
    }
}

/// Decrements the in-flight count when a request thread ends.
struct Inflight(Arc<AtomicUsize>);

impl Drop for Inflight {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Binds every interface on `port` and serves requests on background threads.
pub fn spawn(port: u16, ctx: Ctx) -> Result<Listener, String> {
    let server = Server::http(("0.0.0.0", port)).map_err(|e| e.to_string())?;
    let name = match ctx.mode {
        ServerMode::Legacy => "web-ui",
        ServerMode::NextGui => "web-next-ui",
    };
    let ctx = Arc::new(ctx);
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let inflight = Arc::new(AtomicUsize::new(0));
    let media_inflight = Arc::new(AtomicUsize::new(0));
    let thread = std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            while !flag.load(Ordering::Relaxed) {
                match server.recv_timeout(Duration::from_millis(250)) {
                    Ok(Some(req)) => {
                        let (pool, limit) =
                            if is_media_url(req.url()) { (&media_inflight, MAX_MEDIA_INFLIGHT) } else { (&inflight, MAX_INFLIGHT) };
                        if pool.load(Ordering::Relaxed) >= limit {
                            let _ = req.respond(Response::empty(503));
                            continue;
                        }
                        pool.fetch_add(1, Ordering::Relaxed);
                        let guard = Inflight(pool.clone());
                        let ctx = ctx.clone();
                        std::thread::spawn(move || {
                            let _guard = guard;
                            handle(req, &ctx);
                        });
                    }
                    Ok(None) => {}
                    Err(_) => break,
                }
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(Listener { stop, thread })
}

/// True for the URLs that stream media files and share the smaller connection pool.
fn is_media_url(url: &str) -> bool {
    url.starts_with(MEDIA_PREFIX) || url.starts_with(FILES_MEDIA_PREFIX) || url.starts_with(FILES_HLS_PREFIX) || url.starts_with(POSTS_HLS_PREFIX)
}

fn header_of(req: &Request, name: &str) -> Option<String> {
    req.headers().iter().find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name)).map(|h| h.value.as_str().to_string())
}

fn send(req: Request, status: u16, body: Vec<u8>, content_type: &str, extra: &[(&str, String)]) {
    let mut resp = Response::from_data(body).with_status_code(status);
    let fixed = [("Content-Type", content_type), ("Cache-Control", "no-store"), ("X-Content-Type-Options", "nosniff")];
    for (k, v) in fixed.into_iter().chain(SECURITY_HEADERS).chain(extra.iter().map(|(k, v)| (*k, v.as_str()))) {
        if let Ok(h) = Header::from_bytes(k.as_bytes(), v.as_bytes()) {
            resp.add_header(h);
        }
    }
    let _ = req.respond(resp);
}

fn send_json(req: Request, status: u16, value: Value) {
    send(req, status, value.to_string().into_bytes(), "application/json", &[]);
}

fn send_json_with(req: Request, status: u16, value: Value, extra: &[(&str, String)]) {
    send(req, status, value.to_string().into_bytes(), "application/json", extra);
}

fn json_error(req: Request, status: u16, message: &str) {
    send_json(req, status, json!({ "ok": false, "error": message }));
}

fn require_auth(req: Request) {
    send(req, 401, Vec::new(), "text/plain", &[("WWW-Authenticate", "Basic realm=\"jj-dlp\"".to_string())]);
}

/// The session token in a Cookie header value.
fn session_token(cookie: &str, name: &str) -> Option<String> {
    cookie.split(';').find_map(|part| part.trim().strip_prefix(&format!("{name}=")).map(str::to_string))
}

/// Whether an Origin or Referer value names the same host as the Host header; blank passes.
fn same_origin(host: &str, origin: &str) -> bool {
    if origin.is_empty() {
        return true;
    }
    let rest = origin.split_once("://").map_or(origin, |(_, r)| r);
    rest.split('/').next().unwrap_or("") == host
}

/// Only letters, digits and `_ - . @`, so the name cannot alter the stream URL.
fn valid_username(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_USERNAME
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '@'))
}

fn handle(mut req: Request, ctx: &Ctx) {
    let path = req.url().split('?').next().unwrap_or("").to_string();
    let method = req.method().clone();
    let ip = req.remote_addr().map(|a| a.ip().to_string()).unwrap_or_default();
    let auth_header = header_of(&req, "authorization");
    let cookie = header_of(&req, "cookie");
    let host = header_of(&req, "host").unwrap_or_default();
    let origin = header_of(&req, "origin").or_else(|| header_of(&req, "referer")).unwrap_or_default();
    let range_header = header_of(&req, "range");
    let body_len = req.body_length();

    let has_session = cookie.as_deref().and_then(|c| session_token(c, cookie_name(ctx.mode))).is_some_and(|t| ctx.sessions.validate(&t));
    let basic_ok = !has_session
        && auth_header
            .as_deref()
            .and_then(auth::parse_basic)
            .is_some_and(|(u, p)| auth::check_login(&u, &p, &ctx.user, &ctx.pass_hash));
    if !has_session && !basic_ok {
        return require_auth(req);
    }

    match ctx.mode {
        ServerMode::Legacy => match (method, path.as_str()) {
            (Method::Get, "/" | "/index.html") => {
                let mut extra = Vec::new();
                if !has_session {
                    if let Some(token) = ctx.sessions.create() {
                        extra.push(("Set-Cookie", session_cookie(ctx.mode, &token)));
                    }
                }
                send(req, 200, INDEX_HTML.as_bytes().to_vec(), "text/html; charset=utf-8", &extra);
            }
            (Method::Get, "/manifest.json") => send(req, 200, MANIFEST_JSON.as_bytes().to_vec(), "application/manifest+json", &[]),
            (Method::Get, "/api/status") => send_json(req, 200, status_json(&ctx.shared)),
            (Method::Post, "/api/streamer") => {
                if !same_origin(&host, &origin) {
                    return json_error(req, 403, "cross-origin request rejected");
                }
                let payload = match read_json_body(&mut req, body_len, max_body(ctx.mode)) {
                    Ok(v) => v,
                    Err((status, message)) => return json_error(req, status, message),
                };
                match streamer_action(ctx, &payload, &ip) {
                    Ok(message) => send_json(req, 200, json!({ "ok": true, "message": message })),
                    Err((status, message)) => json_error(req, status, &message),
                }
            }
            _ => send(req, 404, b"not found".to_vec(), "text/plain", &[]),
        },
        ServerMode::NextGui => match (method, path.as_str()) {
            (Method::Get, "/api/posts/health") => {
                send_json(req, 200, json!({
                    "ok": true,
                    "app": "jj-dlp-next-api",
                    "version": 1,
                    "static_ready": super::next_static_ready(),
                }));
            }
            (Method::Get, "/api/posts/status") => {
                let mut extra = Vec::new();
                if !has_session {
                    if let Some(token) = ctx.sessions.create() {
                        extra.push(("Set-Cookie", session_cookie(ctx.mode, &token)));
                    }
                }
                send_json_with(req, 200, posts_status_json(&ctx.shared), &extra);
            }
            (Method::Post, "/api/posts/action") => {
                if !same_origin(&host, &origin) {
                    return json_error(req, 403, "cross-origin request rejected");
                }
                let payload = match read_json_body(&mut req, body_len, max_body(ctx.mode)) {
                    Ok(v) => v,
                    Err((status, message)) => return json_error(req, status, message),
                };
                match posts_action(ctx, &payload, &ip) {
                    Ok(message) => send_json(req, 200, json!({ "ok": true, "message": message })),
                    Err((status, message)) => json_error(req, status, &message),
                }
            }
            (Method::Get, "/api/live/status") => {
                let mut extra = Vec::new();
                if !has_session {
                    if let Some(token) = ctx.sessions.create() {
                        extra.push(("Set-Cookie", session_cookie(ctx.mode, &token)));
                    }
                }
                send_json_with(req, 200, super::live::live_status_json(&ctx.shared), &extra);
            }
            (Method::Post, "/api/live/action") => {
                if !same_origin(&host, &origin) {
                    return json_error(req, 403, "cross-origin request rejected");
                }
                let payload = match read_json_body(&mut req, body_len, max_body(ctx.mode)) {
                    Ok(v) => v,
                    Err((status, message)) => return json_error(req, status, message),
                };
                match super::live::live_action(ctx, &payload, &ip) {
                    Ok(message) => send_json(req, 200, json!({ "ok": true, "message": message })),
                    Err((status, message)) => json_error(req, status, &message),
                }
            }
            (Method::Get, "/api/files/list") => {
                let mut extra = Vec::new();
                if !has_session {
                    if let Some(token) = ctx.sessions.create() {
                        extra.push(("Set-Cookie", session_cookie(ctx.mode, &token)));
                    }
                }
                send_json_with(req, 200, super::files::list_json(&ctx.shared), &extra);
            }
            (Method::Post, "/api/files/action") => {
                if !same_origin(&host, &origin) {
                    return json_error(req, 403, "cross-origin request rejected");
                }
                let payload = match read_json_body(&mut req, body_len, max_body(ctx.mode)) {
                    Ok(v) => v,
                    Err((status, message)) => return json_error(req, status, message),
                };
                match super::files::files_action(ctx, &payload, &ip) {
                    Ok(message) => send_json(req, 200, json!({ "ok": true, "message": message })),
                    Err((status, message)) => json_error(req, status, &message),
                }
            }
            (Method::Get, p) if p.starts_with(FILES_MEDIA_PREFIX) => {
                let id = p.strip_prefix(FILES_MEDIA_PREFIX).unwrap_or("");
                let Some(file) = super::files::resolve(&ctx.shared, id) else {
                    return send(req, 404, b"media file not found".to_vec(), "text/plain", &[]);
                };
                let mime = mime_for_path(&file);
                serve_file(req, &file, mime, range_header.as_deref());
            }
            (Method::Get, p) if p.starts_with(FILES_PLAY_PREFIX) => {
                let id = p.strip_prefix(FILES_PLAY_PREFIX).unwrap_or("");
                send_play_info(req, super::files::resolve(&ctx.shared, id));
            }
            (Method::Get, p) if p.starts_with(POSTS_PLAY_PREFIX) => {
                let id = percent_decode(p.strip_prefix(POSTS_PLAY_PREFIX).unwrap_or(""));
                send_play_info(req, post_file(&ctx.shared, &id));
            }
            (Method::Get, p) if p.starts_with(FILES_HLS_PREFIX) => {
                let rest = p.strip_prefix(FILES_HLS_PREFIX).unwrap_or("");
                serve_hls(req, rest, "files", &|id| super::files::resolve(&ctx.shared, id));
            }
            (Method::Get, p) if p.starts_with(POSTS_HLS_PREFIX) => {
                let rest = p.strip_prefix(POSTS_HLS_PREFIX).unwrap_or("");
                serve_hls(req, rest, "posts", &|id| post_file(&ctx.shared, id));
            }
            (Method::Post, "/api/hls/stop") => {
                if !same_origin(&host, &origin) {
                    return json_error(req, 403, "cross-origin request rejected");
                }
                let payload = match read_json_body(&mut req, body_len, max_body(ctx.mode)) {
                    Ok(v) => v,
                    Err((status, message)) => return json_error(req, status, message),
                };
                let scope = payload.get("scope").and_then(Value::as_str).unwrap_or("");
                let id = payload.get("id").and_then(Value::as_str).unwrap_or("");
                let method = payload.get("method").and_then(Value::as_str).and_then(super::hls::Method::parse_stream);
                let Some(method) = method.filter(|_| matches!(scope, "files" | "posts") && !id.is_empty()) else {
                    return json_error(req, 400, "bad request");
                };
                super::hls::stop(&format!("{scope}:{id}:{}", method.as_str()));
                send_json(req, 200, json!({ "ok": true }));
            }
            (Method::Get, p) if p.starts_with("/api/posts/thumb/") => {
                let raw_id = p.strip_prefix("/api/posts/thumb/").unwrap_or("");
                let id = percent_decode(raw_id);
                let path = {
                    let snap = ctx.shared.lock();
                    snap.posts.iter().find(|post| post.id == id).map(Post::thumb_path)
                };
                let Some(thumb) = path.filter(|f| f.is_file()) else {
                    return send(req, 404, b"thumbnail not found".to_vec(), "text/plain", &[]);
                };
                serve_file(req, &thumb, "image/jpeg", None);
            }
            (Method::Get, p) if p.starts_with("/api/posts/media/") => {
                let raw_id = p.strip_prefix("/api/posts/media/").unwrap_or("");
                let id = percent_decode(raw_id);
                let Some(path) = post_file(&ctx.shared, &id) else {
                    return send(req, 404, b"media file not found".to_vec(), "text/plain", &[]);
                };
                let mime = mime_for_path(&path);
                serve_file(req, &path, mime, range_header.as_deref());
            }
            (Method::Get, p) => {
                let mut extra = Vec::new();
                if !has_session && (p == "/" || p == "/index.html") {
                    if let Some(token) = ctx.sessions.create() {
                        extra.push(("Set-Cookie", session_cookie(ctx.mode, &token)));
                    }
                }
                serve_next_static(req, p, &extra);
            }
            _ => send(req, 404, b"not found".to_vec(), "text/plain", &[]),
        },
    }
}

/// The saved file of a post, if it exists.
fn post_file(shared: &Shared, id: &str) -> Option<PathBuf> {
    let snap = shared.lock();
    snap.posts.iter().find(|post| post.id == id).and_then(|post| post.file.clone()).map(PathBuf::from).filter(|f| f.is_file())
}

/// Answers a play-info request: how the player should play the file, found with ffprobe.
fn send_play_info(req: Request, path: Option<PathBuf>) {
    let Some(path) = path else {
        return send(req, 404, b"media file not found".to_vec(), "text/plain", &[]);
    };
    let info = super::hls::play_info(&path);
    send_json(
        req,
        200,
        json!({
            "method": info.method.as_str(),
            "growing": info.growing,
            "duration": info.duration,
            "can_copy": info.can_copy,
            "media": { "key": info.media_key, "label": info.media_label },
        }),
    );
}

/// Serves the playlist or a segment of a stream; `rest` is `<id>/<method>/<name>` and `scope` names the kind of id.
fn serve_hls(req: Request, rest: &str, scope: &str, resolve: &dyn Fn(&str) -> Option<PathBuf>) {
    let mut parts = rest.splitn(3, '/');
    let (Some(raw_id), Some(raw_method), Some(name)) = (parts.next(), parts.next(), parts.next()) else {
        return send(req, 404, b"not found".to_vec(), "text/plain", &[]);
    };
    let Some(method) = super::hls::Method::parse_stream(raw_method) else {
        return send(req, 404, b"not found".to_vec(), "text/plain", &[]);
    };
    let id = percent_decode(raw_id);
    let key = format!("{scope}:{id}:{}", method.as_str());
    if name == "index.m3u8" {
        let Some(path) = resolve(&id) else {
            return send(req, 404, b"media file not found".to_vec(), "text/plain", &[]);
        };
        match super::hls::playlist(&key, &path, method) {
            Ok(body) => send(req, 200, body, "application/vnd.apple.mpegurl", &[]),
            Err((status, message)) => send(req, status, message.into_bytes(), "text/plain; charset=utf-8", &[]),
        }
    } else if let Some(file) = super::hls::segment(&key, name) {
        serve_file(req, &file, super::hls::segment_mime(name), None);
    } else {
        send(req, 404, b"segment not found".to_vec(), "text/plain", &[]);
    }
}

fn safe_rel_path(raw_path: &str) -> Option<PathBuf> {
    let decoded = percent_decode(raw_path);
    if decoded.contains('\0') || decoded.contains('\\') {
        return None;
    }
    let rel = decoded.trim_start_matches('/');
    let mut out = PathBuf::new();
    for comp in Path::new(rel).components() {
        match comp {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(out)
}

fn resolve_static_target(root: &Path, req_path: &str) -> Option<(PathBuf, u16)> {
    let canon_root = root.canonicalize().ok()?;
    let rel = safe_rel_path(req_path)?;
    if rel.as_os_str().is_empty() {
        let index = root.join("index.html");
        let canon = index.canonicalize().ok()?;
        return (canon.starts_with(&canon_root) && canon.is_file()).then_some((canon, 200));
    }

    let direct = root.join(&rel);
    let mut html_candidate = direct.clone().into_os_string();
    html_candidate.push(".html");
    let candidates = [direct.clone(), PathBuf::from(html_candidate), direct.join("index.html")];

    for cand in candidates {
        if cand.is_file() {
            if let Ok(canon) = cand.canonicalize() {
                if canon.starts_with(&canon_root) {
                    return Some((canon, 200));
                }
            }
        }
    }

    if !req_path.starts_with("/_next/") {
        let not_found = root.join("404.html");
        if not_found.is_file() {
            if let Ok(canon) = not_found.canonicalize() {
                if canon.starts_with(&canon_root) {
                    return Some((canon, 404));
                }
            }
        }
    }
    None
}

fn serve_next_static(req: Request, req_path: &str, extra: &[(&str, String)]) {
    let Some(root) = super::next_web_dir() else {
        if req_path == "/" || req_path == "/index.html" {
            let html = r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>jj-dlp Web UI</title><style>body{font-family:system-ui,sans-serif;background:#0b0f17;color:#e5edf7;margin:0;padding:24px;line-height:1.5}main{max-width:560px;margin:40px auto;background:#131a26;border:1px solid #263248;border-radius:14px;padding:20px}code{background:#090d14;padding:2px 6px;border-radius:6px}</style></head><body><main><h2>jj-dlp Next.js Web UI API is running</h2><p>Static web bundle not found on this PC yet.</p><p>Build the Next.js app with <code>npm run build</code> and copy the generated <code>out/</code> folder contents into <code>bin/web-gui/</code> next to the <code>jj-dlp</code> executable, then refresh this page.</p></main></body></html>"#;
            return send(req, 200, html.as_bytes().to_vec(), "text/html; charset=utf-8", extra);
        }
        return send(req, 404, b"static web bundle not found".to_vec(), "text/plain", &[]);
    };

    let Some((target, status)) = resolve_static_target(&root, req_path) else {
        return send(req, 404, b"not found".to_vec(), "text/plain", &[]);
    };
    let Ok(file) = File::open(&target) else {
        return send(req, 404, b"not found".to_vec(), "text/plain", &[]);
    };

    let mime = mime_for_path(&target);
    let cache = if req_path.starts_with("/_next/static/") {
        "private, max-age=31536000, immutable"
    } else if mime.starts_with("text/html") {
        "no-store"
    } else {
        "private, max-age=3600"
    };

    let mut resp = Response::from_file(file).with_status_code(status);
    let fixed = [
        ("Content-Type", mime),
        ("Cache-Control", cache),
        ("X-Content-Type-Options", "nosniff"),
    ];
    for (k, v) in fixed.into_iter().chain(SECURITY_HEADERS).chain(extra.iter().map(|(k, v)| (*k, v.as_str()))) {
        if let Ok(h) = Header::from_bytes(k.as_bytes(), v.as_bytes()) {
            resp.add_header(h);
        }
    }
    let _ = req.respond(resp);
}

/// Reads a JSON body of at most `max` bytes, or the status and message to reject it with.
fn read_json_body(req: &mut Request, body_len: Option<usize>, max: usize) -> Result<Value, (u16, &'static str)> {
    let len = match body_len {
        Some(n) if n > max => return Err((413, "request body too large")),
        Some(n) if n > 0 => n,
        _ => return Err((400, "missing request body")),
    };
    let mut raw = Vec::with_capacity(len);
    if req.as_reader().take(max as u64).read_to_end(&mut raw).is_err() {
        return Err((400, "unreadable request body"));
    }
    serde_json::from_slice::<Value>(&raw).map_err(|_| (400, "invalid JSON"))
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(b) = u8::from_str_radix(hex, 16) {
                    out.push(b);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn mime_for_path(path: &Path) -> &'static str {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "webmanifest" => "application/manifest+json; charset=utf-8",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "txt" | "map" => "text/plain; charset=utf-8",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mkv" => "video/x-matroska",
        "ts" | "m2ts" | "mts" => "video/mp2t",
        "flv" => "video/x-flv",
        "avi" => "video/x-msvideo",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "aac" => "audio/aac",
        "ogg" | "opus" => "audio/ogg",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "avif" => "image/avif",
        _ => "application/octet-stream",
    }
}

fn parse_range(header: &str, total: u64) -> Option<(u64, u64)> {
    let spec = header.strip_prefix("bytes=")?.split(',').next()?.trim();
    let (start_s, end_s) = spec.split_once('-')?;
    if start_s.is_empty() {
        let suffix = end_s.parse::<u64>().ok()?.min(total);
        if suffix == 0 {
            return None;
        }
        Some((total - suffix, total - 1))
    } else {
        let start = start_s.parse::<u64>().ok()?;
        if start >= total {
            return None;
        }
        let end = if end_s.is_empty() { total - 1 } else { end_s.parse::<u64>().ok()?.min(total - 1) };
        (start <= end).then_some((start, end))
    }
}

fn serve_file(req: Request, path: &Path, content_type: &str, range_header: Option<&str>) {
    let Ok(mut file) = File::open(path) else {
        return send(req, 404, b"file unavailable".to_vec(), "text/plain", &[]);
    };
    let Ok(meta) = file.metadata() else {
        return send(req, 500, b"cannot read file metadata".to_vec(), "text/plain", &[]);
    };
    let total = meta.len();
    if let Some(range) = range_header.and_then(|h| parse_range(h, total)) {
        let (start, end) = range;
        let len = end - start + 1;
        if file.seek(SeekFrom::Start(start)).is_err() {
            return send(req, 500, b"seek failed".to_vec(), "text/plain", &[]);
        }
        let mut headers = Vec::new();
        for (k, v) in [
            ("Content-Type", content_type.to_string()),
            ("Accept-Ranges", "bytes".to_string()),
            ("Content-Range", format!("bytes {start}-{end}/{total}")),
            ("Content-Length", len.to_string()),
            ("X-Content-Type-Options", "nosniff".to_string()),
            ("Cache-Control", "private, max-age=30".to_string()),
        ] {
            if let Ok(h) = Header::from_bytes(k.as_bytes(), v.as_bytes()) {
                headers.push(h);
            }
        }
        for (k, v) in SECURITY_HEADERS {
            if let Ok(h) = Header::from_bytes(k.as_bytes(), v.as_bytes()) {
                headers.push(h);
            }
        }
        let resp = Response::new(StatusCode(206), headers, file.take(len), Some(len as usize), None);
        let _ = req.respond(resp);
        return;
    }

    let mut resp = Response::from_file(file).with_status_code(200);
    for (k, v) in [
        ("Content-Type", content_type.to_string()),
        ("Accept-Ranges", "bytes".to_string()),
        ("X-Content-Type-Options", "nosniff".to_string()),
        ("Cache-Control", "private, max-age=30".to_string()),
    ] {
        if let Ok(h) = Header::from_bytes(k.as_bytes(), v.as_bytes()) {
            resp.add_header(h);
        }
    }
    for (k, v) in SECURITY_HEADERS {
        if let Ok(h) = Header::from_bytes(k.as_bytes(), v.as_bytes()) {
            resp.add_header(h);
        }
    }
    let _ = req.respond(resp);
}

/// The streamer lists and log lines in the shape the legacy page reads.
fn status_json(shared: &Shared) -> Value {
    let snap = shared.lock();
    let now = now_secs();
    let sites: Vec<Value> = snap
        .sites
        .iter()
        .map(|site| {
            let mut rows: Vec<_> = snap
                .streamers
                .iter()
                .filter(|s| s.site_id == site.id)
                .map(|s| (s, snap.statuses.get(&s.id).copied().unwrap_or_default()))
                .collect();
            rows.sort_by_key(|(s, st)| (!s.enabled, !st.recording, !(s.enabled && st.live), s.name.to_lowercase()));
            let streamers: Vec<Value> = rows
                .iter()
                .map(|(s, st)| {
                    let live = s.enabled && st.live;
                    let duration = snap.live_since.get(&s.id).filter(|_| live || st.recording).map(|t| now.saturating_sub(*t));
                    json!({
                        "id": s.id,
                        "name": s.name,
                        "live": live,
                        "recording": st.recording,
                        "disabled": !s.enabled,
                        "duration_s": duration,
                    })
                })
                .collect();
            json!({
                "id": site.id,
                "name": site.name,
                "can_add": !site.url_template.trim().is_empty(),
                "streamers": streamers,
            })
        })
        .collect();
    json!({ "generated_at": now, "sites": sites, "log": snap.log.iter().collect::<Vec<_>>() })
}

fn post_state_str(s: PostState) -> &'static str {
    match s {
        PostState::Remote => "Remote",
        PostState::Queued => "Queued",
        PostState::Downloading => "Downloading",
        PostState::Ready => "Ready",
        PostState::Failed => "Failed",
        PostState::Removed => "Removed",
    }
}

/// The URL when it is http(s), else an empty string.
fn http_url_or_empty(url: &str) -> &str {
    let url = url.trim();
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        url
    } else {
        ""
    }
}

/// Full Posts status snapshot in the shape the Next.js GUI consumes.
fn posts_status_json(shared: &Shared) -> Value {
    let snap = shared.lock();
    let now = now_secs();
    let mut live_sites = snap.posts_cfg.sites.iter().filter(|s| s.has_enabled_accounts()).peekable();
    let all_paused = live_sites.peek().is_some() && live_sites.all(|s| s.paused);

    let sites: Vec<Value> = snap
        .posts_cfg
        .sites
        .iter()
        .map(|site| {
            let accounts: Vec<Value> = site
                .accounts
                .iter()
                .map(|a| {
                    let key = (site.id, a.name.clone());
                    json!({
                        "name": a.name,
                        "url": http_url_or_empty(&a.url),
                        "enabled": a.enabled,
                        "baselined": a.baselined,
                        "priority": a.priority.to_string(),
                        "tikwm": a.tikwm,
                        "checking": snap.posts_checking_accounts.contains(&key),
                        "waiting_holder": snap.posts_waiting.get(&key),
                        "error": snap.posts_errors.get(&key),
                    })
                })
                .collect();
            json!({
                "id": site.id,
                "name": site.name,
                "site_key": site.site_key,
                "paused": site.paused,
                "use_tikwm": site.use_tikwm,
                "checking": snap.posts_checking.contains(&site.id),
                "next_check_at": snap.posts_next_checks.get(&site.id),
                "intervals": {
                    "Highest": site.interval_for(CheckPriority::Highest),
                    "High": site.interval_for(CheckPriority::High),
                    "Normal": site.interval_for(CheckPriority::Normal),
                    "Low": site.interval_for(CheckPriority::Low),
                    "Lowest": site.interval_for(CheckPriority::Lowest),
                },
                "accounts": accounts,
            })
        })
        .collect();

    let mut add_options = Vec::new();
    let mut seen_site_ids = HashSet::new();
    for preset in Preset::NAMED.into_iter().filter(|p| !p.is_disabled()) {
        let name = preset.label();
        let slug = preset.site_key().map(|k| k.slug()).unwrap_or("");
        if let Some(site) = snap.posts_cfg.sites.iter().find(|s| s.name.trim().eq_ignore_ascii_case(name)) {
            seen_site_ids.insert(site.id);
            add_options.push(json!({
                "kind": "site",
                "site_id": site.id,
                "name": site.name,
                "site_key": if site.site_key.is_empty() { slug } else { &site.site_key },
            }));
        } else {
            add_options.push(json!({
                "kind": "preset",
                "preset": slug,
                "name": name,
                "site_key": slug,
            }));
        }
    }
    for site in &snap.posts_cfg.sites {
        if !seen_site_ids.contains(&site.id) {
            add_options.push(json!({
                "kind": "site",
                "site_id": site.id,
                "name": site.name,
                "site_key": site.site_key,
            }));
        }
    }

    let posts: Vec<Value> = snap
        .posts
        .iter()
        .filter(|p| p.state != PostState::Removed)
        .map(|p| {
            let site = snap.posts_cfg.site(p.site_id);
            let has_media = p.file.as_ref().is_some_and(|f| Path::new(f).is_file());
            let has_thumb = p.has_thumb && p.thumb_path().is_file();
            json!({
                "id": p.id,
                "site_id": p.site_id,
                "site_name": site.map_or("Site", |s| s.name.as_str()),
                "site_key": site.map_or("", |s| s.site_key.as_str()),
                "account": p.account,
                "title": p.title,
                "url": http_url_or_empty(&p.url),
                "posted_at": p.posted_at,
                "duration": p.duration,
                "found_at": p.found_at,
                "has_thumb": has_thumb,
                "has_media": has_media,
                "state": post_state_str(p.state),
                "error": p.error,
                "attempts": p.attempts,
                "viewed": p.viewed,
                "opened_at": p.opened_at,
                "starred": p.starred,
                "photo": p.photo,
                "num": p.num,
                "hq": p.hq,
                "hq_want": p.hq_want,
                "wait_until": p.wait_until,
            })
        })
        .collect();

    json!({
        "generated_at": now,
        "all_paused": all_paused,
        "sites": sites,
        "add_options": add_options,
        "posts": posts,
        "notices": snap.posts_notices.iter().collect::<Vec<_>>(),
        "log": snap.log.iter().rev().collect::<Vec<_>>(),
    })
}

pub(super) type ActionError = (u16, String);

pub(super) fn bad(status: u16, message: impl Into<String>) -> ActionError {
    (status, message.into())
}

pub(super) fn parse_priority(raw: &str) -> Option<CheckPriority> {
    match raw {
        "Highest" => Some(CheckPriority::Highest),
        "High" => Some(CheckPriority::High),
        "Normal" => Some(CheckPriority::Normal),
        "Low" => Some(CheckPriority::Low),
        "Lowest" => Some(CheckPriority::Lowest),
        _ => None,
    }
}

/// Validates and dispatches an action from the Next.js Posts Web GUI to the policy layer.
fn posts_action(ctx: &Ctx, payload: &Value, ip: &str) -> Result<String, ActionError> {
    let action = payload.get("action").and_then(Value::as_str).unwrap_or("");
    let get_str = |k: &str| payload.get(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    let get_id = || get_str("id").ok_or_else(|| bad(400, "missing post id"));
    let get_ids = || -> Result<Vec<String>, ActionError> {
        payload
            .get("ids")
            .and_then(Value::as_array)
            .map(|arr| arr.iter().filter_map(Value::as_str).map(str::to_string).collect())
            .ok_or_else(|| bad(400, "missing ids array"))
    };

    let message = match action {
        "check_now" => {
            ctx.client.send(PolicyCommand::Posts(PostsCommand::CheckNow));
            "Checking all active accounts".to_string()
        }
        "set_paused" => {
            let paused = payload.get("paused").and_then(Value::as_bool).ok_or_else(|| bad(400, "missing paused flag"))?;
            ctx.client.send(PolicyCommand::Posts(PostsCommand::SetPaused(paused)));
            if paused { "Paused all post monitoring".to_string() } else { "Resumed post monitoring".to_string() }
        }
        "check_account" => {
            let site_id = payload.get("site_id").and_then(Value::as_u64).ok_or_else(|| bad(400, "missing site_id"))?;
            let name = get_str("name").ok_or_else(|| bad(400, "missing account name"))?;
            ctx.client.send(PolicyCommand::Posts(PostsCommand::CheckAccount { site_id, name: name.clone() }));
            format!("Checking @{name}")
        }
        "add_account" => {
            let input = get_str("input").ok_or_else(|| bad(400, "missing account username or URL"))?;
            if let Some(site_id) = payload.get("site_id").and_then(Value::as_u64) {
                ctx.client.send(PolicyCommand::Posts(PostsCommand::AddAccount { site_id, input: input.clone() }));
                format!("Requested add {input}")
            } else if let Some(preset_raw) = get_str("preset") {
                let preset = SiteKey::from_slug(&preset_raw)
                    .map(Preset::from_key)
                    .unwrap_or_else(|| Preset::from_name(&preset_raw));
                if matches!(preset, Preset::Blank) {
                    return Err(bad(400, "unknown site preset"));
                }
                ctx.client.send(PolicyCommand::Posts(PostsCommand::AddAccountToPreset { preset, input: input.clone() }));
                format!("Requested add {input} to {}", preset.label())
            } else {
                return Err(bad(400, "missing site_id or preset"));
            }
        }
        "remove_account" => {
            let site_id = payload.get("site_id").and_then(Value::as_u64).ok_or_else(|| bad(400, "missing site_id"))?;
            let name = get_str("name").ok_or_else(|| bad(400, "missing account name"))?;
            ctx.client.send(PolicyCommand::Posts(PostsCommand::RemoveAccount { site_id, name: name.clone() }));
            format!("Removed @{name}")
        }
        "set_account_settings" => {
            let site_id = payload.get("site_id").and_then(Value::as_u64).ok_or_else(|| bad(400, "missing site_id"))?;
            let name = get_str("name").ok_or_else(|| bad(400, "missing account name"))?;
            let priority_s = get_str("priority").ok_or_else(|| bad(400, "missing priority"))?;
            let priority = parse_priority(&priority_s).ok_or_else(|| bad(400, "invalid priority"))?;
            let tikwm = payload.get("tikwm").and_then(Value::as_bool);
            ctx.client.send(PolicyCommand::Posts(PostsCommand::SetAccountSettings { site_id, name: name.clone(), priority, tikwm }));
            format!("Updated @{name} settings")
        }
        "set_viewed" => {
            let viewed = payload.get("viewed").and_then(Value::as_bool).ok_or_else(|| bad(400, "missing viewed flag"))?;
            let ids = get_ids()?;
            let count = ids.len();
            ctx.client.send(PolicyCommand::Posts(PostsCommand::SetViewed { ids, viewed }));
            if viewed { format!("Marked {count} viewed") } else { format!("Marked {count} unviewed") }
        }
        "set_opened" => {
            let ids = get_ids()?;
            ctx.client.send(PolicyCommand::Posts(PostsCommand::SetOpened(ids)));
            "Marked opened".to_string()
        }
        "set_starred" => {
            let id = get_id()?;
            let starred = payload.get("starred").and_then(Value::as_bool).ok_or_else(|| bad(400, "missing starred flag"))?;
            ctx.client.send(PolicyCommand::Posts(PostsCommand::SetStarred { id, starred }));
            if starred { "Starred post".to_string() } else { "Unstarred post".to_string() }
        }
        "download" => {
            let id = get_id()?;
            ctx.client.send(PolicyCommand::Posts(PostsCommand::Download(id)));
            "Queued download".to_string()
        }
        "download_hq" => {
            let id = get_id()?;
            ctx.client.send(PolicyCommand::Posts(PostsCommand::DownloadHq(id)));
            "Queued high-quality download".to_string()
        }
        "cancel_download" => {
            let id = get_id()?;
            ctx.client.send(PolicyCommand::Posts(PostsCommand::CancelDownload(id)));
            "Cancelled download".to_string()
        }
        "delete" => {
            let id = get_id()?;
            ctx.client.send(PolicyCommand::Posts(PostsCommand::Delete(id)));
            "Moved post file to trash".to_string()
        }
        "dismiss" => {
            let id = get_id()?;
            ctx.client.send(PolicyCommand::Posts(PostsCommand::Dismiss(id)));
            "Dismissed post".to_string()
        }
        "open_page" => {
            let id = get_id()?;
            ctx.client.send(PolicyCommand::Posts(PostsCommand::OpenPage(id)));
            "Opened original URL on host PC".to_string()
        }
        "open_profile" => {
            let id = get_id()?;
            ctx.client.send(PolicyCommand::Posts(PostsCommand::OpenProfile(id)));
            "Opened profile on host PC".to_string()
        }
        _ => return Err(bad(400, "unsupported posts action")),
    };
    if !matches!(action, "set_viewed" | "set_opened") {
        ctx.client.send(PolicyCommand::WebLog(format!("[NextWebUI {ip}] {message}")));
    }
    Ok(message)
}

/// Checks an add, enable, disable or remove request and sends it to the policy layer (legacy Web UI).
pub(super) fn streamer_action(ctx: &Ctx, payload: &Value, ip: &str) -> Result<String, ActionError> {
    let action = payload.get("action").and_then(Value::as_str).unwrap_or("");
    let message = match action {
        "add" => {
            let username = payload.get("username").and_then(Value::as_str).unwrap_or("").trim().to_string();
            if !valid_username(&username) {
                return Err(bad(400, "invalid username"));
            }
            let site_id = payload.get("site_id").and_then(Value::as_u64).ok_or_else(|| bad(400, "missing site"))?;
            {
                let snap = ctx.shared.lock();
                let site = snap.sites.iter().find(|s| s.id == site_id).ok_or_else(|| bad(404, "unknown site"))?;
                if site.url_template.trim().is_empty() {
                    return Err(bad(400, format!("set a URL template for {} in the app first", site.name)));
                }
                let url = crate::policy::build_url(&site.url_template, &username.to_lowercase());
                if let Some(existing) = snap.streamers.iter().find(|s| s.site_id == site_id && s.url == url) {
                    let hint = if existing.enabled { "" } else { " (disabled; use Enable)" };
                    return Err(bad(409, format!("{} is already in the list{hint}", existing.name)));
                }
            }
            ctx.client.send(PolicyCommand::AddStreamer { site_id, name: String::new(), username: username.clone() });
            format!("Added {username}")
        }
        "enable" | "disable" | "remove" => {
            let id = payload.get("streamer_id").and_then(Value::as_u64).ok_or_else(|| bad(400, "missing streamer"))?;
            let name = ctx
                .shared
                .lock()
                .streamers
                .iter()
                .find(|s| s.id == id)
                .map(|s| s.name.clone())
                .ok_or_else(|| bad(404, "unknown streamer"))?;
            let (cmd, done) = match action {
                "enable" => (PolicyCommand::SetStreamerEnabled { id, enabled: true }, "Enabled"),
                "disable" => (PolicyCommand::SetStreamerEnabled { id, enabled: false }, "Disabled"),
                _ => (PolicyCommand::RemoveStreamer(id), "Removed"),
            };
            ctx.client.send(cmd);
            format!("{done} {name}")
        }
        _ => return Err(bad(400, "action must be one of: add, enable, disable, remove")),
    };
    ctx.client.send(PolicyCommand::WebLog(format!("[WebUI {ip}] {message}")));
    Ok(message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn username_rules() {
        assert!(valid_username("some_one-1.x"));
        assert!(valid_username("@name"));
        assert!(!valid_username(""));
        assert!(!valid_username("a/b"));
        assert!(!valid_username("a b"));
        assert!(!valid_username("a?b=c"));
        assert!(!valid_username(&"a".repeat(101)));
    }

    #[test]
    fn origin_must_match_host() {
        assert!(same_origin("192.168.1.5:8765", ""));
        assert!(same_origin("192.168.1.5:8765", "http://192.168.1.5:8765"));
        assert!(same_origin("192.168.1.5:8765", "http://192.168.1.5:8765/page"));
        assert!(!same_origin("192.168.1.5:8765", "http://evil.example"));
        assert!(!same_origin("192.168.1.5:8765", "null"));
    }

    #[test]
    fn cookie_token_is_found() {
        assert_eq!(session_token("a=b; jj_dlp_session=abc123; c=d", "jj_dlp_session").as_deref(), Some("abc123"));
        assert_eq!(session_token("a=b; jj_dlp_session=abc123", "jj_dlp_gui_session"), None);
        assert_eq!(session_token("a=b", "jj_dlp_session"), None);
    }

    #[test]
    fn byte_range_parsing() {
        assert_eq!(parse_range("bytes=0-99", 1000), Some((0, 99)));
        assert_eq!(parse_range("bytes=500-", 1000), Some((500, 999)));
        assert_eq!(parse_range("bytes=-100", 1000), Some((900, 999)));
        assert_eq!(parse_range("bytes=1000-1200", 1000), None);
    }
}
