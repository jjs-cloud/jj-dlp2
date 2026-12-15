//! Optional HTTP server with a phone-friendly page for watching and editing streamers.

mod auth;
mod page;
mod server;
mod state;

pub use auth::hash_password;

use crate::api::{Settings, WebConfig};
use crate::policy::{PolicyClient, PolicyEvent};
use std::net::UdpSocket;
use std::sync::Arc;

/// What the web server is doing, shown in the Web UI settings.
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

/// Owns the page snapshot and the listener, and starts, stops or restarts it as the settings change.
pub struct Web {
    shared: Arc<state::Shared>,
    sessions: Arc<auth::Sessions>,
    listener: Option<(server::Listener, Key)>,
    /// The login last applied, so a changed login ends the old sessions.
    login: Option<(String, String)>,
}

impl Web {
    pub fn new() -> Self {
        let path = crate::settings::config_dir().join("web_sessions.json");
        Self {
            shared: Arc::new(state::Shared::default()),
            sessions: Arc::new(auth::Sessions::load(path)),
            listener: None,
            login: None,
        }
    }

    /// Feeds a policy event into the page snapshot.
    pub fn observe(&self, ev: &PolicyEvent) {
        self.shared.observe(ev);
    }

    /// Makes the listener match `cfg`, restarting it when the port or login changed.
    pub fn apply(&mut self, cfg: &WebConfig, settings: &Settings, client: &PolicyClient) -> WebStatus {
        self.shared.set_settings(settings);
        let login = (cfg.user.clone(), cfg.pass_hash.clone());
        if self.login.as_ref().is_some_and(|prev| *prev != login) {
            self.sessions.clear();
        }
        self.login = Some(login);
        if !cfg.enabled {
            self.stop();
            return WebStatus::Off;
        }
        if cfg.user.is_empty() || cfg.pass_hash.is_empty() {
            self.stop();
            return WebStatus::NoLogin;
        }
        let key = Key { port: cfg.port, user: cfg.user.clone(), pass_hash: cfg.pass_hash.clone() };
        if self.listener.as_ref().is_some_and(|(_, running)| *running == key) {
            return WebStatus::Running { port: cfg.port };
        }
        self.stop();
        let ctx = server::Ctx {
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

    /// Closes the listener, if one is running.
    pub fn stop(&mut self) {
        if let Some((listener, _)) = self.listener.take() {
            listener.stop();
        }
    }
}

/// This machine's address on the local network, found by asking the OS which interface reaches the internet.
pub fn local_ip() -> Option<String> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("8.8.8.8:80").ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_loopback() && !ip.is_unspecified()).then(|| ip.to_string())
}
