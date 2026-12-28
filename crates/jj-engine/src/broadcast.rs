//! Finds X live broadcast links in gallery-dl listings and remembers which broadcasts are live or over.

use super::checker::norm_url;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};

/// Marker that precedes a broadcast id in a link.
const MARKER: &str = "/i/broadcasts/";

/// Ended broadcast ids remembered per streamer before the oldest are forgotten.
const MAX_ENDED: usize = 50;

/// What is known about one streamer's broadcasts.
#[derive(Default)]
struct Tracked {
    live: Option<String>,
    ended: Vec<String>,
}

static STATE: LazyLock<Mutex<HashMap<String, Tracked>>> = LazyLock::new(Default::default);

fn with_state<T>(f: impl FnOnce(&mut HashMap<String, Tracked>) -> T) -> T {
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut guard)
}

/// The key a streamer's broadcasts are remembered under.
pub fn key(streamer_url: &str) -> String {
    norm_url(streamer_url)
}

/// The broadcast link last seen live for the streamer, if it is still believed live.
pub fn live_url(key: &str) -> Option<String> {
    with_state(|s| s.get(key).and_then(|t| t.live.clone()))
}

/// `urls` without the broadcasts already known to be over.
pub fn unfinished(key: &str, urls: Vec<String>) -> Vec<String> {
    with_state(|s| {
        let ended: HashSet<&str> = s.get(key).map(|t| t.ended.iter().map(String::as_str).collect()).unwrap_or_default();
        urls.into_iter().filter(|u| id_of(u).is_none_or(|id| !ended.contains(id))).collect()
    })
}

/// Records one check of a streamer: the broadcast seen live, else that the tracked one is no longer live; `ended` ids are remembered as over.
pub fn record(key: &str, live: Option<&str>, ended: &[String]) {
    with_state(|s| {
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

/// The broadcast id of a link such as `https://x.com/i/broadcasts/ID`.
pub fn id_of(url: &str) -> Option<&str> {
    let rest = url.split_once(MARKER)?.1;
    let end = rest.find(|c: char| !c.is_ascii_alphanumeric()).unwrap_or(rest.len());
    (end >= 8).then(|| &rest[..end])
}

/// The canonical link of a broadcast id.
pub fn url_of(id: &str) -> String {
    format!("https://x.com{MARKER}{id}")
}

/// The ids of the broadcast links in `text`, in order and without repeats.
fn ids_in(text: &str) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for part in text.split(MARKER).skip(1) {
        let end = part.find(|c: char| !c.is_ascii_alphanumeric()).unwrap_or(part.len());
        if end >= 8 && !ids.iter().any(|i| i == &part[..end]) {
            ids.push(part[..end].to_string());
        }
    }
    ids
}

/// The username of an X profile URL: its first path segment.
pub fn user_of(url: &str) -> Option<String> {
    let rest = url.trim().split_once("://")?.1;
    let (host, path) = rest.split_once('/')?;
    let host = host.to_ascii_lowercase();
    if !(host == "x.com" || host == "twitter.com" || host.ends_with(".x.com") || host.ends_with(".twitter.com")) {
        return None;
    }
    let user = path.split(['?', '#']).next()?.split('/').find(|s| !s.is_empty())?.trim_start_matches('@');
    let valid = !user.is_empty() && user.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    (valid && !["i", "home", "search", "explore"].contains(&user.to_ascii_lowercase().as_str())).then(|| user.to_string())
}

/// The profile URL gallery-dl is given: without a trailing `/` or `/tweets`.
pub fn profile_url(url: &str) -> String {
    let base = url.trim().trim_end_matches('/');
    let cut = base.len().saturating_sub("/tweets".len());
    if base.is_char_boundary(cut) && base[cut..].eq_ignore_ascii_case("/tweets") { base[..cut].trim_end_matches('/').to_string() } else { base.to_string() }
}

/// The broadcast links in the posts of `user` in gallery-dl's `--dump-json` output, newest post first.
pub fn listing_links(json: &str, user: &str) -> Result<Vec<String>, String> {
    if json.trim().is_empty() {
        return Ok(Vec::new());
    }
    let root: Value = serde_json::from_str(json.trim()).map_err(|e| format!("could not read gallery-dl's output: {e}"))?;
    let items = root.as_array().ok_or("gallery-dl's output was not a list")?;
    let mut posts: Vec<(u64, String)> = Vec::new();
    for item in items {
        let Some(parts) = item.as_array() else { continue };
        let meta = match parts.first().and_then(Value::as_i64) {
            Some(2) => parts.get(1),
            Some(3) => parts.get(2),
            _ => None,
        };
        let Some(meta) = meta else { continue };
        let author = meta.get("author").and_then(|a| a.get("name")).and_then(Value::as_str);
        if author.is_some_and(|a| !a.eq_ignore_ascii_case(user)) {
            continue;
        }
        let id = match meta.get("tweet_id") {
            Some(Value::Number(n)) => n.as_u64().unwrap_or(0),
            Some(Value::String(s)) => s.parse().unwrap_or(0),
            _ => continue,
        };
        let text = meta.get("content").and_then(Value::as_str).unwrap_or("");
        if !posts.iter().any(|(i, _)| *i == id) {
            posts.push((id, text.to_string()));
        }
    }
    posts.sort_by_key(|(id, _)| std::cmp::Reverse(*id));
    let mut links: Vec<String> = Vec::new();
    for (_, text) in &posts {
        for id in ids_in(text) {
            let url = url_of(&id);
            if !links.contains(&url) {
                links.push(url);
            }
        }
    }
    Ok(links)
}

/// The most useful `[error]` line of gallery-dl's output, if it printed one.
pub fn error_line(stderr: &str) -> Option<String> {
    let line = stderr.lines().map(str::trim).rev().find(|l| l.contains("[error]"))?;
    let msg = line.split_once("[error]").map_or(line, |(_, rest)| rest).trim();
    (!msg.is_empty()).then(|| msg.chars().take(220).collect())
}

/// The ids of the broadcasts that yt-dlp's `lines` report as no longer available.
pub fn ended_ids(lines: &[String]) -> Vec<String> {
    lines
        .iter()
        .filter(|l| l.to_lowercase().contains("this broadcast is no longer available"))
        .filter_map(|l| {
            let after = l.split_once("[twitter:broadcast]")?.1.trim();
            let id = after.split(':').next()?.trim();
            (!id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric())).then(|| id.to_string())
        })
        .collect()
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

    const LISTING: &str = r#"[
      [2, {"author": {"name": "applehunnibun"}, "category": "twitter", "content": "vibing for a few so you can see my new fit  https://x.com/i/broadcasts/2QnyVQbvzpRAEp", "tweet_id": 2126453481955340353}],
      [3, "ytdl:https://x.com/i/web/status/2126453481955340353", {"author": {"name": "applehunnibun"}, "category": "twitter", "content": "vibing for a few so you can see my new fit  https://x.com/i/broadcasts/2QnyVQbvzpRAEp", "tweet_id": 2126453481955340353}],
      [3, "ytdl:https://x.com/i/web/status/2126000000000000001", {"author": {"name": "applehunnibun"}, "content": "watch https://youtu.be/abc123xyz0", "tweet_id": 2126000000000000001}],
      [3, "ytdl:https://x.com/i/web/status/2127000000000000000", {"author": {"name": "someoneelse"}, "content": "https://x.com/i/broadcasts/1OyKAZZZZZZZZ", "tweet_id": 2127000000000000000}]
    ]"#;

    #[test]
    fn finds_the_broadcast_link_of_the_users_posts() {
        assert_eq!(listing_links(LISTING, "AppleHunniBun").unwrap(), vec!["https://x.com/i/broadcasts/2QnyVQbvzpRAEp"]);
    }

    #[test]
    fn newest_post_comes_first_and_repeats_are_dropped() {
        let json = r#"[
          [2, {"author": {"name": "a"}, "content": "old https://x.com/i/broadcasts/OLDOLDOLD1", "tweet_id": 10}],
          [2, {"author": {"name": "a"}, "content": "new https://x.com/i/broadcasts/NEWNEWNEW2 and again https://x.com/i/broadcasts/NEWNEWNEW2", "tweet_id": 20}]
        ]"#;
        assert_eq!(listing_links(json, "a").unwrap(), vec![url_of("NEWNEWNEW2"), url_of("OLDOLDOLD1")]);
    }

    #[test]
    fn empty_and_broken_listings() {
        assert!(listing_links("  ", "a").unwrap().is_empty());
        assert!(listing_links("not json", "a").is_err());
        assert!(listing_links("{}", "a").is_err());
    }

    #[test]
    fn reads_broadcast_ids_and_users() {
        assert_eq!(id_of("https://x.com/i/broadcasts/2YRlEpajXmQzLd"), Some("2YRlEpajXmQzLd"));
        assert_eq!(id_of("https://x.com/i/broadcasts/"), None);
        assert_eq!(id_of("https://x.com/knutspild"), None);
        assert_eq!(user_of("https://x.com/Knutspild").as_deref(), Some("Knutspild"));
        assert_eq!(user_of("https://twitter.com/@knut_spild/").as_deref(), Some("knut_spild"));
        assert_eq!(user_of("https://x.com/i/broadcasts/2YRlEpajXmQzLd"), None);
        assert_eq!(user_of("https://example.com/knut"), None);
    }

    #[test]
    fn profile_url_drops_the_trailing_slash_and_tweets_tab() {
        assert_eq!(profile_url("https://x.com/knut/"), "https://x.com/knut");
        assert_eq!(profile_url("https://x.com/knut/tweets"), "https://x.com/knut");
        assert_eq!(profile_url("https://x.com/knut/Tweets/"), "https://x.com/knut");
        assert_eq!(profile_url("https://x.com/knut"), "https://x.com/knut");
    }

    #[test]
    fn ended_broadcasts_are_read_from_yt_dlp_errors() {
        let lines = vec![
            "ERROR: [twitter:broadcast] 2QnyVQbvzpRAEp: This broadcast is no longer available".to_string(),
            "ERROR: [twitter:broadcast] 2YRlEpajXmQzLd: Unable to download JSON metadata".to_string(),
        ];
        assert_eq!(ended_ids(&lines), vec!["2QnyVQbvzpRAEp"]);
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
        let k = key("https://x.com/TrackTest1");
        assert_eq!(live_url(&k), None);
        record(&k, Some("https://x.com/i/broadcasts/LIVELIVE01"), &["ENDEDENDED1".to_string()]);
        assert_eq!(live_url(&k).as_deref(), Some("https://x.com/i/broadcasts/LIVELIVE01"));
        let left = unfinished(&k, vec![url_of("ENDEDENDED1"), url_of("OTHEROTHER1")]);
        assert_eq!(left, vec![url_of("OTHEROTHER1")]);
        record(&k, None, &[]);
        assert_eq!(live_url(&k), None);
        assert_eq!(unfinished(&k, vec![url_of("ENDEDENDED1")]), Vec::<String>::new());
    }
}
