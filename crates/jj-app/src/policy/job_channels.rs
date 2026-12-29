//! The channels the policy layer hands work to its background tasks on.

use super::{FileJob, GqlJob, ProbeMsg, UnboundedReceiver, UnboundedSender};

pub(super) struct JobChannels {
    pub(super) files: UnboundedSender<FileJob>,
    pub(super) gql: UnboundedSender<GqlJob>,
    pub(super) probes: UnboundedSender<ProbeMsg>,
    pub(super) probes_rx: Option<UnboundedReceiver<ProbeMsg>>,
}
