//! Matches recorder output lines against a site's interrupt and error patterns.

use crate::api::{Site, WarnKind};

/// A site's patterns, parsed. A kind with its Warn and Notify switches both off has none.
#[derive(Debug, Default)]
pub struct Matcher {
    interrupt: Vec<String>,
    error: Vec<String>,
}

/// Splits `|`-separated phrases into trimmed lowercase patterns, dropping empty ones.
fn parse_patterns(text: &str) -> Vec<String> {
    text.split('|').map(|p| p.trim().to_lowercase()).filter(|p| !p.is_empty()).collect()
}

/// The first of the lowercase `patterns` that the lowercase `line` contains.
fn first_match<'a>(line: &str, patterns: &'a [String]) -> Option<&'a str> {
    patterns.iter().map(String::as_str).find(|p| line.contains(p))
}

impl Matcher {
    pub fn of(site: &Site) -> Self {
        let patterns = |on: bool, text: &str| if on { parse_patterns(text) } else { Vec::new() };
        Self {
            interrupt: patterns(site.warnings.warn_interrupts || site.alerts.notify_interrupts, &site.warnings.interrupt_patterns),
            error: patterns(site.warnings.warn_errors || site.alerts.notify_errors, &site.warnings.error_patterns),
        }
    }

    /// Each kind the line matches, with the pattern that matched it.
    pub fn matches(&self, line: &str) -> Vec<(WarnKind, &str)> {
        if self.interrupt.is_empty() && self.error.is_empty() {
            return Vec::new();
        }
        let low = line.to_lowercase();
        [(WarnKind::Interrupt, &self.interrupt), (WarnKind::Error, &self.error)]
            .into_iter()
            .filter_map(|(kind, patterns)| first_match(&low, patterns).map(|p| (kind, p)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_split_trim_and_skip_blanks() {
        assert_eq!(parse_patterns(" Packet corrupt | timestamp discontinuity ||"), ["packet corrupt", "timestamp discontinuity"]);
        assert!(parse_patterns("  ").is_empty());
        assert_eq!(first_match("a packet corrupt b", &["x".to_string(), "packet corrupt".to_string()]), Some("packet corrupt"));
        assert_eq!(first_match("anything", &[]), None);
    }
}
