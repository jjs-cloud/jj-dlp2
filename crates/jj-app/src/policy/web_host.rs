//! What the policy layer needs from a web front end, without depending on one.

use super::{PolicyClient, PolicyEvent};
use crate::api::{Settings, WebConfig, WebStatus};

/// Sees every policy event before the desktop front end does.
pub type EventObserver = Box<dyn Fn(&PolicyEvent) + Send>;

/// A server the policy layer starts, stops and feeds.
pub trait WebHost {
    /// Makes the listener match `cfg` and reports what it is doing.
    fn apply(&mut self, cfg: &WebConfig, settings: &Settings) -> WebStatus;
    fn observer(&self) -> EventObserver;
    /// Closes the listener, if running.
    fn stop(&mut self);
}

/// Builds the web front end; `client` is how it sends commands back.
pub type WebFactory = fn(PolicyClient) -> Box<dyn WebHost>;
