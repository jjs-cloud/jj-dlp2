//! Optional HTTP server for the Svelte Web UI (livestreams, posts and files).

mod auth;
mod files;
mod hls;
mod http;
mod live;
mod posts_api;
mod server;
mod state;

use crate::api::{Settings, WebConfig, WebStatus};
use crate::policy::{EventObserver, PolicyClient, WebHost};
use std::sync::Arc;

/// The login and port a running server was started with.
#[derive(Clone, PartialEq, Eq)]
struct Key {
    port: u16,
    user: String,
    pass_hash: String,
}

/// Owns the page snapshot and the listener.
pub struct Web {
    shared: Arc<state::Shared>,
    sessions: Arc<auth::Sessions>,
    listener: Option<(server::Listener, Key)>,
    /// The login last applied, so a changed login ends the old sessions.
    login: Option<(String, String)>,
    /// Lets the server send commands back to the policy layer.
    client: PolicyClient,
}

/// The web front end as the policy layer sees it.
pub fn host(client: PolicyClient) -> Box<dyn WebHost> {
    Box::new(Web::new(client))
}

impl Web {
    fn new(client: PolicyClient) -> Self {
        let dir = crate::settings::config_dir();
        Self {
            shared: Arc::new(state::Shared::default()),
            sessions: Arc::new(auth::Sessions::load(dir.join("web_next_sessions.json"))),
            listener: None,
            login: None,
            client,
        }
    }

    fn stop_listener(&mut self) {
        if let Some((listener, _)) = self.listener.take() {
            listener.stop();
        }
    }
}

impl WebHost for Web {
    /// Makes the listener match `cfg`, restarting it when the port or login changed.
    fn apply(&mut self, cfg: &WebConfig, settings: &Settings) -> WebStatus {
        self.shared.set_settings(settings);
        let login = (cfg.user.clone(), cfg.pass_hash.clone());
        if self.login.as_ref().is_some_and(|prev| *prev != login) {
            self.sessions.clear();
        }
        self.login = Some(login);
        if !cfg.enabled {
            self.stop_listener();
            return WebStatus::Off;
        }
        if cfg.user.is_empty() || cfg.pass_hash.is_empty() {
            self.stop_listener();
            return WebStatus::NoLogin;
        }
        let key = Key { port: cfg.port, user: cfg.user.clone(), pass_hash: cfg.pass_hash.clone() };
        if self.listener.as_ref().is_some_and(|(_, running)| *running == key) {
            return WebStatus::Running { port: cfg.port };
        }
        self.stop_listener();
        let ctx = server::Ctx {
            shared: self.shared.clone(),
            sessions: self.sessions.clone(),
            user: cfg.user.clone(),
            pass_hash: cfg.pass_hash.clone(),
            client: self.client.clone(),
        };
        match server::spawn(cfg.port, ctx) {
            Ok(listener) => {
                self.listener = Some((listener, key));
                WebStatus::Running { port: cfg.port }
            }
            Err(e) => WebStatus::Failed(e),
        }
    }

    fn observer(&self) -> EventObserver {
        let shared = self.shared.clone();
        Box::new(move |ev| shared.observe(ev))
    }

    fn stop(&mut self) {
        self.stop_listener();
        self.shared.player.stop_all();
    }
}

impl Drop for Web {
    fn drop(&mut self) {
        self.shared.player.stop_all();
    }
}

/// Searches `JJDLP_WEB_GUI_DIR` and the app's own/parent/working folders for the Svelte static export.
pub fn web_dir() -> Option<std::path::PathBuf> {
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

/// True when a Svelte static export (`index.html`) is available on disk for the web server.
pub fn static_ready() -> bool {
    web_dir().is_some()
}
