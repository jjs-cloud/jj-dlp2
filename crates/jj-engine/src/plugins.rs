//! The bundled plugins at run time: where they are, what they print when used, and when to log it.

use super::exepath;
use crate::api::Plugin;
use std::collections::HashMap;
use std::path::PathBuf;

/// What a check found out about a plugin it expected to be loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seen {
    /// The check cannot say, so nothing is reported.
    Unknown,
    Loaded(u32),
    Absent,
}

/// The folder the plugin is installed in.
fn dir(plugin: &Plugin) -> PathBuf {
    PathBuf::from(exepath::bundled_dir(plugin.tool)).join(plugin.folder)
}

/// The plugin's code file.
pub fn file(plugin: &Plugin) -> PathBuf {
    plugin.code.iter().fold(dir(plugin), |path, part| path.join(part))
}

pub fn installed(plugin: &Plugin) -> bool {
    file(plugin).is_file()
}

/// How to install the plugin.
pub fn fix(plugin: &Plugin) -> String {
    format!("Copy {} into {}", plugin.item, dir(plugin).display())
}

/// The version a plugin reports in its marker line; `None` when no line has the marker.
pub fn seen_version(lines: &[String], plugin: &Plugin) -> Option<u32> {
    let line = lines.iter().find(|l| l.contains(plugin.marker))?;
    let json = line.split_once(plugin.marker).map_or("", |(_, rest)| rest);
    let version = serde_json::from_str::<serde_json::Value>(json.trim()).ok().and_then(|v| v["plugin"].as_u64());
    Some(version.map_or(0, |v| v as u32))
}

/// `Loaded` or `Absent` for a plugin that was expected to run, from the version it reported, if any.
pub fn judge(version: Option<u32>) -> Seen {
    version.map_or(Seen::Absent, Seen::Loaded)
}

/// The plugin states already logged, held by whoever reports them.
#[derive(Default)]
pub struct Reported(HashMap<&'static Plugin, Seen>);

impl Reported {
    /// The log line for a plugin's state, only when it differs from the last one reported.
    pub fn note(&mut self, plugin: &'static Plugin, seen: Seen) -> Option<String> {
        if seen == Seen::Unknown || self.0.insert(plugin, seen) == Some(seen) {
            return None;
        }
        Some(match seen {
            Seen::Loaded(v) => format!("plugin {}: loaded (v{v})", plugin.name),
            _ => format!("plugin {} was not loaded, so {}. It should be at {}", plugin.name, plugin.fallback, file(plugin).display()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sites::plugins::{SNAPCHAT_RSC, TIKTOK_FEED, TIKTOK_LIVE};

    fn lines(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn reads_the_version_from_each_marker_style() {
        let ytdlp = lines(&["[debug] x", r#"[jj-tiktoklive] {"plugin":3,"ytdlp":"2026.12.06"}"#]);
        assert_eq!(seen_version(&ytdlp, &TIKTOK_LIVE), Some(3));
        assert_eq!(seen_version(&ytdlp, &TIKTOK_FEED), None);
        let gdl = lines(&[r#"[snapchat][info] [jj-snapchat] {"plugin":1,"gallery_dl":"1.33.0"}"#]);
        assert_eq!(seen_version(&gdl, &SNAPCHAT_RSC), Some(1));
    }

    #[test]
    fn a_marker_without_json_still_counts_as_loaded() {
        assert_eq!(seen_version(&lines(&["[jj-tiktokfeed] oops"]), &TIKTOK_FEED), Some(0));
        assert_eq!(seen_version(&[], &TIKTOK_FEED), None);
    }

    #[test]
    fn judge_maps_the_version_to_a_state() {
        assert_eq!(judge(Some(2)), Seen::Loaded(2));
        assert_eq!(judge(None), Seen::Absent);
    }

    #[test]
    fn plugin_files_sit_in_the_expected_folders() {
        assert!(file(&TIKTOK_LIVE).ends_with("yt-dlp-custom/jj-tiktok-live/yt_dlp_plugins/extractor/jj_tiktok_live.py"));
        assert!(file(&TIKTOK_FEED).ends_with("yt-dlp-custom/jj-tiktok-feed/yt_dlp_plugins/extractor/jj_tiktok_feed.py"));
        assert!(file(&SNAPCHAT_RSC).ends_with("gallery-dl-custom/snapchat_rsc.py"));
    }
}
