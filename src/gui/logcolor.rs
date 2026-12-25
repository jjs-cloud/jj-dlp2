//! The desktop colours of the log levels; the matching itself is in `crate::logwords`.

use super::skin::Skin;
use iced::Color;

pub use crate::logwords::{split_stamp, Level, Matcher};

/// Which keyword list a Settings field edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WordList {
    Error,
    Warn,
    Good,
    ErrorNot,
    WarnNot,
    GoodNot,
}

impl Level {
    /// The skin colour of the level.
    pub fn color(self, s: Skin) -> Color {
        match self {
            Level::Error => s.danger,
            Level::Warn => s.warn,
            Level::Good => s.live,
            Level::Info => s.text,
        }
    }
}
