//! The file library: scanning, sorting, file operations, ownership records and ffmpeg jobs.

// Kept under these names so that `crate::settings` and the others resolve.
use jj_core::procs;
use jj_model as api;
use jj_foundation::layout;
use jj_foundation::persist;
use jj_foundation::settings;
use jj_foundation::template;
use jj_foundation::uilog;
use jj_engine as engine;

pub mod filemgr;
