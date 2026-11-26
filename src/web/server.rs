//! The HTTP listener: authentication, routing and the JSON API.

use super::auth::{self, Sessions, SESSION_TTL};
use super::page::{INDEX_HTML, MANIFEST_JSON};
use super::state::Shared;
use crate::api::now_secs;
use crate::policy::{PolicyClient, PolicyCommand};
use serde_json::{json, Value};
use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;
use tiny_http::{Header, Method, Request, Response, Server};

const COOKIE: &str = "jj_dlp_session";
const MAX_BODY: usize = 4096;
const MAX_USERNAME: usize = 100;
const MAX_INFLIGHT: usize = 32;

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
    let thread = std::thread::Builder::new()
        .name("web-ui".into())
        .spawn(move || {
            while !flag.load(Ordering::Relaxed) {
                match server.recv_timeout(Duration::from_millis(250)) {
                    Ok(Some(req)) => {
                        if inflight.load(Ordering::Relaxed) >= MAX_INFLIGHT {
                            let _ = req.respond(Response::empty(503));
                            continue;
                        }
                        inflight.fetch_add(1, Ordering::Relaxed);
                        let guard = Inflight(inflight.clone());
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

fn header_of(req: &Request, name: &str) -> Option<String> {
    req.headers().iter().find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name)).map(|h| h.value.as_str().to_string())
}

fn send(req: Request, status: u16, body: Vec<u8>, content_type: &str, extra: &[(&str, String)]) {
    let mut resp = Response::from_data(body).with_status_code(status);
    let fixed = [("Content-Type", content_type), ("Cache-Control", "no-store"), ("X-Content-Type-Options", "nosniff")];
    for (k, v) in fixed.into_iter().chain(extra.iter().map(|(k, v)| (*k, v.as_str()))) {
        if let Ok(h) = Header::from_bytes(k.as_bytes(), v.as_bytes()) {
            resp.add_header(h);
        }
    }
    let _ = req.respond(resp);
}

fn send_json(req: Request, status: u16, value: Value) {
    send(req, status, value.to_string().into_bytes(), "application/json", &[]);
}

fn json_error(req: Request, status: u16, message: &str) {
    send_json(req, status, json!({ "ok": false, "error": message }));
}

fn require_auth(req: Request) {
    send(req, 401, Vec::new(), "text/plain", &[("WWW-Authenticate", "Basic realm=\"jj-dlp\"".to_string())]);
}

/// The session token in a Cookie header value.
fn session_token(cookie: &str) -> Option<String> {
    cookie.split(';').find_map(|part| part.trim().strip_prefix(&format!("{COOKIE}=")).map(str::to_string))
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
    let body_len = req.body_length();

    let has_session = cookie.as_deref().and_then(session_token).is_some_and(|t| ctx.sessions.validate(&t));
    let basic_ok = !has_session
        && auth_header
            .as_deref()
            .and_then(auth::parse_basic)
            .is_some_and(|(u, p)| auth::check_login(&u, &p, &ctx.user, &ctx.pass_hash));
    if !has_session && !basic_ok {
        return require_auth(req);
    }

    match (method, path.as_str()) {
        (Method::Get, "/" | "/index.html") => {
            let mut extra = Vec::new();
            if !has_session {
                if let Some(token) = ctx.sessions.create() {
                    extra.push(("Set-Cookie", format!("{COOKIE}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={SESSION_TTL}")));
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
            let len = match body_len {
                Some(n) if n > 0 && n <= MAX_BODY => n,
                _ => return json_error(req, 400, "invalid request body"),
            };
            let mut raw = Vec::with_capacity(len);
            if req.as_reader().take(MAX_BODY as u64).read_to_end(&mut raw).is_err() {
                return json_error(req, 400, "malformed request body");
            }
            let Ok(payload) = serde_json::from_slice::<Value>(&raw) else {
                return json_error(req, 400, "malformed JSON body");
            };
            match streamer_action(ctx, &payload, &ip) {
                Ok(message) => send_json(req, 200, json!({ "ok": true, "message": message })),
                Err((status, message)) => json_error(req, status, &message),
            }
        }
        _ => send(req, 404, b"not found".to_vec(), "text/plain", &[]),
    }
}

/// The streamer lists and log lines in the shape the page reads.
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

type ActionError = (u16, String);

fn bad(status: u16, message: impl Into<String>) -> ActionError {
    (status, message.into())
}

/// Checks an add, enable, disable or remove request and sends it to the policy layer.
fn streamer_action(ctx: &Ctx, payload: &Value, ip: &str) -> Result<String, ActionError> {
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
        assert_eq!(session_token("a=b; jj_dlp_session=abc123; c=d").as_deref(), Some("abc123"));
        assert_eq!(session_token("a=b"), None);
    }
}
