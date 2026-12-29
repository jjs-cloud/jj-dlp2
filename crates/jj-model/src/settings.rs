//! The global settings and the in-memory view of the config files.

use crate::*;
use serde::{Deserialize, Serialize};

/// The commands that open videos and images; blank means the system default program.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Players {
    pub video: String,
    pub image: String,
}

/// Notification and warning settings that apply to every site.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GlobalNotify {
    /// Sends no notification of any kind.
    pub disable_notifications: bool,
    /// Shows no warning chips.
    pub disable_warnings: bool,
    /// ntfy topic used by sites whose own topic is blank.
    pub ntfy_topic: String,
}

/// Which kinds of first check wait out part of their interval after the app starts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StartupDelay {
    /// Delays the first livestream checks.
    pub live: bool,
    /// Delays the first post checks.
    pub posts: bool,
}

/// Settings of the optional web UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebConfig {
    pub enabled: bool,
    pub port: u16,
    pub user: String,
    /// Salted password hash; blank means no password is set.
    pub pass_hash: String,
}

impl Default for WebConfig {
    fn default() -> Self {
        Self { enabled: false, port: DEFAULT_WEB_PORT, user: String::new(), pass_hash: String::new() }
    }
}

/// In-memory view of the config files (settings.json, sites.json, streamers.json, state.json).
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub next_id: u64,
    pub default_output_dir: String,
    /// Most streamers recorded at once; `None` is unlimited.
    pub max_recordings: Option<u32>,
    /// Global notification and warning switches and the fallback ntfy topic.
    pub notifications: GlobalNotify,
    /// Web UI switch, port and login.
    pub web: WebConfig,
    /// Whether the first livestream and post checks are delayed at startup.
    pub startup_delay: StartupDelay,
    /// Global video and image player commands.
    pub players: Players,
    /// Whether newly added streamers and accounts start with stdout and stderr logging on.
    pub log_new: bool,
    pub sites: Vec<Site>,
    pub streamers: Vec<Streamer>,
}
