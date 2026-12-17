//! Optional HTTP servers for the built-in mobile UI (streamers) and mirrored Next.js Web UI (livestreams, posts and files).

mod auth;
mod files;
mod hls;
mod live;
mod page;
mod server;
mod state;

pub use auth::hash_password;

use crate::api::{NextWebConfig, Settings, WebConfig};
use crate::policy::PolicyClient;
use std::net::UdpSocket;
use std::sync::Arc;

/// What a web server is doing, shown in the Web UI settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WebStatus {
    /// Switched off.
    Off,
    /// Switched on but no username or password is set yet.
    NoLogin,
    Running { port: u16 },
    /// The server could not start; holds the reason.
    Failed(String),
}

/// The login and port a running server was started with.
#[derive(Clone, PartialEq, Eq)]
struct Key {
    port: u16,
    user: String,
    pass_hash: String,
}

/// Owns the page snapshot and both listeners (legacy Web UI + mirrored Next.js Web UI).
pub struct Web {
    shared: Arc<state::Shared>,
    sessions: Arc<auth::Sessions>,
    next_sessions: Arc<auth::Sessions>,
    listener: Option<(server::Listener, Key)>,
    next_listener: Option<(server::Listener, Key)>,
    /// The logins last applied, so a changed login ends old sessions for that server.
    login: Option<(String, String)>,
    next_login: Option<(String, String)>,
}

impl Web {
    pub fn new() -> Self {
        let dir = crate::settings::config_dir();
        Self {
            shared: Arc::new(state::Shared::default()),
            sessions: Arc::new(auth::Sessions::load(dir.join("web_sessions.json"))),
            next_sessions: Arc::new(auth::Sessions::load(dir.join("web_next_sessions.json"))),
            listener: None,
            next_listener: None,
            login: None,
            next_login: None,
        }
    }

    /// Cheap clone of the shared snapshot so background forwarders can observe policy events.
    pub fn shared(&self) -> Arc<state::Shared> {
        self.shared.clone()
    }

    /// Makes the built-in Web UI listener match `cfg`, restarting it when the port or login changed.
    pub fn apply(&mut self, cfg: &WebConfig, settings: &Settings, client: &PolicyClient) -> WebStatus {
        self.shared.set_settings(settings);
        let login = (cfg.user.clone(), cfg.pass_hash.clone());
        if self.login.as_ref().is_some_and(|prev| *prev != login) {
            self.sessions.clear();
        }
        self.login = Some(login);
        if !cfg.enabled {
            self.stop_legacy();
            return WebStatus::Off;
        }
        if cfg.user.is_empty() || cfg.pass_hash.is_empty() {
            self.stop_legacy();
            return WebStatus::NoLogin;
        }
        let key = Key { port: cfg.port, user: cfg.user.clone(), pass_hash: cfg.pass_hash.clone() };
        if self.listener.as_ref().is_some_and(|(_, running)| *running == key) {
            return WebStatus::Running { port: cfg.port };
        }
        self.stop_legacy();
        let ctx = server::Ctx {
            mode: server::ServerMode::Legacy,
            shared: self.shared.clone(),
            sessions: self.sessions.clone(),
            user: cfg.user.clone(),
            pass_hash: cfg.pass_hash.clone(),
            client: client.clone(),
        };
        match server::spawn(cfg.port, ctx) {
            Ok(listener) => {
                self.listener = Some((listener, key));
                WebStatus::Running { port: cfg.port }
            }
            Err(e) => WebStatus::Failed(e),
        }
    }

    /// Makes the mirrored Next.js Web UI API listener match `cfg`, restarting it when the port or login changed.
    pub fn apply_next(&mut self, cfg: &NextWebConfig, settings: &Settings, client: &PolicyClient) -> WebStatus {
        self.shared.set_settings(settings);
        let login = (cfg.user.clone(), cfg.pass_hash.clone());
        if self.next_login.as_ref().is_some_and(|prev| *prev != login) {
            self.next_sessions.clear();
        }
        self.next_login = Some(login);
        if !cfg.enabled {
            self.stop_next();
            return WebStatus::Off;
        }
        if cfg.user.is_empty() || cfg.pass_hash.is_empty() {
            self.stop_next();
            return WebStatus::NoLogin;
        }
        let key = Key { port: cfg.port, user: cfg.user.clone(), pass_hash: cfg.pass_hash.clone() };
        if self.next_listener.as_ref().is_some_and(|(_, running)| *running == key) {
            return WebStatus::Running { port: cfg.port };
        }
        self.stop_next();
        let ctx = server::Ctx {
            mode: server::ServerMode::NextGui,
            shared: self.shared.clone(),
            sessions: self.next_sessions.clone(),
            user: cfg.user.clone(),
            pass_hash: cfg.pass_hash.clone(),
            client: client.clone(),
        };
        match server::spawn(cfg.port, ctx) {
            Ok(listener) => {
                self.next_listener = Some((listener, key));
                WebStatus::Running { port: cfg.port }
            }
            Err(e) => WebStatus::Failed(e),
        }
    }

    pub fn stop_legacy(&mut self) {
        if let Some((listener, _)) = self.listener.take() {
            listener.stop();
        }
    }

    pub fn stop_next(&mut self) {
        if let Some((listener, _)) = self.next_listener.take() {
            listener.stop();
        }
    }

    /// Closes both listeners, if running.
    pub fn stop(&mut self) {
        self.stop_legacy();
        self.stop_next();
        hls::stop_all();
    }
}

impl Drop for Web {
    fn drop(&mut self) {
        hls::stop_all();
    }
}

/// Searches `JJDLP_WEB_GUI_DIR` and the app's own/parent/working folders for the Next.js static export.
pub fn next_web_dir() -> Option<std::path::PathBuf> {
    if let Some(custom) = std::env::var_os("JJDLP_WEB_GUI_DIR") {
        let p = std::path::PathBuf::from(custom);
        if p.join("index.html").is_file() {
            return Some(p);
        }
    }
    let mut bases: Vec<std::path::PathBuf> = Vec::new();
    if let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(std::path::Path::to_path_buf)) {
        bases.extend(dir.ancestors().take(4).map(std::path::Path::to_path_buf));
    }
    if let Ok(cwd) = std::env::current_dir() {
        bases.push(cwd);
    }
    let candidates: [&[&str]; 3] = [&["bin", "web-gui"], &["web-gui"], &["out"]];
    for rel_parts in candidates {
        let rel: std::path::PathBuf = rel_parts.iter().collect();
        if let Some(found) = bases.iter().map(|b| b.join(&rel)).find(|p| p.join("index.html").is_file()) {
            return Some(found);
        }
    }
    None
}

/// True when a Next.js static export (`index.html`) is available on disk for the Next.js Web UI server.
pub fn next_static_ready() -> bool {
    next_web_dir().is_some()
}

/// This machine's address on the local network, found by asking the OS which interface reaches the internet.
pub fn local_ip() -> Option<String> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("8.8.8.8:80").ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_loopback() && !ip.is_unspecified()).then(|| ip.to_string())
}
