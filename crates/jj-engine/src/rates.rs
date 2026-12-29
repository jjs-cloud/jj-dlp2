//! Request counts of each check, shown in the Rates tab.

use crate::api::now_secs;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, OnceLock};

/// The program a check runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Tool {
    YtDlp,
    GalleryDl,
}

impl Tool {
    pub fn label(self) -> &'static str {
        match self {
            Tool::YtDlp => "yt-dlp",
            Tool::GalleryDl => "gallery-dl",
        }
    }

    fn slug(self) -> &'static str {
        match self {
            Tool::YtDlp => "ytdlp",
            Tool::GalleryDl => "gallerydl",
        }
    }
}


/// Seconds between background saves.
const SAVE_EVERY: u64 = 30;
/// Seconds of requests that count as "per hour".
const HOUR: u64 = 3600;
/// Seconds after which a check with no runs is forgotten.
const KEEP_SECS: u64 = 7 * 86_400;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Area {
    Live,
    Posts,
}

impl Area {
    fn slug(self) -> &'static str {
        match self {
            Area::Live => "live",
            Area::Posts => "posts",
        }
    }

    /// The text shown in the Type column.
    pub fn label(self) -> &'static str {
        match self {
            Area::Live => "Livestreams",
            Area::Posts => "Posts",
        }
    }
}

/// The kind of check a run is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Check {
    Normal,
    Quick,
    Full,
    FastListing,
}

impl Check {
    fn slug(self) -> &'static str {
        match self {
            Check::Normal => "normal",
            Check::Quick => "quick",
            Check::Full => "full",
            Check::FastListing => "fast",
        }
    }

    /// The text shown in the Check column.
    pub fn label(self) -> &'static str {
        match self {
            Check::Normal => "Normal check",
            Check::Quick => "Quick check",
            Check::Full => "Full listing",
            Check::FastListing => "Fast listing",
        }
    }
}

/// One row of the Rates tab: a site's check made by one program.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Key {
    pub area: Area,
    pub site_id: u64,
    pub check: Check,
    pub tool: Tool,
}

impl Key {
    fn id(&self) -> String {
        format!("{}|{}|{}|{}", self.area.slug(), self.site_id, self.check.slug(), self.tool.slug())
    }
}

/// What is kept for one check.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Hist {
    /// Requests per streamer or account in the last run.
    last_per_item: f64,
    last_at: u64,
    /// `(when, requests)` of the runs in the last hour.
    hour: VecDeque<(u64, u32)>,
}

#[derive(Default)]
struct State {
    rows: HashMap<String, Hist>,
    dirty: bool,
    last_save: u64,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    rows: HashMap<String, Hist>,
}

static STATE: OnceLock<Mutex<State>> = OnceLock::new();

fn state() -> MutexGuard<'static, State> {
    STATE.get_or_init(|| Mutex::new(State { last_save: now_secs(), ..State::default() })).lock().unwrap_or_else(|e| e.into_inner())
}

fn file_path() -> PathBuf {
    crate::settings::config_dir().join("rates.json")
}

/// Loads the saved counts.
pub fn init() {
    let saved: Saved = std::fs::read_to_string(file_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let now = now_secs();
    let mut st = state();
    st.rows = saved.rows.into_iter().filter(|(_, h)| h.last_at + KEEP_SECS >= now).collect();
    st.last_save = now;
}

fn save(st: &mut State) {
    crate::persist::save_json(file_path(), Saved { rows: st.rows.clone() }, false);
    st.dirty = false;
    st.last_save = now_secs();
}

/// Saves the counts when they changed and the last save is old enough.
pub fn tick() {
    let mut st = state();
    if st.dirty && now_secs() >= st.last_save + SAVE_EVERY {
        save(&mut st);
    }
}

/// A check being run; finish it to record its requests.
pub struct Run {
    key: Key,
    items: u32,
}

/// Starts tracking a check that covers `items` streamers or accounts.
pub fn begin(key: Key, items: usize) -> Run {
    Run { key, items: items.max(1) as u32 }
}

impl Run {
    /// Records the requests the run made; a run with none counted is not recorded.
    pub fn finish(self, requests: u32) {
        if requests == 0 {
            return;
        }
        let now = now_secs();
        let mut st = state();
        let h = st.rows.entry(self.key.id()).or_default();
        h.last_per_item = f64::from(requests) / f64::from(self.items);
        h.last_at = now;
        h.hour.push_back((now, requests));
        while h.hour.front().is_some_and(|(at, _)| at + HOUR < now) {
            h.hour.pop_front();
        }
        st.dirty = true;
        if now >= st.last_save + SAVE_EVERY {
            save(&mut st);
        }
    }
}

/// The counts of one check.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stats {
    /// Requests per streamer or account in the last run.
    pub last: f64,
    /// Requests of all runs in the last hour.
    pub hour: u32,
}

/// The counts of `key`, or `None` when it has not run yet.
pub fn stats(key: &Key) -> Option<Stats> {
    let now = now_secs();
    let st = state();
    let h = st.rows.get(&key.id()).filter(|h| h.last_at > 0)?;
    let hour = h.hour.iter().filter(|(at, _)| at + HOUR >= now).map(|(_, n)| *n).sum();
    Some(Stats { last: h.last_per_item, hour })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> Key {
        Key { area: Area::Posts, site_id: 9_999_001, check: Check::Full, tool: Tool::GalleryDl }
    }

    #[test]
    fn records_last_per_item_and_hour() {
        let k = key();
        begin(k, 2).finish(6);
        begin(k, 1).finish(0);
        let s = stats(&k).expect("stats");
        assert_eq!(s.last, 3.0);
        assert_eq!(s.hour, 6);
    }

    #[test]
    fn unseen_check_has_no_stats() {
        let k = Key { site_id: 9_999_002, ..key() };
        assert_eq!(stats(&k), None);
    }
}
