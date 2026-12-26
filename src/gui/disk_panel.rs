//! State of the drive list and low-space limits on screen.

use crate::disks;
use std::path::PathBuf;

pub(super) struct DiskPanel {
    pub(super) snapshot: disks::Snapshot,
    pub(super) extra_drives: Vec<PathBuf>,
    pub(super) drive_order: Vec<PathBuf>,
    pub(super) limits: disks::Limits,
    pub(super) low_gb_text: String,
    pub(super) low_percent_text: String,
    pub(super) dirty: bool,
    pub(super) busy: bool,
    pub(super) at: u64,
}
