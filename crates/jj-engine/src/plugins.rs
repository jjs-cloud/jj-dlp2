//! The bundled yt-dlp and gallery-dl plugins: where they live, what they print when used, and when to log it.

use super::exepath;
use crate::api::{Site, SiteKey};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Plugin {
    TiktokFeed,
    TiktokLive,
    SnapchatRsc,
}

/// What a check found out about a plugin it expected to be loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seen {
    /// The check cannot say, so nothing is reported.
    Unknown,
    Loaded(u32),
    Absent,
}

impl Plugin {
    pub fn name(self) -> &'static str {
        match self {
            Plugin::TiktokFeed => "jj-tiktok-feed",
            Plugin::TiktokLive => "jj-tiktok-live",
            Plugin::SnapchatRsc => "snapchat_rsc",
        }
    }

    /// The text the plugin writes to stderr, once per process, when it is used.
    fn marker(self) -> &'static str {
        match self {
            Plugin::TiktokFeed => "[jj-tiktokfeed] ",
            Plugin::TiktokLive => "[jj-tiktoklive] ",
            Plugin::SnapchatRsc => "[jj-snapchat] ",
        }
    }

    /// What runs instead when the plugin is not loaded.
    pub fn fallback(self) -> &'static str {
        match self {
            Plugin::TiktokFeed => "TikTok account checks fail",
            Plugin::TiktokLive => "yt-dlp's own TikTok live extractor is used",
            Plugin::SnapchatRsc => "gallery-dl's own Snapchat extractor is used",
        }
    }

    /// The folder the plugin is installed in.
    fn dir(self) -> PathBuf {
        match self {
            Plugin::TiktokFeed | Plugin::TiktokLive => PathBuf::from(exepath::bundled_dir("yt-dlp")).join("yt-dlp-custom"),
            Plugin::SnapchatRsc => PathBuf::from(exepath::bundled_dir("gallery-dl")).join("gallery-dl-custom"),
        }
    }

    /// The folder or file to copy into `dir`.
    fn item(self) -> &'static str {
        match self {
            Plugin::TiktokFeed => "jj-tiktok-feed",
            Plugin::TiktokLive => "jj-tiktok-live",
            Plugin::SnapchatRsc => "snapchat_rsc.py",
        }
    }

    /// The plugin's code file.
    pub fn file(self) -> PathBuf {
        let dir = self.dir();
        match self {
            Plugin::TiktokFeed => dir.join(self.item()).join("yt_dlp_plugins").join("extractor").join("jj_tiktok_feed.py"),
            Plugin::TiktokLive => dir.join(self.item()).join("yt_dlp_plugins").join("extractor").join("jj_tiktok_live.py"),
            Plugin::SnapchatRsc => dir.join(self.item()),
        }
    }

    pub fn installed(self) -> bool {
        self.file().is_file()
    }

    /// How to install the plugin.
    pub fn fix(self) -> String {
        format!("Copy {} into {}", self.item(), self.dir().display())
    }
}

/// True when a TikTok Livestreams site loads the bundled `yt-dlp-custom` plugins.
pub fn live_expected(site: &Site) -> bool {
    site.key() == Some(SiteKey::Tiktok) && [&site.tools.checker_args, &site.tools.recorder_args].iter().any(|a| a.contains("yt-dlp-custom"))
}

/// The version a plugin reports in its marker line; `None` when no line has the marker.
pub fn seen_version(lines: &[String], plugin: Plugin) -> Option<u32> {
    let marker = plugin.marker();
    let line = lines.iter().find(|l| l.contains(marker))?;
    let json = line.split_once(marker).map_or("", |(_, rest)| rest);
    let version = serde_json::from_str::<serde_json::Value>(json.trim()).ok().and_then(|v| v["plugin"].as_u64());
    Some(version.map_or(0, |v| v as u32))
}

/// `Loaded` or `Absent` for a plugin that was expected to run, from the version it reported, if any.
pub fn judge(version: Option<u32>) -> Seen {
    version.map_or(Seen::Absent, Seen::Loaded)
}

static STATES: OnceLock<Mutex<HashMap<Plugin, Seen>>> = OnceLock::new();

/// The log line for a plugin's state, only when it differs from the last one reported in this run.
pub fn note(plugin: Plugin, seen: Seen) -> Option<String> {
    if seen == Seen::Unknown {
        return None;
    }
    let mut states = STATES.get_or_init(Default::default).lock().unwrap();
    if states.insert(plugin, seen) == Some(seen) {
        return None;
    }
    Some(match seen {
        Seen::Loaded(v) => format!("plugin {}: loaded (v{v})", plugin.name()),
        _ => format!("plugin {} was not loaded, so {}. It should be at {}", plugin.name(), plugin.fallback(), plugin.file().display()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn reads_the_version_from_each_marker_style() {
        let ytdlp = lines(&["[debug] x", r#"[jj-tiktoklive] {"plugin":3,"ytdlp":"2026.12.06"}"#]);
        assert_eq!(seen_version(&ytdlp, Plugin::TiktokLive), Some(3));
        assert_eq!(seen_version(&ytdlp, Plugin::TiktokFeed), None);
        let gdl = lines(&[r#"[snapchat][info] [jj-snapchat] {"plugin":1,"gallery_dl":"1.33.0"}"#]);
        assert_eq!(seen_version(&gdl, Plugin::SnapchatRsc), Some(1));
    }

    #[test]
    fn a_marker_without_json_still_counts_as_loaded() {
        assert_eq!(seen_version(&lines(&["[jj-tiktokfeed] oops"]), Plugin::TiktokFeed), Some(0));
        assert_eq!(seen_version(&[], Plugin::TiktokFeed), None);
    }

    #[test]
    fn judge_maps_the_version_to_a_state() {
        assert_eq!(judge(Some(2)), Seen::Loaded(2));
        assert_eq!(judge(None), Seen::Absent);
    }

    #[test]
    fn plugin_files_sit_in_the_expected_folders() {
        assert!(Plugin::TiktokLive.file().ends_with("yt-dlp-custom/jj-tiktok-live/yt_dlp_plugins/extractor/jj_tiktok_live.py"));
        assert!(Plugin::TiktokFeed.file().ends_with("yt-dlp-custom/jj-tiktok-feed/yt_dlp_plugins/extractor/jj_tiktok_feed.py"));
        assert!(Plugin::SnapchatRsc.file().ends_with("gallery-dl-custom/snapchat_rsc.py"));
    }
}
