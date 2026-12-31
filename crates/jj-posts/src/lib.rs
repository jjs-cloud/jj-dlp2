//! The Posts domain: checks accounts for new posts, downloads them and keeps the post library.

// Kept under these names so that `crate::settings` and the others resolve.
use jj_core::checkqueue;
use jj_core::delay;
use jj_core::procs;
use jj_model as api;
use jj_model::reset_rules;
use jj_foundation::disabled;
use jj_foundation::logfile;
use jj_foundation::notify;
use jj_foundation::persist;
use jj_foundation::settings;
use jj_foundation::sites;
use jj_foundation::template;
use jj_foundation::uilog;
use jj_engine as engine;
use jj_files::filemgr;
#[cfg(all(test, unix))]
use jj_foundation::testutil;

pub mod posts;
