//! The HTTP listener: it authenticates each request and routes it. `http` has the plumbing;
//! `posts_api`, `live` and `files` answer for their parts of the API.

use super::auth::{self, Sessions, SESSION_TTL};
use super::http::{
    header_of, json_error, mime_for_path, percent_decode, read_json_body, require_auth, send, send_json, send_json_with, serve_file,
    serve_next_static,
};
use super::posts_api::{post_file, posts_action, posts_dismissed_json, posts_status_json};
use super::state::Shared;
use crate::api::CheckPriority;
use crate::posts::Post;
use crate::policy::PolicyClient;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;
use tiny_http::{Method, Request, Response, Server};

const MAX_INFLIGHT: usize = 32;
const MAX_MEDIA_INFLIGHT: usize = 8;
const MEDIA_PREFIX: &str = "/api/posts/media/";
const FILES_MEDIA_PREFIX: &str = "/api/files/media/";
const FILES_HLS_PREFIX: &str = "/api/files/hls/";
const FILES_PLAY_PREFIX: &str = "/api/files/play/";
const POSTS_HLS_PREFIX: &str = "/api/posts/hls/";
const POSTS_PLAY_PREFIX: &str = "/api/posts/play/";
/// The session cookie name.
const COOKIE_NAME: &str = "jj_dlp_gui_session";

/// The largest JSON request body the listener accepts.
const MAX_BODY: usize = 65_536;

/// The Set-Cookie value that starts a session.
fn session_cookie(token: &str) -> String {
    format!("{COOKIE_NAME}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={SESSION_TTL}")
}

/// Everything a request handler needs.
pub struct Ctx {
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
    let ctx = Arc::new(ctx);
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let inflight = Arc::new(AtomicUsize::new(0));
    let media_inflight = Arc::new(AtomicUsize::new(0));
    let thread = std::thread::Builder::new()
        .name("web-ui".into())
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

/// The cookie header that starts a session, when the request is `due` one.
fn new_session(ctx: &Ctx, due: bool) -> Vec<(&'static str, String)> {
    let token = if due { ctx.sessions.create() } else { None };
    token.map(|t| ("Set-Cookie", session_cookie(&t))).into_iter().collect()
}

/// The JSON body of a request that changes something, which must come from this server's own page.
fn action_body(req: &mut Request, host: &str, origin: &str, body_len: Option<usize>) -> Result<Value, (u16, &'static str)> {
    if !same_origin(host, origin) {
        return Err((403, "cross-origin request rejected"));
    }
    read_json_body(req, body_len, MAX_BODY)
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

    let has_session = cookie.as_deref().and_then(|c| session_token(c, COOKIE_NAME)).is_some_and(|t| ctx.sessions.validate(&t));
    let basic_ok = !has_session
        && auth_header
            .as_deref()
            .and_then(auth::parse_basic)
            .is_some_and(|(u, p)| auth::check_login(&u, &p, &ctx.user, &ctx.pass_hash));
    if !has_session && !basic_ok {
        return require_auth(req);
    }

    match (method, path.as_str()) {
        (Method::Get, "/api/posts/health") => {
            send_json(req, 200, json!({
                "ok": true,
                "app": "jj-dlp-next-api",
                "version": 1,
                "static_ready": super::static_ready(),
            }));
        }
        (Method::Get, "/api/posts/status") => {
            let extra = new_session(ctx, !has_session);
            send_json_with(req, 200, posts_status_json(&ctx.shared), &extra);
        }
        (Method::Get, "/api/posts/dismissed") => {
            send_json(req, 200, posts_dismissed_json(&ctx.shared));
        }
        (Method::Post, "/api/posts/action") => {
            let payload = match action_body(&mut req, &host, &origin, body_len) {
                Ok(v) => v,
                Err((status, message)) => return json_error(req, status, message),
            };
            match posts_action(ctx, &payload, &ip) {
                Ok(message) => send_json(req, 200, json!({ "ok": true, "message": message })),
                Err((status, message)) => json_error(req, status, &message),
            }
        }
        (Method::Get, "/api/live/status") => {
            let extra = new_session(ctx, !has_session);
            send_json_with(req, 200, super::live::live_status_json(&ctx.shared), &extra);
        }
        (Method::Post, "/api/live/action") => {
            let payload = match action_body(&mut req, &host, &origin, body_len) {
                Ok(v) => v,
                Err((status, message)) => return json_error(req, status, message),
            };
            match super::live::live_action(ctx, &payload, &ip) {
                Ok(message) => send_json(req, 200, json!({ "ok": true, "message": message })),
                Err((status, message)) => json_error(req, status, &message),
            }
        }
        (Method::Get, "/api/files/list") => {
            let extra = new_session(ctx, !has_session);
            send_json_with(req, 200, super::files::list_json(&ctx.shared), &extra);
        }
        (Method::Post, "/api/files/action") => {
            let payload = match action_body(&mut req, &host, &origin, body_len) {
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
            send_play_info(req, &ctx.shared.player, super::files::resolve(&ctx.shared, id));
        }
        (Method::Get, p) if p.starts_with(POSTS_PLAY_PREFIX) => {
            let id = percent_decode(p.strip_prefix(POSTS_PLAY_PREFIX).unwrap_or(""));
            send_play_info(req, &ctx.shared.player, post_file(&ctx.shared, &id));
        }
        (Method::Get, p) if p.starts_with(FILES_HLS_PREFIX) => {
            let rest = p.strip_prefix(FILES_HLS_PREFIX).unwrap_or("");
            serve_hls(req, &ctx.shared.player, rest, "files", &|id| super::files::resolve(&ctx.shared, id));
        }
        (Method::Get, p) if p.starts_with(POSTS_HLS_PREFIX) => {
            let rest = p.strip_prefix(POSTS_HLS_PREFIX).unwrap_or("");
            serve_hls(req, &ctx.shared.player, rest, "posts", &|id| post_file(&ctx.shared, id));
        }
        (Method::Post, "/api/hls/stop") => {
            let payload = match action_body(&mut req, &host, &origin, body_len) {
                Ok(v) => v,
                Err((status, message)) => return json_error(req, status, message),
            };
            let scope = payload.get("scope").and_then(Value::as_str).unwrap_or("");
            let id = payload.get("id").and_then(Value::as_str).unwrap_or("");
            let method = payload.get("method").and_then(Value::as_str).and_then(super::hls::Method::parse_stream);
            let Some(method) = method.filter(|_| matches!(scope, "files" | "posts") && !id.is_empty()) else {
                return json_error(req, 400, "bad request");
            };
            ctx.shared.player.stop(&format!("{scope}:{id}:{}", method.as_str()));
            send_json(req, 200, json!({ "ok": true }));
        }
        (Method::Get, p) if p.starts_with("/api/posts/thumb/") => {
            let raw_id = p.strip_prefix("/api/posts/thumb/").unwrap_or("");
            let id = percent_decode(raw_id);
            let path = {
                let snap = ctx.shared.lock();
                snap.posts.posts.iter().find(|post| post.id == id).map(Post::thumb_path)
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
            let extra = new_session(ctx, !has_session && (p == "/" || p == "/index.html"));
            serve_next_static(req, p, &extra);
        }
        _ => send(req, 404, b"not found".to_vec(), "text/plain", &[]),
    }
}

/// Answers a play-info request: how the player should play the file, found with ffprobe.
fn send_play_info(req: Request, player: &super::hls::Player, path: Option<PathBuf>) {
    let Some(path) = path else {
        return send(req, 404, b"media file not found".to_vec(), "text/plain", &[]);
    };
    let info = player.play_info(&path);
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
fn serve_hls(req: Request, player: &Arc<super::hls::Player>, rest: &str, scope: &str, resolve: &dyn Fn(&str) -> Option<PathBuf>) {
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
        match player.playlist(&key, &path, method) {
            Ok(body) => send(req, 200, body, "application/vnd.apple.mpegurl", &[]),
            Err((status, message)) => send(req, status, message.into_bytes(), "text/plain; charset=utf-8", &[]),
        }
    } else if let Some(file) = player.segment(&key, name) {
        serve_file(req, &file, super::hls::segment_mime(name), None);
    } else {
        send(req, 404, b"segment not found".to_vec(), "text/plain", &[]);
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origin_must_match_host() {
        assert!(same_origin("192.168.1.5:8766", ""));
        assert!(same_origin("192.168.1.5:8766", "http://192.168.1.5:8766"));
        assert!(same_origin("192.168.1.5:8766", "http://192.168.1.5:8766/page"));
        assert!(!same_origin("192.168.1.5:8766", "http://evil.example"));
        assert!(!same_origin("192.168.1.5:8766", "null"));
    }

    #[test]
    fn cookie_token_is_found() {
        assert_eq!(session_token("a=b; jj_dlp_session=abc123; c=d", "jj_dlp_session").as_deref(), Some("abc123"));
        assert_eq!(session_token("a=b; jj_dlp_session=abc123", "jj_dlp_gui_session"), None);
        assert_eq!(session_token("a=b", "jj_dlp_session"), None);
    }
}
