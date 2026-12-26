//! The web server the policy layer runs, if the front end provides one.

use super::{WebHost, WebStatus};

pub(super) struct WebServer {
    /// The web front end; `None` once shutdown begins and in tests.
    pub(super) host: Option<Box<dyn WebHost>>,
    pub(super) status: WebStatus,
}
