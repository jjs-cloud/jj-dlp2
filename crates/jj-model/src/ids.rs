//! Ids of sites, streamers and recorders, and the keys of built-in sites.

pub type SiteId = u64;

pub type StreamerId = u64;

pub type RecorderId = u64;

/// Identifies a built-in site; a site stores its slug so resets can target it even after a rename.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SiteKey {
    Twitch,
    Tiktok,
    Chaturbate,
    Kick,
    Youtube,
    YoutubeShorts,
    YoutubeVideos,
    TwitchVods,
    TwitterX,
    Instagram,
    Snapchat,
}

impl SiteKey {
    pub(crate) const ALL: [SiteKey; 11] = [
        SiteKey::Twitch,
        SiteKey::Tiktok,
        SiteKey::Chaturbate,
        SiteKey::Kick,
        SiteKey::Youtube,
        SiteKey::YoutubeShorts,
        SiteKey::YoutubeVideos,
        SiteKey::TwitchVods,
        SiteKey::TwitterX,
        SiteKey::Instagram,
        SiteKey::Snapchat,
    ];

    /// The built-in Livestreams sites.
    pub const LIVE: [SiteKey; 6] = [SiteKey::Twitch, SiteKey::Tiktok, SiteKey::Chaturbate, SiteKey::Kick, SiteKey::Youtube, SiteKey::TwitterX];

    /// The built-in Posts sites.
    pub const POSTS: [SiteKey; 7] = [
        SiteKey::Tiktok,
        SiteKey::YoutubeShorts,
        SiteKey::YoutubeVideos,
        SiteKey::TwitchVods,
        SiteKey::TwitterX,
        SiteKey::Instagram,
        SiteKey::Snapchat,
    ];

    /// The stored form of the key.
    pub const fn slug(self) -> &'static str {
        match self {
            SiteKey::Twitch => "twitch",
            SiteKey::Tiktok => "tiktok",
            SiteKey::Chaturbate => "chaturbate",
            SiteKey::Kick => "kick",
            SiteKey::Youtube => "youtube",
            SiteKey::YoutubeShorts => "youtube_shorts",
            SiteKey::YoutubeVideos => "youtube_videos",
            SiteKey::TwitchVods => "twitch_vods",
            SiteKey::TwitterX => "twitter_x",
            SiteKey::Instagram => "instagram",
            SiteKey::Snapchat => "snapchat",
        }
    }

    /// The key stored as `slug`, if it is a known one.
    pub fn from_slug(slug: &str) -> Option<SiteKey> {
        SiteKey::ALL.into_iter().find(|k| k.slug() == slug)
    }
}
