//! State of the Log tab and how log lines are shown.

use super::{LogTab, logcolor, prefs};

pub(super) struct LogPanel {
    pub(super) tab: LogTab,
    /// Text the Engine log is filtered by; not saved.
    pub(super) filter: String,
    pub(super) lines: f32,
    pub(super) words: prefs::LogWords,
    pub(super) matcher: logcolor::Matcher,
}
