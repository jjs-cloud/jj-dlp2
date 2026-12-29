//! The application layer: coordinates the engine and the domains, and owns startup resets and the changelog.
//! It reaches a web front end only through `policy::WebHost`.

// Kept under these names so that `crate::settings` and the others resolve.
use jj_core::netinfo;
use jj_core::partname;
use jj_core::password;
use jj_model as api;
use jj_model::reset_rules;
use jj_foundation::disabled;
use jj_foundation::instance;
use jj_foundation::layout;
use jj_foundation::logfile;
use jj_foundation::notify;
use jj_foundation::outpath;
use jj_foundation::perf;
use jj_foundation::persist;
use jj_foundation::prefs;
use jj_foundation::settings;
use jj_foundation::sites;
use jj_foundation::uilog;
use jj_engine as engine;
use jj_files::filemgr;
use jj_posts::posts;
use jj_livestreams::livestreams;
#[cfg(all(test, unix))]
use jj_foundation::testutil;

pub mod changelog;
pub mod policy;
pub mod resets;
