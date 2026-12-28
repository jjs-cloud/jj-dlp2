//! What every layer of jj-dlp builds on: stored settings, saving, logs, argument templates, the site
//! presets and the per-site off switches. It knows nothing about the engine, the domains or a front end.
//!
//! The `test-support` feature is for the tests of crates above this one: it keeps their runs off the
//! real config files and shares the fake yt-dlp helpers.

use jj_model as api;

pub mod disabled;
pub mod logfile;
pub mod perf;
pub mod persist;
pub mod settings;
pub mod sites;
pub mod template;
#[cfg(all(unix, any(test, feature = "test-support")))]
pub mod testutil;
