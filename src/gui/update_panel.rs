//! State of the app updater on screen.

use super::{UpdateEvent, UpdateConfig, UpdateInfo, UpdateStage};

pub(super) struct UpdatePanel {
    pub(super) info: Option<UpdateInfo>,
    pub(super) stage: UpdateStage,
    pub(super) error: Option<String>,
    pub(super) config: UpdateConfig,
    pub(super) changelog_open: bool,
}

impl UpdatePanel {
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
