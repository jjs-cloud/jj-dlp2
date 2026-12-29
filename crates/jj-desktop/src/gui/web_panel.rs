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

#[derive(Debug, Clone)]
pub enum WebMsg {
    Toggle(bool),
    PortEdit(String),
    UserEdit(String),
    PassEdit(String),
    Apply,
}

impl WebPanel {
    /// Applies an edit. When the settings have to be saved, returns `Some`, holding the new on/off state if the switch was used.
    pub(super) fn update(&mut self, msg: WebMsg) -> Option<Option<bool>> {
        match msg {
            WebMsg::Toggle(on) => return Some(Some(on)),
            WebMsg::Apply => return Some(None),
            WebMsg::PortEdit(v) => self.port = v.chars().filter(char::is_ascii_digit).take(5).collect(),
            WebMsg::UserEdit(v) => self.user = v,
            WebMsg::PassEdit(v) => self.pass = v,
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_only_edits_and_the_port_takes_digits() {
        let mut panel = WebPanel { status: WebStatus::Off, ip: None, port: String::new(), user: String::new(), pass: String::new() };
        assert_eq!(panel.update(WebMsg::PortEdit("80a80123".into())), None);
        assert_eq!(panel.port, "80801");
        assert_eq!(panel.update(WebMsg::Toggle(true)), Some(Some(true)));
        assert_eq!(panel.update(WebMsg::Apply), Some(None));
    }
}
