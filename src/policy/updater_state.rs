//! What the policy layer remembers about app updates.

use super::{update, UnboundedSender, UpdateConfig, UpdateMsg};

pub(super) struct UpdaterState {
    pub(super) config: UpdateConfig,
    pub(super) available: Option<update::Available>,
    pub(super) installing: bool,
    pub(super) tx: UnboundedSender<UpdateMsg>,
}
