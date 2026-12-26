//! The priority of a check.

use serde::{Deserialize, Serialize};

/// How often a streamer or account is checked; each level has its own interval on its site.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum CheckPriority {
    Highest,
    High,
    #[default]
    Normal,
    Low,
    Lowest,
}

impl CheckPriority {
    pub const ALL: [CheckPriority; 5] = [CheckPriority::Highest, CheckPriority::High, CheckPriority::Normal, CheckPriority::Low, CheckPriority::Lowest];

    /// Position from Highest (0) to Lowest (4).
    pub fn rank(self) -> usize {
        Self::ALL.iter().position(|p| *p == self).unwrap_or(2)
    }

    /// The next level up, or itself at Highest.
    pub fn raised(self) -> CheckPriority {
        Self::ALL[self.rank().saturating_sub(1)]
    }
}

impl std::fmt::Display for CheckPriority {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            CheckPriority::Highest => "Highest",
            CheckPriority::High => "High",
            CheckPriority::Normal => "Normal",
            CheckPriority::Low => "Low",
            CheckPriority::Lowest => "Lowest",
        })
    }
}
