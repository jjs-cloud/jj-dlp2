//! The web front end.

// Kept under these names so that `crate::settings` and the others resolve.
use jj_core::logwords;
use jj_core::password;
use jj_core::procs;
use jj_model as api;
use jj_foundation::logfile;
use jj_foundation::prefs;
use jj_foundation::settings;
use jj_foundation::sites;
use jj_files::filemgr;
use jj_posts::posts;
use jj_app::policy;

pub mod web;
