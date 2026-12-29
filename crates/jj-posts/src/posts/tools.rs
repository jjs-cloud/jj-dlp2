//! What the Posts sites need installed, described in terms the engine's setup checks understand.

use super::{read_config_quiet, PostLister, PostSite, VideoDownloader};
use crate::api::ToolNeeds;
use crate::sites::plugins::{SNAPCHAT_RSC, TIKTOK_FEED};

fn needs_of(p: &PostSite) -> ToolNeeds {
    let gallery = p.post_lister == PostLister::GalleryDl;
    let gallery_args = [&p.gallery_dl_args, &p.gallery_dl_fast_args, &p.gallery_dl_download_args];
    let mut plugins = Vec::new();
    if p.checker_args.contains("jjtiktokfeed:") {
        plugins.push(&TIKTOK_FEED);
    }
    if gallery_args.iter().any(|a| a.contains("gallery-dl-custom")) {
        plugins.push(&SNAPCHAT_RSC);
    }
    ToolNeeds {
        yt_dlp: (!gallery || p.video_downloader == VideoDownloader::YtDlp).then(|| p.exe_path.clone()),
        gallery_dl: gallery.then(|| p.gallery_dl_path.clone()),
        plugins,
    }
}

/// The tool needs of every switched-on site.
pub fn tool_needs(sites: &[PostSite]) -> Vec<ToolNeeds> {
    sites.iter().filter(|p| !p.is_disabled()).map(needs_of).collect()
}

/// The tool needs of the sites saved in posts.json.
pub fn tool_needs_from_disk() -> Vec<ToolNeeds> {
    read_config_quiet().map(|c| tool_needs(&c.sites)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::DEFAULT_EXE;
    use crate::posts::Preset;

    #[test]
    fn the_tiktok_preset_needs_yt_dlp_and_its_feed_plugin() {
        let n = needs_of(&PostSite::from_preset(Preset::Tiktok));
        assert!(n.plugins.contains(&&TIKTOK_FEED));
        assert_eq!(n.gallery_dl, None);
        assert!(n.yt_dlp.is_some_and(|p| p.trim().is_empty() || p == DEFAULT_EXE));
    }

    #[test]
    fn a_gallery_site_downloading_videos_directly_needs_no_yt_dlp() {
        let mut x = PostSite::from_preset(Preset::TwitterX);
        x.gallery_dl_path = "my-gallery-dl".into();
        x.video_downloader = VideoDownloader::Direct;
        let n = needs_of(&x);
        assert_eq!((n.yt_dlp, n.gallery_dl), (None, Some("my-gallery-dl".to_string())));
    }
}
