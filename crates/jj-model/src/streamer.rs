//! A streamer, its own options and its schedule.

use crate::*;
use chrono::{NaiveDateTime, NaiveTime};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Streamer {
    pub id: StreamerId,
    pub site_id: SiteId,
    pub name: String,
    pub url: String,
    pub enabled: bool,
    pub options: StreamerOptions,
    /// When the schedule last switched this streamer on or off; owned by the policy layer.
    pub schedule_runs: ScheduleRuns,
}

/// Per-streamer options edited from the streamer's settings panel.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct StreamerOptions {
    /// Write the recorder's stdout to this streamer's log file.
    pub log_stdout: bool,
    /// Write the recorder's stderr to this streamer's log file.
    pub log_stderr: bool,
    /// Overrides the site's subfolder layout; `None` inherits it.
    pub folder_layout: Option<FolderLayout>,
    /// Overrides the site's notification switch; `None` inherits it.
    pub notify: Option<bool>,
    /// Wait `intro_delay_minutes` after the stream goes live before recording.
    pub intro_delay_enabled: bool,
    /// Minutes to wait when the intro delay is enabled; 0 means no delay.
    pub intro_delay_minutes: u64,
    /// Record from the start and split the intro into its own part instead of waiting; `None` is off.
    pub intro_delay_split: Option<bool>,
    /// Overrides the site's split switch; `None` inherits it.
    pub split: Option<bool>,
    /// Minutes per part when splitting is on; blank uses the site's.
    pub split_minutes: Option<u64>,
    /// Overrides the site's auto-suffix switch; `None` inherits it.
    pub auto_suffix: Option<bool>,
    /// Automatic enabling and disabling of the streamer.
    pub schedule: Schedule,
    /// Records even when the recording limit is reached; owned by the Priority tab.
    #[serde(default)]
    pub always_record: bool,
    /// Overrides the site's upgrade-quality switch; `None` inherits it.
    #[serde(default)]
    pub upgrade_quality: Option<bool>,
    /// Overrides the site's quick-check switch; `None` inherits it.
    #[serde(default)]
    pub quick_check: Option<bool>,
    /// How often this streamer is checked; the site sets the seconds for each level.
    #[serde(default)]
    pub priority: CheckPriority,
    /// Stops this streamer from being checked; a recording already running carries on.
    #[serde(default)]
    pub pause_checking: bool,
    /// Replaces the site's recorder arguments for this streamer; blank inherits them.
    #[serde(default)]
    pub recorder_args: String,
}

/// Whether a schedule runs once or repeats weekly.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScheduleMode {
    #[default]
    OneOff,
    Recurring,
}

impl ScheduleMode {
    pub const ALL: [ScheduleMode; 2] = [ScheduleMode::OneOff, ScheduleMode::Recurring];
}

impl std::fmt::Display for ScheduleMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ScheduleMode::OneOff => write!(f, "One-off"),
            ScheduleMode::Recurring => write!(f, "Recurring"),
        }
    }
}

/// Times, in local time, between which a streamer is switched on and off.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Schedule {
    pub enabled: bool,
    pub mode: ScheduleMode,
    pub one_off_start: Option<NaiveDateTime>,
    pub one_off_end: Option<NaiveDateTime>,
    /// Weekdays a recurring schedule runs on, Monday first.
    pub days: [bool; 7],
    pub start_time: Option<NaiveTime>,
    pub end_time: Option<NaiveTime>,
}

/// The last time a schedule switched a streamer on and off.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ScheduleRuns {
    pub last_enable: Option<NaiveDateTime>,
    pub last_disable: Option<NaiveDateTime>,
}

impl StreamerOptions {
    /// The recorder arguments this streamer uses: its own, else the site's.
    pub fn recorder_or_site<'a>(&'a self, site: &'a Site) -> &'a str {
        let own = self.recorder_args.trim();
        if own.is_empty() { site.recorder_or_default() } else { own }
    }

    /// Minutes per part for this streamer; `None` means its recordings are not split.
    pub fn effective_split_minutes(&self, site: &Site) -> Option<u64> {
        match self.split {
            None => site.inherited_split_minutes(),
            Some(false) => None,
            Some(true) => self.split_minutes.filter(|m| *m > 0).or_else(|| site.inherited_split_minutes()),
        }
    }

    /// Minutes the intro is recorded as its own part, when the intro delay splits instead of waiting.
    pub fn intro_split_minutes(&self) -> Option<u64> {
        let on = self.intro_delay_enabled && self.intro_delay_split == Some(true);
        (on && self.intro_delay_minutes > 0).then_some(self.intro_delay_minutes)
    }

    /// Whether a restarted recording of this streamer gets a `_partN` suffix.
    pub fn effective_auto_suffix(&self, site: &Site) -> bool {
        self.auto_suffix.unwrap_or(site.split.auto_suffix)
    }

    /// Whether this streamer's recording is restarted when the stream offers a higher quality.
    pub fn effective_upgrade_quality(&self, site: &Site) -> bool {
        self.upgrade_quality.unwrap_or(site.recording.upgrade_quality)
    }

    /// Whether this streamer is re-checked on its own shortly after its recording ends.
    pub fn effective_quick_check(&self, site: &Site) -> bool {
        self.quick_check.unwrap_or(site.checking.quick_check)
    }
}
