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

#[derive(Debug, Clone)]
pub enum LogMsg {
    Filter(String),
    Words(logcolor::WordList, String),
    ResetWords,
}

impl LogPanel {
    pub(super) fn update(&mut self, msg: LogMsg) {
        match msg {
            LogMsg::Filter(v) => self.filter = v,
            LogMsg::Words(which, v) => {
                match which {
                    logcolor::WordList::Error => self.words.error = v,
                    logcolor::WordList::Warn => self.words.warn = v,
                    logcolor::WordList::Good => self.words.good = v,
                    logcolor::WordList::ErrorNot => self.words.error_not = v,
                    logcolor::WordList::WarnNot => self.words.warn_not = v,
                    logcolor::WordList::GoodNot => self.words.good_not = v,
                }
                self.words_changed();
            }
            LogMsg::ResetWords => {
                self.words = prefs::LogWords::default();
                self.words_changed();
            }
        }
    }

    /// The most lines the Engine log keeps, rounded to hundreds and kept within its limits.
    pub(super) fn set_lines(&mut self, dragged: f32) {
        self.lines = ((dragged / 100.0).round() * 100.0).clamp(prefs::LOG_LINES_MIN_LIMIT, prefs::LOG_LINES_MAX_LIMIT);
    }

    fn words_changed(&mut self) {
        self.matcher = logcolor::Matcher::new(&self.words);
        prefs::save_log_words(&self.words);
    }
}
