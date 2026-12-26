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

impl DiskPanel {
    /// Keeps the digits typed into the GB box and returns the limits they give; blank means the default.
    pub(super) fn type_low_gb(&mut self, text: String) -> disks::Limits {
        self.low_gb_text = text.chars().filter(char::is_ascii_digit).take(6).collect();
        let low_gb = self.low_gb_text.parse().unwrap_or(disks::DEFAULT_LOW_GB);
        disks::Limits { low_gb, ..self.limits }
    }

    /// The same for the percentage box, which goes no higher than 100.
    pub(super) fn type_low_percent(&mut self, text: String) -> disks::Limits {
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
