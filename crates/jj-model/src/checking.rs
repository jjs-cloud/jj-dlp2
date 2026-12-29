//! How sites are checked: checker output, check intervals and priority groups.

use crate::SiteId;
use serde::{Deserialize, Serialize};

/// How a site's checker output is parsed, chosen from its checker arguments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckOutput {
    /// One JSON object per stdout line (`--dump-json`).
    Json,
    /// Pipe-separated stdout lines (`--simulate --print ...`).
    Simulate,
}

impl CheckOutput {
    /// Detects the format from the arguments; `--dump-json` wins, and `None` means neither flag is present.
    pub fn detect(args: &str) -> Option<Self> {
        let has = |flags: [&str; 2]| args.split_whitespace().any(|t| flags.contains(&t));
        if has(["--dump-json", "-j"]) {
            Some(Self::Json)
        } else if has(["--simulate", "-s"]) {
            Some(Self::Simulate)
        } else {
            None
        }
    }
}

pub use jj_core::check_priority::CheckPriority;

/// The level of a priority check group: a priority, or the live lane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GroupLevel {
    Priority(CheckPriority),
    Live,
}

/// A priority check group: one site's streamers or accounts at the same priority level, or its live lane.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CheckGroup {
    site: String,
    level: GroupLevel,
    account: Option<String>,
}

impl CheckGroup {
    /// The group of a livestream site's streamers at `priority`.
    pub fn priority(site: &str, priority: CheckPriority) -> Self {
        Self { site: site.to_string(), level: GroupLevel::Priority(priority), account: None }
    }

    /// The live lane of a livestream site.
    pub fn live(site: &str) -> Self {
        Self { site: site.to_string(), level: GroupLevel::Live, account: None }
    }

    /// The group of one Posts account at `priority`.
    pub fn account(site: &str, priority: CheckPriority, account: &str) -> Self {
        Self { site: format!("{site} posts"), level: GroupLevel::Priority(priority), account: Some(account.to_string()) }
    }
}

impl std::fmt::Display for CheckGroup {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.level {
            GroupLevel::Priority(p) => write!(f, "{} \u{2013} {p}", self.site)?,
            GroupLevel::Live => write!(f, "{} \u{2013} Live", self.site)?,
        }
        match &self.account {
            Some(a) => write!(f, " ({a})"),
            None => Ok(()),
        }
    }
}

/// A priority check group that is waiting for its website's turn, and the group that has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupWait {
    pub site_id: SiteId,
    pub priority: CheckPriority,
    pub holder: String,
}

/// Seconds between checks for each priority; `None` uses that level's default.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CheckEvery {
    pub highest: Option<u64>,
    pub high: Option<u64>,
    pub normal: Option<u64>,
    pub low: Option<u64>,
    pub lowest: Option<u64>,
}

impl CheckEvery {
    /// The value set for `p`, if any.
    pub fn get(&self, p: CheckPriority) -> Option<u64> {
        match p {
            CheckPriority::Highest => self.highest,
            CheckPriority::High => self.high,
            CheckPriority::Normal => self.normal,
            CheckPriority::Low => self.low,
            CheckPriority::Lowest => self.lowest,
        }
    }

    /// Sets the value for `p`.
    pub fn set(&mut self, p: CheckPriority, v: Option<u64>) {
        match p {
            CheckPriority::Highest => self.highest = v,
            CheckPriority::High => self.high = v,
            CheckPriority::Normal => self.normal = v,
            CheckPriority::Low => self.low = v,
            CheckPriority::Lowest => self.lowest = v,
        }
    }

    /// The value for `p`, or its entry in `defaults` when blank.
    pub fn secs(&self, p: CheckPriority, defaults: &[u64; 5]) -> u64 {
        self.get(p).unwrap_or(defaults[p.rank()])
    }
}

/// What finds a streamer's live broadcast: yt-dlp checks the streamer's URL, gallery-dl lists the profile's newest posts for broadcast links.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum StreamChecker {
    #[default]
    YtDlp,
    GalleryDl,
}

impl StreamChecker {
    pub const ALL: [StreamChecker; 2] = [StreamChecker::YtDlp, StreamChecker::GalleryDl];
}

impl std::fmt::Display for StreamChecker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StreamChecker::YtDlp => write!(f, "yt-dlp"),
            StreamChecker::GalleryDl => write!(f, "gallery-dl"),
        }
    }
}
