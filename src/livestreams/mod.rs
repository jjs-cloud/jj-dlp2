//! The Livestreams domain: what counts as live, what should record, and what a recording's state means.
//! Nothing here sends commands or events; `policy` acts on the answers.

pub(crate) mod admission;
pub(crate) mod catalog;
pub(crate) mod check_rules;
pub(crate) mod decision;
pub(crate) mod evictions;
pub(crate) mod files;
pub(crate) mod gql;
pub(crate) mod live;
pub(crate) mod parts_state;
pub(crate) mod priority;
pub(crate) mod probe;
pub(crate) mod quality;
pub(crate) mod quick;
pub(crate) mod restarts;
pub(crate) mod schedule;
pub(crate) mod segments;
pub(crate) mod stalls;
pub(crate) mod warnings;

// Names the modules share.
use crate::api::{RecorderId, StreamerId};
use crate::{notify, outpath};
use live::PartRecord;
use segments::{Splitter, Step};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::Instant;
