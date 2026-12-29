//! What every layer of jj-dlp builds on: stored settings and preferences, saving, logs, notifications,
//! output paths, argument templates, the site presets and the per-site off switches. It knows nothing about the engine, the domains or a front end.
//!
//! The `test-support` feature is for the tests of crates above this one: it keeps their runs off the
//! real config files and shares the fake yt-dlp helpers.

use jj_model as api;
use jj_core::disks;
use jj_core::logwords;
use jj_core::partname;
use jj_model::reset_rules;

pub mod crash;
pub mod disabled;
pub mod instance;
pub mod layout;
pub mod logfile;
pub mod notify;
pub mod outpath;
pub mod perf;
pub mod persist;
pub mod prefs;
pub mod settings;
pub mod sites;
pub mod template;
pub mod uilog;
#[cfg(all(unix, any(test, feature = "test-support")))]
pub mod testutil;
