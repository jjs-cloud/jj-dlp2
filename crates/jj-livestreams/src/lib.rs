//! The Livestreams domain: what counts as live, what should record and what a recording’s state means.
//! It also supplies the engine with the Livestreams site rules.

// Kept under these names so that `crate::settings` and the others resolve.
use jj_core::procs;
use jj_model as api;
use jj_foundation::notify;
use jj_foundation::outpath;
use jj_foundation::persist;
use jj_foundation::settings;
use jj_foundation::sites;
use jj_engine as engine;

pub mod livestreams;
