//! State of the app updater on screen.

use super::{UpdateConfig, UpdateInfo, UpdateStage};

pub(super) struct UpdatePanel {
    pub(super) info: Option<UpdateInfo>,
    pub(super) stage: UpdateStage,
    pub(super) error: Option<String>,
    pub(super) config: UpdateConfig,
    pub(super) changelog_open: bool,
}
