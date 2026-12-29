//! Remembers, per streamer, which broadcast link is live and which are over.

use super::checker::norm_url;
use crate::api::BroadcastListing;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

/// Ended broadcast ids remembered per streamer before the oldest are forgotten.
const MAX_ENDED: usize = 50;

/// What is known about one streamer's broadcasts.
#[derive(Default)]
struct Tracked {
    live: Option<String>,
    ended: Vec<String>,
}

/// The broadcasts of every streamer, shared by the engine's checker workers.
#[derive(Default)]
pub struct LinkMemory(Mutex<HashMap<String, Tracked>>);

impl LinkMemory {
    fn with_state<T>(&self, f: impl FnOnce(&mut HashMap<String, Tracked>) -> T) -> T {
        let mut guard = self.0.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut guard)
    }

    /// The broadcast link last seen live for the streamer, if it is still believed live.
    pub fn live_url(&self, key: &str) -> Option<String> {
        self.with_state(|s| s.get(key).and_then(|t| t.live.clone()))
    }

    /// `urls` without the broadcasts already known to be over.
    pub fn unfinished(&self, key: &str, urls: Vec<String>, listing: &dyn BroadcastListing) -> Vec<String> {
        self.with_state(|s| {
            let ended: HashSet<&str> = s.get(key).map(|t| t.ended.iter().map(String::as_str).collect()).unwrap_or_default();
            urls.into_iter().filter(|u| listing.id_of(u).is_none_or(|id| !ended.contains(id))).collect()
        })
    }

    /// Records one check of a streamer: the broadcast seen live, else that the tracked one is no longer live; `ended` ids are remembered as over.
    pub fn record(&self, key: &str, live: Option<&str>, ended: &[String]) {
        self.with_state(|s| {
            let t = s.entry(key.to_string()).or_default();
            t.live = live.map(str::to_string);
            for id in ended {
                if !t.ended.contains(id) {
                    t.ended.push(id.clone());
                }
            }
            let extra = t.ended.len().saturating_sub(MAX_ENDED);
            t.ended.drain(..extra);
        });
    }
}

/// The key a streamer's broadcasts are remembered under.
pub fn key(streamer_url: &str) -> String {
    norm_url(streamer_url)
}

/// The most useful `[error]` line of gallery-dl's output, if it printed one.
pub fn error_line(stderr: &str) -> Option<String> {
    let line = stderr.lines().map(str::trim).rev().find(|l| l.contains("[error]"))?;
    let msg = line.split_once("[error]").map_or(line, |(_, rest)| rest).trim();
    (!msg.is_empty()).then(|| msg.chars().take(220).collect())
}

/// The ids of the broadcasts that yt-dlp's `--dump-json` lines report as over (`was_live`).
pub fn finished_ids(stdout: &str) -> Vec<String> {
    stdout
        .lines()
        .filter_map(|line| {
            let v: Value = serde_json::from_str(line.trim()).ok()?;
            if v.get("live_status")?.as_str()? != "was_live" {
                return None;
            }
            let id = v.get("id")?.as_str()?;
            (!id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric())).then(|| id.to_string())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Takes a link's last path segment as its id.
    struct IdIsLastPart;

    impl BroadcastListing for IdIsLastPart {
        fn profile(&self, _: &str) -> Result<(String, String), String> {
            Err(String::new())
        }

        fn links(&self, _: &str, _: &str) -> Result<Vec<String>, String> {
            Ok(Vec::new())
        }

        fn id_of<'a>(&self, link: &'a str) -> Option<&'a str> {
            link.rsplit('/').next()
        }

        fn ended_ids(&self, _: &[String]) -> Vec<String> {
            Vec::new()
        }
    }

    fn url_of(id: &str) -> String {
        format!("https://x.com/i/broadcasts/{id}")
    }

    #[test]
    fn finished_broadcasts_are_read_from_yt_dlp_json() {
        let out = concat!(
            r#"{"id": "2YRlEpajXmQzLd", "is_live": false, "live_status": "was_live"}"#,
            "\n",
            r#"{"id": "2YRlEpajXmQzLe", "is_live": true, "live_status": "is_live"}"#,
            "\n",
            r#"{"id": "2YRlEpajXmQzLf", "is_live": false, "live_status": "is_upcoming"}"#,
            "\nnot json\n"
        );
        assert_eq!(finished_ids(out), vec!["2YRlEpajXmQzLd"]);
        assert!(finished_ids("").is_empty());
    }

    #[test]
    fn gallery_dl_error_line_is_the_last_error() {
        let err = "[twitter][warning] x\n[twitter][error] AuthRequired: authenticated cookies needed\n";
        assert_eq!(error_line(err).as_deref(), Some("AuthRequired: authenticated cookies needed"));
        assert_eq!(error_line("[twitter][warning] only"), None);
    }

    #[test]
    fn tracking_remembers_live_and_ended_broadcasts() {
        let memory = LinkMemory::default();
        let listing = IdIsLastPart;
        let k = key("https://x.com/TrackTest1");
        assert_eq!(memory.live_url(&k), None);
        memory.record(&k, Some("https://x.com/i/broadcasts/LIVELIVE01"), &["ENDEDENDED1".to_string()]);
        assert_eq!(memory.live_url(&k).as_deref(), Some("https://x.com/i/broadcasts/LIVELIVE01"));
        let left = memory.unfinished(&k, vec![url_of("ENDEDENDED1"), url_of("OTHEROTHER1")], &listing);
        assert_eq!(left, vec![url_of("OTHEROTHER1")]);
        memory.record(&k, None, &[]);
        assert_eq!(memory.live_url(&k), None);
        assert_eq!(memory.unfinished(&k, vec![url_of("ENDEDENDED1")], &listing), Vec::<String>::new());
    }
}
