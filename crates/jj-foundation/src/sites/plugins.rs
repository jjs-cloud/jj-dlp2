//! The bundled plugins, and which built-in Livestreams site loads one.

use crate::api::{Plugin, Site, SiteKey};

pub static TIKTOK_FEED: Plugin = Plugin {
    name: "jj-tiktok-feed",
    marker: "[jj-tiktokfeed] ",
    fallback: "TikTok account checks fail",
    tool: "yt-dlp",
    folder: "yt-dlp-custom",
    item: "jj-tiktok-feed",
    code: &["jj-tiktok-feed", "yt_dlp_plugins", "extractor", "jj_tiktok_feed.py"],
};

pub static TIKTOK_LIVE: Plugin = Plugin {
    name: "jj-tiktok-live",
    marker: "[jj-tiktoklive] ",
    fallback: "yt-dlp's own TikTok live extractor is used",
    tool: "yt-dlp",
    folder: "yt-dlp-custom",
    item: "jj-tiktok-live",
    code: &["jj-tiktok-live", "yt_dlp_plugins", "extractor", "jj_tiktok_live.py"],
};

pub static SNAPCHAT_RSC: Plugin = Plugin {
    name: "snapchat_rsc",
    marker: "[jj-snapchat] ",
    fallback: "gallery-dl's own Snapchat extractor is used",
    tool: "gallery-dl",
    folder: "gallery-dl-custom",
    item: "snapchat_rsc.py",
    code: &["snapchat_rsc.py"],
};

/// The plugin a Livestreams site's checker is expected to load.
pub fn live_plugin(site: &Site) -> Option<&'static Plugin> {
    let uses = [&site.tools.checker_args, &site.tools.recorder_args].iter().any(|a| a.contains("yt-dlp-custom"));
    (site.key() == Some(SiteKey::Tiktok) && uses).then_some(&TIKTOK_LIVE)
}
