//! The Livestreams domain: what counts as live, what should record, and what a recording's state means.
//! Nothing here sends commands or events; `policy` acts on the answers.

pub mod admission;
pub mod catalog;
pub mod check_rules;
pub mod decision;
pub mod evictions;
pub mod files;
pub mod gql;
pub mod live;
pub mod parts_state;
pub mod priority;
pub mod probe;
pub mod quality;
pub mod quick;
pub mod restarts;
pub mod schedule;
pub mod segments;
pub mod stalls;
pub mod warnings;

// Names the modules share.
use crate::api::{RecorderId, StreamerId};
use crate::{notify, outpath};
use live::PartRecord;
use segments::{Splitter, Step};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::Instant;
mod xbroadcast;

/// The site rules the engine is started with.
pub fn site_rules() -> crate::api::SiteRules {
    crate::api::SiteRules { live_plugin: crate::sites::plugins::live_plugin, broadcasts: &xbroadcast::XBroadcasts }
}
