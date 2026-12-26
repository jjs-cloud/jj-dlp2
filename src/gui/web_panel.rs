//! State of the web server settings on screen.

use super::WebStatus;

pub(super) struct WebPanel {
    pub(super) status: WebStatus,
    /// This PC's local-network address, looked up when the Web UI tab opens or the server status changes.
    pub(super) ip: Option<String>,
    pub(super) port: String,
    pub(super) user: String,
    /// A new web UI password being typed; never filled from the saved hash.
    pub(super) pass: String,
}
