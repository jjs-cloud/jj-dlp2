//! App updates: what is known about them, and the background checks and downloads.
//!
//! Nothing here reaches into the rest of the policy layer: each call returns what to report.

use super::{update, UnboundedSender, UpdateConfig, UpdateEvent};

/// Results of background update work, fed back into the policy loop.
pub(super) enum UpdateMsg {
    Checked { manual: bool, result: Result<Option<update::Available>, String> },
    Staged(Result<update::Staged, String>),
}

/// What the result of background work asks the policy layer to do, in this order.
#[derive(Default)]
pub(super) struct Outcome {
    pub(super) log: Option<String>,
    pub(super) event: Option<UpdateEvent>,
    /// An update is staged, so the app has to stop for it.
    pub(super) shut_down: bool,
}

pub(super) struct Updater {
    config: UpdateConfig,
    available: Option<update::Available>,
    installing: bool,
    /// A downloaded update, installed once the policy layer has stopped.
    staged: Option<update::Staged>,
    tx: UnboundedSender<UpdateMsg>,
}

impl Updater {
    pub(super) fn new(config: UpdateConfig, tx: UnboundedSender<UpdateMsg>) -> Self {
        Self { config, available: None, installing: false, staged: None, tx }
    }

    /// Takes the downloaded update, if one is waiting to be installed.
    pub(super) fn take_staged(&mut self) -> Option<update::Staged> {
        self.staged.take()
    }

    pub(super) fn config_event(&self) -> UpdateEvent {
        UpdateEvent::Config(self.config)
    }

    /// The report of a newer release, while one is known.
    pub(super) fn available_event(&self) -> Option<UpdateEvent> {
        self.available.as_ref().map(|a| UpdateEvent::Available { version: a.version.clone(), is_rc: a.is_rc })
    }

    /// Takes in `config`; true when it differs from the one held.
    pub(super) fn set_config(&mut self, config: UpdateConfig) -> bool {
        let changed = config != self.config;
        self.config = config;
        changed
    }

    /// Starts a background release check; `manual` checks run even when automatic ones are off.
    pub(super) fn check(&mut self, manual: bool) -> Option<UpdateEvent> {
        if self.installing || cfg!(test) {
            return None;
        }
        if !self.config.enabled && !manual {
            return self.available.take().map(|_| UpdateEvent::NoUpdate);
        }
        let include_rc = self.config.include_rc;
        let tx = self.tx.clone();
        tokio::task::spawn_blocking(move || {
            let _ = tx.send(UpdateMsg::Checked { manual, result: update::check(include_rc) });
        });
        None
    }

    /// Starts downloading the available update in the background; `None` when there is nothing to start.
    pub(super) fn install(&mut self) -> Option<Outcome> {
        if self.installing {
            return None;
        }
        let a = self.available.clone()?;
        self.installing = true;
        let log = format!("downloading update v{}", a.version);
        let tx = self.tx.clone();
        tokio::task::spawn_blocking(move || {
            let _ = tx.send(UpdateMsg::Staged(update::download(&a)));
        });
        Some(Outcome { log: Some(log), event: Some(UpdateEvent::Downloading), shut_down: false })
    }

    pub(super) fn on_msg(&mut self, msg: UpdateMsg) -> Outcome {
        match msg {
            UpdateMsg::Checked { result: Err(e), .. } => Outcome { log: Some(e), ..Outcome::default() },
            UpdateMsg::Checked { result: Ok(Some(a)), .. } => {
                self.available = Some(a);
                Outcome { event: self.available_event(), ..Outcome::default() }
            }
            UpdateMsg::Checked { manual, result: Ok(None) } => {
                self.available = None;
                Outcome {
                    log: manual.then(|| format!("jj-dlp v{} is up to date", update::CURRENT)),
                    event: Some(UpdateEvent::NoUpdate),
                    shut_down: false,
                }
            }
            UpdateMsg::Staged(Ok(staged)) => {
                let log = format!("update v{} ready; restarting", staged.version);
                self.staged = Some(staged);
                Outcome { log: Some(log), event: Some(UpdateEvent::Restarting), shut_down: true }
            }
            UpdateMsg::Staged(Err(e)) => {
                self.installing = false;
                Outcome { log: Some(format!("update failed: {e}")), event: Some(UpdateEvent::Failed(e)), shut_down: false }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn updater() -> Updater {
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        Updater::new(UpdateConfig::default(), tx)
    }

    #[test]
    fn a_failed_install_can_be_tried_again() {
        let mut u = updater();
        u.installing = true;
        let out = u.on_msg(UpdateMsg::Staged(Err("no space".into())));
        assert!(!u.installing && !out.shut_down);
        assert_eq!(out.log.as_deref(), Some("update failed: no space"));
    }

    #[test]
    fn only_a_manual_check_reports_being_up_to_date() {
        let mut u = updater();
        assert!(u.on_msg(UpdateMsg::Checked { manual: false, result: Ok(None) }).log.is_none());
        assert!(u.on_msg(UpdateMsg::Checked { manual: true, result: Ok(None) }).log.is_some());
    }

    #[test]
    fn nothing_is_installed_without_a_release() {
        assert!(updater().install().is_none());
    }
}
