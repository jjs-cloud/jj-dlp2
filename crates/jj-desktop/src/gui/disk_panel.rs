//! State of the drive list and low-space limits on screen, and everything the user can do to it.

use crate::disks;
use crate::prefs;
use std::path::{Path, PathBuf};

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

#[derive(Debug, Clone)]
pub enum DiskMsg {
    AddDrive(PathBuf),
    RemoveDrive(PathBuf),
    MoveDrive(PathBuf, isize),
    DiskShowPercent(bool),
    DiskShowFree(bool),
    DiskLowGb(String),
    DiskLowPercent(String),
    DisksRefreshed(disks::Snapshot),
}

impl DiskPanel {
    /// Applies a message. Nothing outside the panel has to act on it.
    pub(super) fn update(&mut self, msg: DiskMsg) {
        match msg {
            DiskMsg::AddDrive(mount) => self.add_drive(mount),
            DiskMsg::RemoveDrive(mount) => self.remove_drive(&mount),
            DiskMsg::MoveDrive(mount, delta) => self.move_drive(&mount, delta),
            DiskMsg::DiskShowPercent(on) => self.set_limits(disks::Limits { show_percent: on, ..self.limits }),
            DiskMsg::DiskShowFree(on) => self.set_limits(disks::Limits { show_free: on, ..self.limits }),
            DiskMsg::DiskLowGb(text) => {
                let limits = self.type_low_gb(text);
                self.set_limits(limits);
            }
            DiskMsg::DiskLowPercent(text) => {
                let limits = self.type_low_percent(text);
                self.set_limits(limits);
            }
            DiskMsg::DisksRefreshed(snapshot) => {
                self.snapshot = snapshot;
                self.busy = false;
                self.apply_drive_order();
            }
        }
    }

    /// Sorts the tracked drives by the saved order; drives not in it keep their place at the end.
    fn apply_drive_order(&mut self) {
        let order = &self.drive_order;
        self.snapshot.disks.sort_by_key(|d| order.iter().position(|m| *m == d.mount).unwrap_or(usize::MAX));
    }

    /// Moves a tracked drive `delta` places in the list and saves the order.
    fn move_drive(&mut self, mount: &Path, delta: isize) {
        let mut order: Vec<PathBuf> = self.snapshot.disks.iter().map(|d| d.mount.clone()).collect();
        let Some(i) = order.iter().position(|m| m == mount) else { return };
        let j = (i as isize + delta).clamp(0, order.len() as isize - 1) as usize;
        let m = order.remove(i);
        order.insert(j, m);
        prefs::save_drive_order(&order.iter().map(|m| m.to_string_lossy().into_owned()).collect::<Vec<_>>());
        self.drive_order = order;
        self.apply_drive_order();
    }

    /// Applies and saves the disk-space display settings.
    fn set_limits(&mut self, limits: disks::Limits) {
        self.limits = limits;
        disks::set_limits(limits);
        prefs::save_disk_limits(limits);
    }

    fn add_drive(&mut self, mount: PathBuf) {
        if !self.extra_drives.contains(&mount) {
            self.extra_drives.push(mount);
            self.save_drives();
        }
    }

    fn remove_drive(&mut self, mount: &Path) {
        self.extra_drives.retain(|m| m.as_path() != mount);
        self.save_drives();
    }

    fn save_drives(&mut self) {
        let list: Vec<String> = self.extra_drives.iter().map(|m| m.to_string_lossy().into_owned()).collect();
        prefs::save_extra_drives(&list);
        self.dirty = true;
    }

    /// Keeps the digits typed into the GB box and returns the limits they give; blank means the default.
    fn type_low_gb(&mut self, text: String) -> disks::Limits {
        self.low_gb_text = text.chars().filter(char::is_ascii_digit).take(6).collect();
        let low_gb = self.low_gb_text.parse().unwrap_or(disks::DEFAULT_LOW_GB);
        disks::Limits { low_gb, ..self.limits }
    }

    /// The same for the percentage box, which goes no higher than 100.
    fn type_low_percent(&mut self, text: String) -> disks::Limits {
        let mut text: String = text.chars().filter(char::is_ascii_digit).take(3).collect();
        if text.parse::<u64>().is_ok_and(|n| n > 100) {
            text = "100".to_string();
        }
        let low_percent = text.parse().unwrap_or(disks::DEFAULT_LOW_PERCENT);
        self.low_percent_text = text;
        disks::Limits { low_percent, ..self.limits }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_limits_keep_digits_and_cap_the_percentage() {
        let mut panel = DiskPanel {
            snapshot: disks::Snapshot::default(),
            extra_drives: Vec::new(),
            drive_order: Vec::new(),
            limits: disks::Limits::default(),
            low_gb_text: String::new(),
            low_percent_text: String::new(),
            dirty: false,
            busy: false,
            at: 0,
        };
        assert_eq!(panel.type_low_gb("5 GB".into()).low_gb, 5);
        assert_eq!(panel.low_gb_text, "5");
        assert_eq!(panel.type_low_gb(String::new()).low_gb, disks::DEFAULT_LOW_GB);
        assert_eq!(panel.type_low_percent("250".into()).low_percent, 100);
        assert_eq!(panel.low_percent_text, "100");
    }
}
