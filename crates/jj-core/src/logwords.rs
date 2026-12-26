//! Classifies log lines by the keywords in their text; used by the desktop and web front ends.

use serde::{Deserialize, Serialize};

pub const DEFAULT_ERROR: &str = "failed|could not|error|not found|unknown|broken|crash|problem:|unexpectedly|interrupt|denied|stalled";
pub const DEFAULT_WARN: &str = "inactive|ignored|limit|warning|not armed|cannot|already monitored|unmatched|restarting|lower priority|not confirmed|reset:|auto-deleted|skipping|waiting";
pub const DEFAULT_GOOD: &str = "recording started|new from|ready|up to date|enabled|cleared|no problems";
pub const DEFAULT_ERROR_NOT: &str = "reset:";
pub const DEFAULT_WARN_NOT: &str = "";
pub const DEFAULT_GOOD_NOT: &str = "";

/// Keyword and not-word lists (separated by `|`) that colour Engine log messages.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LogWords {
    pub error: String,
    pub warn: String,
    pub good: String,
    pub error_not: String,
    pub warn_not: String,
    pub good_not: String,
}

impl Default for LogWords {
    fn default() -> Self {
        LogWords {
            error: DEFAULT_ERROR.to_string(),
            warn: DEFAULT_WARN.to_string(),
            good: DEFAULT_GOOD.to_string(),
            error_not: DEFAULT_ERROR_NOT.to_string(),
            warn_not: DEFAULT_WARN_NOT.to_string(),
            good_not: DEFAULT_GOOD_NOT.to_string(),
        }
    }
}

/// How a log message is coloured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Error,
    Warn,
    Good,
    Info,
}

impl Level {
    /// The name the web UI knows the level by.
    pub fn name(self) -> &'static str {
        match self {
            Level::Error => "error",
            Level::Warn => "warn",
            Level::Good => "good",
            Level::Info => "info",
        }
    }
}

/// One colour's words and not words, split and lowercased once.
#[derive(Clone, Default)]
struct Rule {
    words: Vec<String>,
    not: Vec<String>,
}

impl Rule {
    fn new(words_list: &str, not_list: &str) -> Self {
        Rule { words: words(words_list), not: words(not_list) }
    }

    /// True when the message has a word of the colour and none of its not words.
    fn hits(&self, m: &str) -> bool {
        self.words.iter().any(|w| m.contains(w.as_str())) && !self.not.iter().any(|w| m.contains(w.as_str()))
    }
}

/// The keyword rules of the three colours.
#[derive(Clone, Default)]
pub struct Matcher {
    error: Rule,
    warn: Rule,
    good: Rule,
}

fn words(list: &str) -> Vec<String> {
    list.split('|').map(|w| w.trim().to_lowercase()).filter(|w| !w.is_empty()).collect()
}

impl Matcher {
    pub fn new(w: &LogWords) -> Self {
        Matcher { error: Rule::new(&w.error, &w.error_not), warn: Rule::new(&w.warn, &w.warn_not), good: Rule::new(&w.good, &w.good_not) }
    }

    /// The level of a message: errors win over warnings, warnings over good news.
    pub fn level(&self, message: &str) -> Level {
        let m = message.to_lowercase();
        if self.error.hits(&m) {
            Level::Error
        } else if self.warn.hits(&m) {
            Level::Warn
        } else if self.good.hits(&m) {
            Level::Good
        } else {
            Level::Info
        }
    }
}

/// Splits `YYYY-MM-DD HH:MM:SS  text` into the timestamp and the text; the timestamp is empty when absent.
pub fn split_stamp(line: &str) -> (&str, &str) {
    let b = line.as_bytes();
    let stamped = b.len() >= 21 && b[4] == b'-' && b[7] == b'-' && b[10] == b' ' && b[13] == b':' && b[16] == b':' && &b[19..21] == b"  ";
    if stamped { (&line[..19], &line[21..]) } else { ("", line) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blank() -> LogWords {
        LogWords { error: String::new(), warn: String::new(), good: String::new(), error_not: String::new(), warn_not: String::new(), good_not: String::new() }
    }

    fn matcher(e: &str, w: &str, g: &str) -> Matcher {
        Matcher::new(&LogWords { error: e.into(), warn: w.into(), good: g.into(), ..blank() })
    }

    #[test]
    fn errors_win_over_warnings_and_good() {
        let m = matcher("failed", "limit", "is live");
        assert_eq!(m.level("x is live"), Level::Good);
        assert_eq!(m.level("limit reached"), Level::Warn);
        assert_eq!(m.level("LIMIT failed"), Level::Error);
        assert_eq!(m.level("plain"), Level::Info);
    }

    #[test]
    fn empty_words_never_match() {
        assert_eq!(matcher("||", " ", "").level("anything"), Level::Info);
    }

    #[test]
    fn not_words_veto_only_their_own_colour() {
        let m = Matcher::new(&LogWords { error: "error".into(), error_not: "reset:".into(), warn: "reset:|cannot".into(), ..blank() });
        assert_eq!(m.level("error_patterns reset: x"), Level::Warn);
        assert_eq!(m.level("error found"), Level::Error);
        assert_eq!(m.level("RESET: cannot save"), Level::Warn);
    }

    #[test]
    fn defaults_colour_resets_amber_and_stalled_red() {
        let m = Matcher::new(&LogWords::default());
        assert_eq!(m.level("gui.json error_patterns reset: a -> b"), Level::Warn);
        assert_eq!(m.level("recording stalled"), Level::Error);
        assert_eq!(m.level("skipping x"), Level::Warn);
    }

    #[test]
    fn splits_the_timestamp() {
        assert_eq!(split_stamp("2026-11-24 10:00:00  hello"), ("2026-11-24 10:00:00", "hello"));
        assert_eq!(split_stamp("no stamp"), ("", "no stamp"));
    }
}
