//! The web server the policy layer runs, if the front end provides one.

use super::{WebHost, WebStatus};

pub(super) struct WebServer {
    /// The web front end; `None` once shutdown begins and in tests.
    pub(super) host: Option<Box<dyn WebHost>>,
    pub(super) status: WebStatus,
}

impl WebServer {
    /// The log line for a change from the current status to `new`. `host` is only asked when one is needed.
    pub(super) fn change_line(&self, new: &WebStatus, host: impl FnOnce() -> String) -> Option<String> {
        match new {
            WebStatus::Running { port } => Some(format!("Web UI running at http://{}:{port}", host())),
            WebStatus::Failed(e) => Some(format!("Web UI could not start: {e}")),
            WebStatus::NoLogin => Some("Web UI is on but needs a username and a password".to_string()),
            WebStatus::Off => matches!(self.status, WebStatus::Running { .. }).then(|| "Web UI stopped".to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stopping_is_only_logged_after_the_server_ran() {
        let mut web = WebServer { host: None, status: WebStatus::Off };
        let host = || "pc".to_string();
        assert_eq!(web.change_line(&WebStatus::Off, host), None);
        let running = WebStatus::Running { port: 8080 };
        assert_eq!(web.change_line(&running, host), Some("Web UI running at http://pc:8080".to_string()));
        web.status = running;
        assert_eq!(web.change_line(&WebStatus::Off, host), Some("Web UI stopped".to_string()));
    }
}
