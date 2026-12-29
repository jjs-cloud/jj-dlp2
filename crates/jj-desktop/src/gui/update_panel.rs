//! State of the app updater on screen.

use super::{PolicyCommand, UpdateEvent, UpdateConfig, UpdateInfo, UpdateStage};

pub(super) struct UpdatePanel {
    pub(super) info: Option<UpdateInfo>,
    pub(super) stage: UpdateStage,
    pub(super) error: Option<String>,
    pub(super) config: UpdateConfig,
    pub(super) changelog_open: bool,
}

#[derive(Debug, Clone)]
pub enum UpdaterMsg {
    Clicked,
    Cancel,
    Confirm,
    CheckNow,
    ShowChangelog,
    CloseChangelog,
    SetChecks(bool),
    SetIncludeRc(bool),
}

impl UpdatePanel {
    /// Applies a button or switch, and returns the command to send, if any.
    pub(super) fn update(&mut self, msg: UpdaterMsg) -> Option<PolicyCommand> {
        match msg {
            UpdaterMsg::Clicked if self.info.is_some() => {
                self.error = None;
                self.stage = UpdateStage::Confirm;
            }
            UpdaterMsg::Confirm if self.info.is_some() => {
                self.stage = UpdateStage::Installing;
                return Some(PolicyCommand::InstallUpdate);
            }
            UpdaterMsg::Clicked | UpdaterMsg::Confirm => {}
            UpdaterMsg::Cancel => self.stage = UpdateStage::Idle,
            UpdaterMsg::CheckNow => return Some(PolicyCommand::CheckForUpdate),
            UpdaterMsg::ShowChangelog => self.changelog_open = true,
            UpdaterMsg::CloseChangelog => {
                self.changelog_open = false;
                crate::changelog::mark_seen();
            }
            UpdaterMsg::SetChecks(on) => {
                self.config.enabled = on;
                return Some(PolicyCommand::SetUpdateConfig(self.config));
            }
            UpdaterMsg::SetIncludeRc(on) => {
                self.config.include_rc = on;
                return Some(PolicyCommand::SetUpdateConfig(self.config));
            }
        }
        None
    }

    pub(super) fn on_event(&mut self, ev: UpdateEvent) {
        match ev {
            UpdateEvent::Config(cfg) => self.config = cfg,
            UpdateEvent::Available { version, is_rc } => self.info = Some(UpdateInfo { version, is_rc }),
            UpdateEvent::NoUpdate => {
                if self.stage != UpdateStage::Installing {
                    self.info = None;
                    self.stage = UpdateStage::Idle;
                }
            }
            UpdateEvent::Downloading => self.stage = UpdateStage::Installing,
            UpdateEvent::Failed(e) => {
                self.error = Some(e);
                self.stage = UpdateStage::Idle;
            }
            UpdateEvent::Restarting => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_update_does_not_interrupt_an_install() {
        let mut panel = UpdatePanel { info: None, stage: UpdateStage::Idle, error: None, config: UpdateConfig::default(), changelog_open: false };
        panel.on_event(UpdateEvent::Downloading);
        panel.on_event(UpdateEvent::NoUpdate);
        assert!(panel.stage == UpdateStage::Installing);
        panel.on_event(UpdateEvent::Failed("offline".into()));
        assert!(panel.stage == UpdateStage::Idle);
        assert_eq!(panel.error.as_deref(), Some("offline"));
    }
}
