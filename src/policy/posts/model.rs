//! Data model of the Posts monitor: sites, accounts and posts, and the yt-dlp command lines built from them.

use crate::api::{CheckEvery, CheckPriority, SiteKey, DEFAULT_EXE};
use crate::engine::template::tokenize;
use crate::policy::{notify, retarget_url};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fmt;
use std::path::{Path, PathBuf};

/// Default seconds between checks of an account, Highest to Lowest.
pub const POSTS_INTERVAL_DEFAULTS: [u64; 5] = [60, 300, 900, 3600, 21600];
/// Days before unstarred posts are deleted, in every template but Twitch Vods.
pub const DEFAULT_AUTO_DELETE_DAYS: u64 = 30;
/// Megabytes above which automatic downloads are skipped.
pub const DEFAULT_AUTO_DOWNLOAD_LIMIT_MB: u64 = 15;
/// Seconds after which automatic downloads are cancelled.
pub const DEFAULT_AUTO_DOWNLOAD_SECS: u64 = 30;
pub const MIN_INTERVAL_SECS: u64 = 15;
/// Checker arguments used when a site's own are blank; `{url}` is the profile (or post) URL.
pub const DEFAULT_CHECKER_ARGS: &str = "--verbose --print-traffic --no-warnings --ignore-errors --flat-playlist --dump-json --playlist-end 5 {url}";
/// Download arguments used when a site's own are blank; `{url}` is the post URL and `{dir}` the download folder.
pub const DEFAULT_DOWNLOAD_ARGS: &str = r#"--no-warnings --ignore-errors --no-playlist --no-simulate --no-part -P "{dir}" -o "%(uploader)s_%(upload_date)s_%(id)s.%(ext)s" {url}"#;
/// gallery-dl listing arguments used when a site's own are blank; `{url}` is the profile URL.
pub const DEFAULT_GALLERY_DL_ARGS: &str = "--verbose --cookies-from-browser firefox --dump-json --post-range 1-5 {url}";
/// Seconds a site waits between downloads unless its own setting says otherwise.
pub const DEFAULT_DOWNLOAD_WAIT_SECS: u64 = 30;
/// Longest random seconds added to each wait unless the site's own setting says otherwise.
pub const DEFAULT_DOWNLOAD_JITTER_SECS: u64 = 15;
/// Seconds between checks of the Instagram template, highest to lowest priority.
const INSTAGRAM_CHECK_EVERY: [u64; 5] = [3600, 21600, 43200, 86400, 172800];
/// Wait and jitter of the Instagram template.
const INSTAGRAM_DOWNLOAD_WAIT: (u64, u64) = (45, 30);
/// Wait and jitter of the X and Snapchat templates.
const FAST_SITE_DOWNLOAD_WAIT: (u64, u64) = (15, 10);
/// Twitter/X listing arguments: the profile's `/tweets`.
const TWITTER_X_GALLERY_DL_ARGS: &str = "--verbose --cookies-from-browser firefox --dump-json --post-range 1-3 {url}/tweets";
/// Instagram listing arguments: posts without pinned posts.
const INSTAGRAM_GALLERY_DL_ARGS: &str = "--verbose --cookies-from-browser firefox --resolve-json --option include=posts --option pinned=false --post-range 1-12 {url}";
/// Fast check arguments of the Instagram template: the newest post.
const INSTAGRAM_GALLERY_DL_FAST_ARGS: &str = "--verbose --cookies-from-browser firefox --resolve-json --option include=posts --option pinned=false --post-range 1-1 {url}";
/// Snapchat listing arguments: the live story's snaps, read by the custom extractor next to gallery-dl (`{gallery_dl_dir}`).
const SNAPCHAT_GALLERY_DL_ARGS: &str = r#"--verbose --cookies-from-browser firefox --dump-json --extractors "{gallery_dl_dir}/gallery-dl-custom" --filter "highlight is False" {url}"#;
/// gallery-dl download arguments used when a site's own are blank; `{url}` is the post URL.
pub const DEFAULT_GALLERY_DL_DOWNLOAD_ARGS: &str = "--cookies-from-browser firefox {url}";
/// gallery-dl path used when a site's own is blank: the bundled binary on Windows/Linux, else PATH.
pub use crate::api::DEFAULT_GALLERY_DL_EXE;
/// Arguments used when a site's own are blank; `{url}` is the post URL and the printed line is the stream playlist.
pub const DEFAULT_M3U8_ARGS: &str = "--no-warnings --no-playlist --get-url {url}";
const TWITCH_VODS_URL_TEMPLATE: &str = "https://www.twitch.tv/{username}/videos?filter=archives";
const YOUTUBE_SHORTS_URL_TEMPLATE: &str = "https://www.youtube.com/@{username}";
const YOUTUBE_SHORTS_CHECKER_ARGS: &str = "--verbose --print-traffic --no-warnings --ignore-errors --flat-playlist --dump-json --playlist-end 5 {url}/shorts";
const YOUTUBE_VIDEOS_URL_TEMPLATE: &str = "https://www.youtube.com/@{username}";
const YOUTUBE_VIDEOS_CHECKER_ARGS: &str = "--verbose --print-traffic --no-warnings --ignore-errors --flat-playlist --dump-json --playlist-end 1 {url}/videos";
const YOUTUBE_VIDEOS_AUTO_DOWNLOAD_LIMIT_MB: u64 = 1000;
const YOUTUBE_VIDEOS_AUTO_DOWNLOAD_SECS: u64 = 120;
const TIKTOK_AUTO_DOWNLOAD_LIMIT_MB: u64 = 30;
const TIKTOK_AUTO_DOWNLOAD_SECS: u64 = 120;
/// Shorts download arguments; prefer H.264/AAC and merge to MP4 so iPhones can play the file.
const YOUTUBE_SHORTS_DOWNLOAD_ARGS: &str = r#"--cookies-from-browser firefox --no-warnings --ignore-errors --no-playlist --no-simulate --no-part -S "vcodec:h264,res,acodec:m4a" --merge-output-format mp4 -P "{dir}" -o "%(uploader)s_%(upload_date)s_%(id)s.%(ext)s" {url}"#;
const YOUTUBE_VIDEOS_DOWNLOAD_ARGS: &str = r#"--cookies-from-browser firefox --no-warnings --ignore-errors --no-playlist --no-simulate --no-part -P "{dir}" -o "%(uploader)s_%(upload_date)s_%(id)s.%(ext)s" {url}"#;
const TWITTER_X_CHECKER_ARGS: &str = "--verbose --print-traffic --cookies-from-browser firefox --no-warnings --ignore-errors --flat-playlist --dump-json --playlist-end 5 {url}";
const TWITTER_X_DOWNLOAD_ARGS: &str = r#"--cookies-from-browser firefox --no-warnings --ignore-errors --no-playlist --no-simulate --no-part -P "{dir}" -o "%(uploader)s_%(upload_date)s_%(display_id)s.%(ext)s" {url}"#;
const TWITTER_X_URL_TEMPLATE: &str = "https://x.com/{username}";
const INSTAGRAM_URL_TEMPLATE: &str = "https://www.instagram.com/{username}/";
const SNAPCHAT_URL_TEMPLATE: &str = "https://www.snapchat.com/@{username}";
const TIKTOK_URL_TEMPLATE: &str = "https://www.tiktok.com/@{username}";
const TIKTOK_CHECKER_ARGS: &str = r#"--verbose --print-traffic --cookies-from-browser firefox --no-warnings --ignore-errors --user-agent "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:153.0) Gecko/20100101 Firefox/153.0" --plugin-dirs "{yt_dlp_dir}/yt-dlp-custom" --extractor-args "tiktok:device_id={deviceID}" --flat-playlist --dump-json --playlist-end 5 jjtiktokfeed:{secUid}"#;
const TIKTOK_DOWNLOAD_ARGS: &str = r#"--cookies-from-browser firefox --no-warnings --ignore-errors --user-agent "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:153.0) Gecko/20100101 Firefox/153.0" --extractor-args "tiktok:device_id={deviceID}" --no-playlist --no-simulate --no-part -P "{dir}" -o "%(uploader)s_%(upload_date)s_%(id)s_%(resolution)s.%(ext)s" {url}"#;
/// Failed downloads are retried until they have failed this many times.
pub const MAX_ATTEMPTS: u8 = 3;

/// Default seconds, counted from the submit, at which tikwm is asked whether its task is done.
pub const DEFAULT_TIKWM_CHECKS: &str = "10, 60";

pub type SiteId = u64;

/// What lists the posts of a profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PostLister {
    /// The checker command lists the profile like any other site.
    #[default]
    Off,
    /// The logged-out X/Twitter profile page is read directly.
    BasicHtml,
    /// gallery-dl lists the profile with the browser's cookies.
    GalleryDl,
}

impl PostLister {
    /// Every choice, in dropdown order.
    pub const ALL: [PostLister; 3] = [PostLister::Off, PostLister::BasicHtml, PostLister::GalleryDl];
}

impl fmt::Display for PostLister {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            PostLister::Off => "yt-dlp",
            PostLister::BasicHtml => "Basic HTML scraper (X only)",
            PostLister::GalleryDl => "gallery-dl",
        })
    }
}

/// What downloads the photos of a gallery-dl listed site.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PhotoDownloader {
    /// The app saves each image from the link in the listing.
    #[default]
    Direct,
    /// gallery-dl downloads each image.
    GalleryDl,
}

impl PhotoDownloader {
    /// Every choice, in dropdown order.
    pub const ALL: [PhotoDownloader; 2] = [PhotoDownloader::Direct, PhotoDownloader::GalleryDl];
}

impl fmt::Display for PhotoDownloader {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            PhotoDownloader::Direct => "Direct",
            PhotoDownloader::GalleryDl => "gallery-dl",
        })
    }
}

/// What downloads the videos of a gallery-dl listed site.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum VideoDownloader {
    /// The app saves the pre-merged video from the link in the listing.
    Direct,
    /// gallery-dl downloads each video, using its own default format.
    GalleryDl,
    /// yt-dlp downloads each video.
    #[default]
    YtDlp,
}

impl VideoDownloader {
    /// Every choice, in dropdown order.
    pub const ALL: [VideoDownloader; 3] = [VideoDownloader::Direct, VideoDownloader::GalleryDl, VideoDownloader::YtDlp];
}

impl fmt::Display for VideoDownloader {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            VideoDownloader::Direct => "Direct",
            VideoDownloader::GalleryDl => "gallery-dl",
            VideoDownloader::YtDlp => "yt-dlp",
        })
    }
}

/// Starting points offered by the site buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    Tiktok,
    YoutubeShorts,
    YoutubeVideos,
    TwitchVods,
    TwitterX,
    Instagram,
    Snapchat,
    Blank,
}

impl Preset {
    /// Every named preset, in dropdown order.
    pub const NAMED: [Preset; 7] = [Preset::Tiktok, Preset::YoutubeShorts, Preset::YoutubeVideos, Preset::TwitchVods, Preset::TwitterX, Preset::Instagram, Preset::Snapchat];

    /// The button label, which is also the site name.
    pub fn label(self) -> &'static str {
        match self {
            Preset::Tiktok => "TikTok",
            Preset::YoutubeShorts => "Youtube Shorts",
            Preset::YoutubeVideos => "Youtube Videos",
            Preset::TwitchVods => "Twitch Vods",
            Preset::TwitterX => "Twitter/X",
            Preset::Instagram => "Instagram Posts",
            Preset::Snapchat => "Snapchat",
            Preset::Blank => "New Site",
        }
    }

    /// True when this preset is switched off in `disabled_sites.json` and left out of the site dropdown.
    pub fn is_disabled(self) -> bool {
        self.site_key().is_some_and(crate::disabled::posts)
    }

    /// The preset whose label is `name`, else blank.
    pub fn from_name(name: &str) -> Preset {
        Preset::NAMED.into_iter().find(|p| p.label().eq_ignore_ascii_case(name.trim())).unwrap_or(Preset::Blank)
    }

    /// The key stored on sites made from this preset; `None` for blank.
    pub fn site_key(self) -> Option<SiteKey> {
        match self {
            Preset::Tiktok => Some(SiteKey::Tiktok),
            Preset::YoutubeShorts => Some(SiteKey::YoutubeShorts),
            Preset::YoutubeVideos => Some(SiteKey::YoutubeVideos),
            Preset::TwitchVods => Some(SiteKey::TwitchVods),
            Preset::TwitterX => Some(SiteKey::TwitterX),
            Preset::Instagram => Some(SiteKey::Instagram),
            Preset::Snapchat => Some(SiteKey::Snapchat),
            Preset::Blank => None,
        }
    }

    /// The preset a stored key belongs to, else blank.
    pub fn from_key(key: SiteKey) -> Preset {
        Preset::NAMED.into_iter().find(|p| p.site_key() == Some(key)).unwrap_or(Preset::Blank)
    }
}

/// One profile that is checked for new posts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Account {
    pub name: String,
    pub url: String,
    pub enabled: bool,
    /// True once a check of this account has succeeded.
    pub baselined: bool,
    /// Writes the checker's stdout to this account's log file.
    #[serde(default)]
    pub log_stdout: bool,
    /// Writes the checker's stderr to this account's log file.
    #[serde(default)]
    pub log_stderr: bool,
    /// TikTok channel ID, used when the profile page cannot be resolved by username.
    #[serde(default)]
    pub channel_id: Option<String>,
    /// Id of the newest post the last full gallery-dl listing found, compared by the fast check.
    #[serde(default)]
    pub latest_id: Option<String>,
    /// How often this account is checked; the site sets the seconds for each level.
    #[serde(default)]
    pub priority: CheckPriority,
    /// Resolves this account's TikTok videos with tikwm; `None` follows the site.
    #[serde(default)]
    pub tikwm: Option<bool>,
}

/// Shown when TikTok will not resolve a username and no channel ID is stored.
/// Notice shown when a username or profile URL cannot be parsed.
pub const INVALID_ACCOUNT_INPUT: &str = "Enter a new username or profile URL";

/// The error shown when yt-dlp does not know the feed plugin's URL, so the plugin was not loaded.
pub const PLUGIN_MISSING: &str = "The TikTok feed plugin was not loaded. Make sure the folder yt-dlp-custom/jj-tiktok-feed is next to the bundled yt-dlp executable.";

/// The error shown when a Snapchat listing finds nothing and the gallery-dl module did not report in.
pub const SNAPCHAT_PLUGIN_MISSING: &str = "The Snapchat gallery-dl module was not loaded. Make sure the file gallery-dl-custom/snapchat_rsc.py is next to the bundled gallery-dl executable.";

/// True when yt-dlp's error output shows that the feed plugin was not loaded: its URL is unknown, or its folder does not exist.
pub fn plugin_missing(stderr: &str) -> bool {
    ["Unsupported url scheme: \"jjtiktokfeed\"", "Unsupported URL: jjtiktokfeed", "Invalid plugin directory"].iter().any(|m| stderr.contains(m))
}

pub const ID_RESOLUTION_FAILED: &str = "Account ID resolution failed. To add this account, remove the account first, and enter a URL from any video from this TikTok channel.";

/// Part of yt-dlp's error when it cannot resolve a TikTok username.
pub const ID_ERROR_MARKER: &str = "Unable to extract secondary user ID";

/// The username and profile URL of a TikTok video URL such as `https://www.tiktok.com/@name/video/123`.
pub fn tiktok_video_owner(input: &str) -> Option<(String, String)> {
    let input = input.trim();
    let rest = input.strip_prefix("https://").or_else(|| input.strip_prefix("http://"))?;
    let mut segs = rest.split(['?', '#']).next()?.split('/').filter(|s| !s.is_empty());
    let host = segs.next()?.to_ascii_lowercase();
    if host != "tiktok.com" && !host.ends_with(".tiktok.com") {
        return None;
    }
    let user = segs.next()?.strip_prefix('@')?;
    (segs.next()? == "video" && !user.is_empty()).then(|| (user.to_string(), format!("https://www.tiktok.com/@{user}")))
}

/// The `channel_id` of one line of yt-dlp `--dump-json` output.
pub fn channel_id_of(line: &str) -> Option<String> {
    json_objects(line).iter().find_map(|v| v.get("channel_id")?.as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string))
}

/// The JSON objects in a line, including one that `--print-traffic` output left on the same line.
fn json_objects(line: &str) -> Vec<Value> {
    let (mut found, mut rest) = (Vec::new(), line);
    while let Some(i) = rest.find('{') {
        let mut stream = serde_json::Deserializer::from_str(&rest[i..]).into_iter::<Value>();
        match stream.next() {
            Some(Ok(v)) => {
                let used = stream.byte_offset();
                found.push(v);
                rest = &rest[i + used..];
            }
            _ => rest = &rest[i + 1..],
        }
    }
    found
}

impl Account {
    /// True for a TikTok profile.
    pub fn is_tiktok(&self) -> bool {
        self.url.to_ascii_lowercase().contains("tiktok.com")
    }
}

/// A website whose accounts are checked, with its own commands and settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PostSite {
    pub id: SiteId,
    pub name: String,
    /// Slug of the built-in site this is (see `SiteKey`); empty for custom sites.
    pub site_key: String,
    /// Blank uses `DEFAULT_EXE`.
    pub exe_path: String,
    /// Seconds between checks for each priority; blank uses `POSTS_INTERVAL_DEFAULTS`.
    pub check_every: CheckEvery,
    /// Blank uses `DEFAULT_CHECKER_ARGS`.
    pub checker_args: String,
    /// What lists the profiles instead of the checker command.
    #[serde(alias = "x_helper")]
    pub post_lister: PostLister,
    /// What downloads the photos of a gallery-dl listed site.
    pub photo_downloader: PhotoDownloader,
    /// What downloads the videos of a gallery-dl listed site.
    pub video_downloader: VideoDownloader,
    /// Seconds the site waits after a download before the next one.
    pub download_wait_secs: u64,
    /// Longest random seconds added to each wait.
    pub download_jitter_secs: u64,
    /// Blank uses `DEFAULT_GALLERY_DL_EXE`.
    pub gallery_dl_path: String,
    /// Blank uses `DEFAULT_GALLERY_DL_ARGS`.
    pub gallery_dl_args: String,
    /// Lists only the newest post first and runs the full listing when it changes.
    pub gallery_dl_fast: bool,
    /// Arguments of the fast check; required while it is on.
    pub gallery_dl_fast_args: String,
    /// Blank uses `DEFAULT_GALLERY_DL_DOWNLOAD_ARGS`.
    pub gallery_dl_download_args: String,
    /// Saves the images of TikTok photo posts from the post page, one post per image.
    pub use_tiktok_photos: bool,
    /// The TikTok device id that `{deviceID}` stands for; a random one is made when a saved site has none.
    #[serde(default = "new_device_id")]
    pub device_id: String,
    /// Gets TikTok videos from tikwm.com in high quality instead of from yt-dlp.
    pub use_tikwm: bool,
    /// Saves a post with yt-dlp when an automatic tikwm download fails.
    pub tikwm_fallback: bool,
    /// Seconds after the submit at which tikwm is asked for the result, comma separated; blank uses `DEFAULT_TIKWM_CHECKS`.
    pub tikwm_checks: String,
    /// Blank uses `DEFAULT_DOWNLOAD_ARGS`.
    pub download_args: String,
    /// Profile URL pattern; `{username}` is replaced with the name typed when adding an account.
    pub url_template: String,
    /// The check priority an account added to this site starts with.
    pub new_priority: CheckPriority,
    /// Empty means `posts` inside the global output folder.
    pub output_dir: String,
    pub paused: bool,
    pub auto_download: bool,
    /// Automatic downloads skip posts larger than this many megabytes; `None` means no limit.
    pub auto_download_limit_mb: Option<u64>,
    /// Automatic downloads are cancelled after this many seconds; `None` means no limit.
    pub auto_download_secs: Option<u64>,
    pub backfill: bool,
    pub mark_on_open: bool,
    pub notify: bool,
    pub notify_desktop: bool,
    pub notify_ntfy: bool,
    pub ntfy_topic: String,
    /// Play posts that are not downloaded from their stream playlist instead of opening the site.
    pub open_m3u8: bool,
    /// Blank uses `DEFAULT_M3U8_ARGS`.
    pub m3u8_args: String,
    /// Command that plays this site's videos and streams; blank uses the global video player.
    pub player_path: String,
    /// Command that opens this site's images; blank uses the global image player.
    pub image_player: String,
    /// Unstarred posts older than this many days are deleted; `None` keeps them.
    pub auto_delete_days: Option<u64>,
    /// Writes the downloader's stdout to the site's log file.
    pub log_download_stdout: bool,
    /// Writes the downloader's stderr to the site's log file.
    pub log_download_stderr: bool,
    pub accounts: Vec<Account>,
}

impl Default for PostSite {
    fn default() -> Self {
        PostSite {
            id: 0,
            name: String::new(),
            site_key: String::new(),
            exe_path: String::new(),
            check_every: CheckEvery::default(),
            checker_args: String::new(),
            post_lister: PostLister::Off,
            photo_downloader: PhotoDownloader::Direct,
            video_downloader: VideoDownloader::YtDlp,
            download_wait_secs: DEFAULT_DOWNLOAD_WAIT_SECS,
            download_jitter_secs: DEFAULT_DOWNLOAD_JITTER_SECS,
            gallery_dl_path: String::new(),
            gallery_dl_args: String::new(),
            gallery_dl_fast: false,
            gallery_dl_fast_args: String::new(),
            gallery_dl_download_args: String::new(),
            use_tiktok_photos: false,
            device_id: new_device_id(),
            use_tikwm: false,
            tikwm_fallback: false,
            tikwm_checks: String::new(),
            download_args: String::new(),
            url_template: String::new(),
            new_priority: CheckPriority::Lowest,
            output_dir: String::new(),
            paused: false,
            auto_download: true,
            auto_download_limit_mb: Some(DEFAULT_AUTO_DOWNLOAD_LIMIT_MB),
            auto_download_secs: Some(DEFAULT_AUTO_DOWNLOAD_SECS),
            backfill: true,
            mark_on_open: true,
            notify: true,
            notify_desktop: true,
            notify_ntfy: false,
            ntfy_topic: String::new(),
            open_m3u8: false,
            m3u8_args: String::new(),
            player_path: String::new(),
            image_player: String::new(),
            auto_delete_days: Some(DEFAULT_AUTO_DELETE_DAYS),
            log_download_stdout: false,
            log_download_stderr: false,
            accounts: Vec::new(),
        }
    }
}

/// A new random TikTok device id, in the range yt-dlp itself draws from.
pub fn new_device_id() -> String {
    let mut bytes = [0u8; 8];
    if getrandom::getrandom(&mut bytes).is_err() {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
        bytes = nanos.to_le_bytes();
    }
    let (low, span) = (7_250_000_000_000_000_000u64, 75_099_899_999_994_577u64);
    (low + u64::from_le_bytes(bytes) % span).to_string()
}

/// True for a usable TikTok device id: digits only and not blank.
pub fn device_id_ok(id: &str) -> bool {
    let id = id.trim();
    !id.is_empty() && id.len() <= 25 && id.chars().all(|c| c.is_ascii_digit())
}

/// The key slug of the built-in site named `name`, or empty when it is not one.
pub fn key_for_name(name: &str) -> String {
    Preset::from_name(name).site_key().map(|k| k.slug().to_string()).unwrap_or_default()
}

impl PostSite {
    /// An unsaved site holding a preset's values; the id is assigned when it is added.
    pub fn from_preset(preset: Preset) -> PostSite {
        let site = match preset {
            Preset::Tiktok => PostSite {
                name: Preset::Tiktok.label().into(),
                checker_args: TIKTOK_CHECKER_ARGS.into(),
                download_args: TIKTOK_DOWNLOAD_ARGS.into(),
                url_template: TIKTOK_URL_TEMPLATE.into(),
                use_tiktok_photos: true,
                auto_download_limit_mb: Some(TIKTOK_AUTO_DOWNLOAD_LIMIT_MB),
                auto_download_secs: Some(TIKTOK_AUTO_DOWNLOAD_SECS),
                ..Default::default()
            },
            Preset::YoutubeShorts => PostSite {
                name: Preset::YoutubeShorts.label().into(),
                checker_args: YOUTUBE_SHORTS_CHECKER_ARGS.into(),
                download_args: YOUTUBE_SHORTS_DOWNLOAD_ARGS.into(),
                url_template: YOUTUBE_SHORTS_URL_TEMPLATE.into(),
                ..Default::default()
            },
            Preset::YoutubeVideos => PostSite {
                name: Preset::YoutubeVideos.label().into(),
                checker_args: YOUTUBE_VIDEOS_CHECKER_ARGS.into(),
                download_args: YOUTUBE_VIDEOS_DOWNLOAD_ARGS.into(),
                url_template: YOUTUBE_VIDEOS_URL_TEMPLATE.into(),
                auto_download_limit_mb: Some(YOUTUBE_VIDEOS_AUTO_DOWNLOAD_LIMIT_MB),
                auto_download_secs: Some(YOUTUBE_VIDEOS_AUTO_DOWNLOAD_SECS),
                ..Default::default()
            },
            Preset::TwitchVods => PostSite {
                name: Preset::TwitchVods.label().into(),
                url_template: TWITCH_VODS_URL_TEMPLATE.into(),
                auto_download: false,
                backfill: false,
                open_m3u8: true,
                auto_delete_days: None,
                ..Default::default()
            },
            Preset::TwitterX => PostSite {
                name: Preset::TwitterX.label().into(),
                checker_args: TWITTER_X_CHECKER_ARGS.into(),
                download_args: TWITTER_X_DOWNLOAD_ARGS.into(),
                url_template: TWITTER_X_URL_TEMPLATE.into(),
                post_lister: PostLister::GalleryDl,
                gallery_dl_args: TWITTER_X_GALLERY_DL_ARGS.into(),
                photo_downloader: PhotoDownloader::Direct,
                video_downloader: VideoDownloader::Direct,
                download_wait_secs: FAST_SITE_DOWNLOAD_WAIT.0,
                download_jitter_secs: FAST_SITE_DOWNLOAD_WAIT.1,
                ..Default::default()
            },
            Preset::Instagram => PostSite {
                name: Preset::Instagram.label().into(),
                url_template: INSTAGRAM_URL_TEMPLATE.into(),
                check_every: CheckEvery {
                    highest: Some(INSTAGRAM_CHECK_EVERY[0]),
                    high: Some(INSTAGRAM_CHECK_EVERY[1]),
                    normal: Some(INSTAGRAM_CHECK_EVERY[2]),
                    low: Some(INSTAGRAM_CHECK_EVERY[3]),
                    lowest: Some(INSTAGRAM_CHECK_EVERY[4]),
                },
                post_lister: PostLister::GalleryDl,
                gallery_dl_args: INSTAGRAM_GALLERY_DL_ARGS.into(),
                gallery_dl_fast: false,
                gallery_dl_fast_args: INSTAGRAM_GALLERY_DL_FAST_ARGS.into(),
                gallery_dl_download_args: DEFAULT_GALLERY_DL_DOWNLOAD_ARGS.into(),
                photo_downloader: PhotoDownloader::Direct,
                video_downloader: VideoDownloader::Direct,
                download_wait_secs: INSTAGRAM_DOWNLOAD_WAIT.0,
                download_jitter_secs: INSTAGRAM_DOWNLOAD_WAIT.1,
                ..Default::default()
            },
            Preset::Snapchat => PostSite {
                name: Preset::Snapchat.label().into(),
                url_template: SNAPCHAT_URL_TEMPLATE.into(),
                post_lister: PostLister::GalleryDl,
                gallery_dl_args: SNAPCHAT_GALLERY_DL_ARGS.into(),
                gallery_dl_download_args: DEFAULT_GALLERY_DL_DOWNLOAD_ARGS.into(),
                photo_downloader: PhotoDownloader::Direct,
                video_downloader: VideoDownloader::Direct,
                download_wait_secs: FAST_SITE_DOWNLOAD_WAIT.0,
                download_jitter_secs: FAST_SITE_DOWNLOAD_WAIT.1,
                ..Default::default()
            },
            Preset::Blank => PostSite::default(),
        };
        PostSite { site_key: preset.site_key().map(|k| k.slug().to_string()).unwrap_or_default(), ..site }
    }

    /// The built-in site this is, if any.
    pub fn key(&self) -> Option<SiteKey> {
        SiteKey::from_slug(&self.site_key)
    }

    /// True when this is a built-in site switched off in `disabled_sites.json`.
    pub fn is_disabled(&self) -> bool {
        self.key().is_some_and(crate::disabled::posts)
    }

    pub fn exe_or_default(&self) -> &str {
        let t = self.exe_path.trim();
        if t.is_empty() { DEFAULT_EXE } else { t }
    }

    pub fn checker_or_default(&self) -> &str {
        let t = self.checker_args.trim();
        if t.is_empty() { DEFAULT_CHECKER_ARGS } else { t }
    }

    pub fn download_or_default(&self) -> &str {
        let t = self.download_args.trim();
        if t.is_empty() { DEFAULT_DOWNLOAD_ARGS } else { t }
    }

    pub fn gallery_dl_exe_or_default(&self) -> &str {
        let t = self.gallery_dl_path.trim();
        if t.is_empty() { DEFAULT_GALLERY_DL_EXE } else { t }
    }

    pub fn gallery_dl_args_or_default(&self) -> &str {
        let t = self.gallery_dl_args.trim();
        if t.is_empty() { DEFAULT_GALLERY_DL_ARGS } else { t }
    }

    pub fn gallery_dl_download_or_default(&self) -> &str {
        let t = self.gallery_dl_download_args.trim();
        if t.is_empty() { DEFAULT_GALLERY_DL_DOWNLOAD_ARGS } else { t }
    }

    /// The check times for tikwm, `DEFAULT_TIKWM_CHECKS` when blank or invalid.
    pub fn tikwm_check_times(&self) -> Vec<u64> {
        super::tikwm::parse_checks(&self.tikwm_checks).unwrap_or_else(|_| super::tikwm::default_checks())
    }

    /// True when tikwm resolves this post: the one-off request, else the account's choice, else the site's.
    pub fn resolves_with_tikwm(&self, post: &Post) -> bool {
        if post.photo || !super::tiktokphoto::is_tiktok_url(&post.url) {
            return false;
        }
        if post.hq_want {
            return true;
        }
        let account = self.accounts.iter().find(|a| a.name == post.account).and_then(|a| a.tikwm);
        account.unwrap_or(self.use_tikwm)
    }

    /// Seconds to wait before the next download: the wait plus a random share of the jitter.
    pub fn next_download_wait(&self) -> std::time::Duration {
        let jitter = if self.download_jitter_secs == 0 { 0 } else { crate::delay::random_u64() % (self.download_jitter_secs + 1) };
        std::time::Duration::from_secs(self.download_wait_secs.saturating_add(jitter))
    }

    pub fn m3u8_or_default(&self) -> &str {
        let t = self.m3u8_args.trim();
        if t.is_empty() { DEFAULT_M3U8_ARGS } else { t }
    }

    /// Seconds between checks at priority `p`, never below the minimum.
    pub fn interval_for(&self, p: CheckPriority) -> u64 {
        self.check_every.secs(p, &POSTS_INTERVAL_DEFAULTS).max(MIN_INTERVAL_SECS)
    }

    /// The key shared by every site (live or posts) on the same website, so only one check runs at a time.
    pub fn queue_key(&self) -> String {
        crate::checkqueue::key_for(&self.url_template, &format!("posts:{}", self.id))
    }

    /// The `--user-agent` value in the checker arguments, for thumbnail requests.
    pub fn user_agent(&self) -> Option<String> {
        let toks = tokenize(self.checker_or_default());
        toks.iter().enumerate().find_map(|(i, t)| match t.strip_prefix("--user-agent=") {
            Some(v) => Some(v.to_string()),
            None if t == "--user-agent" => toks.get(i + 1).cloned(),
            None => None,
        })
    }

    /// The download folder: the configured one, else `posts` inside the global output folder.
    pub fn output_folder(&self, global_dir: &str) -> PathBuf {
        let t = self.output_dir.trim();
        if t.is_empty() { Path::new(global_dir.trim()).join("posts") } else { PathBuf::from(t) }
    }

    /// Rewrites the account URLs built from the `old` template; returns (name, old URL, new URL) for each.
    pub fn retarget_accounts(&mut self, old: &str) -> Vec<(String, String, String)> {
        let mut changed = Vec::new();
        for a in &mut self.accounts {
            if let Some(url) = retarget_url(old, &self.url_template, &a.url) {
                changed.push((a.name.clone(), std::mem::replace(&mut a.url, url.clone()), url));
            }
        }
        changed
    }

    pub fn has_enabled_accounts(&self) -> bool {
        self.accounts.iter().any(|a| a.enabled)
    }

    /// An account from a username or profile URL; `None` when blank, malformed or already added.
    pub fn account_from_input(&self, input: &str) -> Option<Account> {
        let (name, url) = self.parse_input(input)?;
        let dup = self.accounts.iter().any(|a| a.name.eq_ignore_ascii_case(&name) || a.url == url);
        (!dup).then_some(Account { name, url, enabled: true, baselined: false, log_stdout: false, log_stderr: false, channel_id: None, latest_id: None, priority: self.new_priority, tikwm: None })
    }

    /// The notice for input `account_from_input` rejected: already added, or not a valid username or URL.
    pub fn input_error(&self, input: &str) -> &'static str {
        if self.parse_input(input).is_some() { "Username has already been added." } else { INVALID_ACCOUNT_INPUT }
    }

    /// The name and URL a username or profile URL stands for; `None` when blank or malformed.
    fn parse_input(&self, input: &str) -> Option<(String, String)> {
        let input = input.trim();
        let (name, url) = if let Some(owner) = tiktok_video_owner(input) {
            owner
        } else if input.starts_with("http://") || input.starts_with("https://") {
            let path = input.split(['?', '#']).next().unwrap_or(input).trim_end_matches('/');
            let mut segs = path.rsplit('/');
            let mut last = segs.next().unwrap_or("");
            if last.eq_ignore_ascii_case("videos") || last.eq_ignore_ascii_case("posts") {
                last = segs.next().filter(|p| !p.is_empty() && !p.contains(['.', ':'])).unwrap_or(last);
            }
            (last.trim_start_matches('@').to_string(), input.to_string())
        } else {
            let tmpl = self.url_template.trim();
            if tmpl.is_empty() {
                return None;
            }
            let name = input.trim_start_matches('@').to_lowercase();
            (name.clone(), tmpl.replace("{username}", &name))
        };
        if name.is_empty() || name.chars().any(char::is_whitespace) {
            return None;
        }
        Some((name, url))
    }
}

/// Contents of posts.json.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PostsConfig {
    pub sites: Vec<PostSite>,
}

impl Default for PostsConfig {
    fn default() -> Self {
        PostsConfig { sites: Vec::new() }
    }
}

impl PostsConfig {
    pub fn site(&self, id: SiteId) -> Option<&PostSite> {
        self.sites.iter().find(|s| s.id == id)
    }

    pub fn site_mut(&mut self, id: SiteId) -> Option<&mut PostSite> {
        self.sites.iter_mut().find(|s| s.id == id)
    }

    /// True when a site already uses the name.
    pub fn name_taken(&self, name: &str) -> bool {
        self.sites.iter().any(|s| s.name.trim().eq_ignore_ascii_case(name.trim()))
    }

    /// Adds `site` under a fresh id; `None` when its name is already used.
    pub fn add_site(&mut self, mut site: PostSite) -> Option<SiteId> {
        if self.name_taken(&site.name) {
            return None;
        }
        if site.site_key.is_empty() {
            site.site_key = key_for_name(&site.name);
        }
        site.id = self.sites.iter().map(|s| s.id).max().unwrap_or(0) + 1;
        let id = site.id;
        self.sites.push(site);
        Some(id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PostState {
    /// Known but not downloaded.
    #[default]
    Remote,
    Queued,
    Downloading,
    Ready,
    Failed,
    /// Dismissed or deleted by the user; kept so it is never fetched again.
    Removed,
}

/// How long a dismissed post is kept before it may be removed from the library.
pub const DISMISSED_KEEP_DAYS: u64 = 30;

impl Post {
    /// Hides the post; it is kept for a while so that it is not fetched again.
    pub fn dismiss(&mut self, now: u64) {
        self.state = PostState::Removed;
        self.dismissed_at = Some(now);
        self.error.clear();
        self.error_at = None;
    }

    /// Brings a dismissed post back as starred and not saved.
    pub fn restore_starred(&mut self) {
        self.state = PostState::Remote;
        self.dismissed_at = None;
        self.starred = true;
        self.attempts = 0;
    }

    /// When the post was dismissed. Posts dismissed before this was recorded use the time they were found.
    pub fn dismissed_since(&self) -> u64 {
        self.dismissed_at.unwrap_or(self.found_at)
    }

    /// False for an extra photo card split off a download: saving it again would fetch the first photo.
    pub fn can_restore(&self) -> bool {
        let extra = self.id.rsplit_once('_').is_some_and(|(_, n)| n.parse::<u32>().is_ok_and(|n| n > 1));
        !(extra && self.photo && self.num == 0 && self.image_urls.is_empty() && !super::gallerydl::is_snap_story_url(&self.url))
    }

    /// True when a listing with these ids still holds the post, or the post this card is one file of.
    pub fn listed_in(&self, listed: &std::collections::HashSet<&str>) -> bool {
        listed.contains(self.id.as_str()) || self.id.rsplit_once('_').is_some_and(|(base, n)| n.parse::<u32>().is_ok() && listed.contains(base))
    }
}

/// One post found on an account.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Post {
    pub id: String,
    pub site_id: SiteId,
    pub account: String,
    pub title: String,
    pub url: String,
    pub posted_at: Option<u64>,
    pub duration: Option<u64>,
    pub found_at: u64,
    /// True while a thumbnail file exists for this post.
    pub has_thumb: bool,
    pub file: Option<String>,
    pub state: PostState,
    pub error: String,
    /// Unix time the error was set; the error is cleared after a delay.
    pub error_at: Option<u64>,
    pub attempts: u8,
    /// True when the person asked for this download, so the size and time limits do not apply.
    pub manual: bool,
    pub viewed: bool,
    pub viewed_at: Option<u64>,
    /// Unix time the post was opened while unviewed; it is marked viewed when the tab is switched.
    pub opened_at: Option<u64>,
    pub starred: bool,
    /// True for one photo of a photo post; its file is an image.
    pub photo: bool,
    /// Image links of a photo post listed by gallery-dl, saved when it is listed; empty for other posts.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub image_urls: Vec<String>,
    /// Video link of a snap listed by gallery-dl, saved when it is listed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub video_url: Option<String>,
    /// Position of a file in its post or story, counting from 1; 0 for other posts.
    #[serde(skip_serializing_if = "is_zero")]
    pub num: u32,
    /// True when the saved file came from tikwm in high quality.
    #[serde(skip_serializing_if = "is_false")]
    pub hq: bool,
    /// True while a high-quality download was asked for and has not finished.
    #[serde(skip_serializing_if = "is_false")]
    pub hq_want: bool,
    /// Unix time the post was dismissed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dismissed_at: Option<u64>,
    /// Unix time the card's download starts, set only on the next card of a site.
    #[serde(skip)]
    pub wait_until: Option<u64>,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

fn is_false(b: &bool) -> bool {
    !*b
}

impl Post {
    /// How log lines name this post: its file name, else `@account (id)`.
    pub fn log_label(&self) -> String {
        match self.file.as_deref().and_then(|f| std::path::Path::new(f).file_name()) {
            Some(name) => name.to_string_lossy().into_owned(),
            None => format!("@{} ({})", self.account, self.id),
        }
    }

    /// When the post was made, else when it was found.
    pub fn sort_time(&self) -> u64 {
        self.posted_at.unwrap_or(self.found_at)
    }

    pub fn thumb_path(&self) -> PathBuf {
        super::store::thumbs_dir().join(thumb_name(&self.id))
    }
}

/// A post id made safe for use in a file name.
pub fn safe_name(id: &str) -> String {
    id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect()
}

/// The id of photo `n` (counting from 1) of the post `id`; the first photo keeps the post's own id.
pub fn photo_id(id: &str, n: usize) -> String {
    if n <= 1 { id.to_string() } else { format!("{id}_{n}") }
}

/// The caption of photo `n` of `total`, with its position added when the post has several.
pub fn photo_title(title: &str, n: usize, total: usize) -> String {
    match (total > 1, title.is_empty()) {
        (false, _) => title.to_string(),
        (true, true) => format!("({n}/{total})"),
        (true, false) => format!("{title} ({n}/{total})"),
    }
}

/// The thumbnail file name for a post id.
pub fn thumb_name(id: &str) -> String {
    format!("{}.jpg", safe_name(id))
}

/// The fields of one yt-dlp JSON entry that the monitor uses.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub id: String,
    pub url: String,
    pub title: String,
    pub posted_at: Option<u64>,
    pub duration: Option<u64>,
    /// Image links of a photo post listed by gallery-dl; empty for other posts.
    pub image_urls: Vec<String>,
    /// Video link of a snap listed by gallery-dl, for direct download.
    pub video_url: Option<String>,
    /// Position of a file in its post or story, counting from 1; 0 for other posts.
    pub num: u32,
    /// True for a photo file listed by gallery-dl.
    pub photo: bool,
}

/// Parses one line of yt-dlp `--dump-json` output; `None` when it has no id or URL.
pub fn parse_entry(line: &str) -> Option<Entry> {
    json_objects(line).iter().find_map(entry_of)
}

/// Builds an entry from one JSON object; `None` when it has no id or URL.
fn entry_of(v: &Value) -> Option<Entry> {
    let text = |k: &str| v.get(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
    let id = match v.get("id")? {
        Value::String(s) if !s.is_empty() => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => return None,
    };
    let url = text("webpage_url").or_else(|| text("url").filter(|u| u.starts_with("http")))?.to_string();
    let title = text("title").or_else(|| text("description")).unwrap_or("").lines().next().unwrap_or("").trim().to_string();
    let (posted_at, duration) = time_fields(v);
    Some(Entry { id, url, title, posted_at, duration, image_urls: Vec::new(), video_url: None, num: 0, photo: false })
}

/// Post time and duration in seconds from a yt-dlp JSON object.
fn time_fields(v: &Value) -> (Option<u64>, Option<u64>) {
    let posted_at = v
        .get("timestamp")
        .and_then(Value::as_f64)
        .filter(|t| *t > 0.0)
        .map(|t| t as u64)
        .or_else(|| v.get("upload_date").and_then(Value::as_str).and_then(date_to_secs));
    let duration = v.get("duration").and_then(Value::as_f64).filter(|d| *d > 0.0).map(|d| d.round() as u64);
    (posted_at, duration)
}

/// Post time and duration from the JSON line `download_cmd` writes to its sidecar.
pub fn parse_meta(text: &str) -> (Option<u64>, Option<u64>) {
    text.lines()
        .map(str::trim)
        .filter(|l| l.starts_with('{'))
        .find_map(|l| serde_json::from_str::<Value>(l).ok())
        .map_or((None, None), |v| time_fields(&v))
}

/// Unix seconds of midnight UTC for a `YYYYMMDD` date.
fn date_to_secs(s: &str) -> Option<u64> {
    if s.len() != 8 || !s.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let (y, m, d) = (s[0..4].parse().ok()?, s[4..6].parse().ok()?, s[6..8].parse().ok()?);
    let secs = chrono::NaiveDate::from_ymd_opt(y, m, d)?.and_hms_opt(0, 0, 0)?.and_utc().timestamp();
    u64::try_from(secs).ok()
}

/// What the wildcards of a yt-dlp argument template stand for; blank where one does not apply.
#[derive(Default)]
struct Wild<'a> {
    url: &'a str,
    dir: &'a str,
    sec_uid: &'a str,
    device_id: &'a str,
}

/// Replaces `{url}` and `{dir}` in each argument; the URL is appended if `{url}` is absent.
fn expand(template: &str, url: &str, dir: &str) -> Vec<String> {
    expand_tokens(tokenize(template), &Wild { url, dir, ..Default::default() })
}

/// Replaces `{url}`, `{dir}`, `{secUid}`, `{deviceID}` and `{yt_dlp_dir}` in each argument; the URL is appended if there is no `{url}` or `{secUid}`.
fn expand_tokens(tokens: Vec<String>, w: &Wild) -> Vec<String> {
    let has = |key: &str| tokens.iter().any(|t| t.contains(key));
    let append_url = !has("{url}") && !has("{secUid}");
    let yt_dlp_dir = if has("{yt_dlp_dir}") { crate::engine::exepath::bundled_dir("yt-dlp") } else { String::new() };
    let mut args: Vec<String> = tokens
        .iter()
        .map(|t| t.replace("{url}", w.url).replace("{dir}", w.dir).replace("{secUid}", w.sec_uid).replace("{deviceID}", w.device_id).replace("{yt_dlp_dir}", &yt_dlp_dir))
        .collect();
    if append_url {
        args.push(w.url.to_string());
    }
    args
}

/// Checker arguments for a profile or single post URL.
pub fn checker_cmd(site: &PostSite, url: &str) -> Vec<String> {
    expand_tokens(tokenize(site.checker_or_default()), &Wild { url, device_id: &site.device_id, ..Default::default() })
}

/// Checker arguments for one account; `{secUid}` is its TikTok id, or `@name` when the id is not known yet.
pub fn account_checker_cmd(site: &PostSite, acct: &Account) -> Vec<String> {
    let sec_uid = acct.channel_id.as_deref().map(str::trim).filter(|id| !id.is_empty()).map_or_else(|| format!("@{}", acct.name), str::to_string);
    expand_tokens(tokenize(site.checker_or_default()), &Wild { url: &acct.url, sec_uid: &sec_uid, device_id: &site.device_id, ..Default::default() })
}

/// Replaces `{url}` with the account's profile URL and `{gallery_dl_dir}` with the folder of the bundled gallery-dl executable.
fn expand_gallery(template: &str, url: &str) -> Vec<String> {
    let profile = super::gallerydl::profile_url(url);
    let dir = if template.contains("{gallery_dl_dir}") { crate::engine::exepath::bundled_dir("gallery-dl") } else { String::new() };
    tokenize(template).into_iter().map(|t| t.replace("{url}", &profile).replace("{gallery_dl_dir}", &dir)).collect()
}

/// gallery-dl arguments that list the posts of a profile URL.
pub fn gallery_cmd(site: &PostSite, url: &str) -> Vec<String> {
    expand_gallery(site.gallery_dl_args_or_default(), url)
}

/// gallery-dl arguments of the fast check; `None` while it is off or has no arguments.
pub fn gallery_fast_cmd(site: &PostSite, url: &str) -> Option<Vec<String>> {
    let args = site.gallery_dl_fast_args.trim();
    (site.gallery_dl_fast && !args.is_empty()).then(|| expand_gallery(args, url))
}

/// gallery-dl arguments that download one post into `dir` as `{stem}_N.ext`, capped at `max_mb`.
pub fn gallery_download_cmd(site: &PostSite, url: &str, dir: &str, stem: &str, max_mb: Option<u64>) -> Vec<String> {
    let mut args = expand(site.gallery_dl_download_or_default(), url, dir);
    args.extend(["-D".to_string(), dir.to_string(), "-f".to_string(), format!("{stem}_{{num}}.{{extension}}")]);
    if let Some(mb) = max_mb {
        args.extend(["--filesize-max".to_string(), format!("{mb}M")]);
    }
    args
}

/// The `--user-agent` value in the site's checker arguments, if it has one.
pub fn checker_user_agent(site: &PostSite) -> Option<String> {
    let args = checker_cmd(site, "");
    let pos = args.iter().position(|a| a == "--user-agent");
    pos.and_then(|i| args.get(i + 1).cloned()).or_else(|| args.iter().find_map(|a| a.strip_prefix("--user-agent=").map(str::to_string)))
}

/// Download arguments for one post into `dir`, plus options that write the final file path and the post time and duration to `sidecar` and cap the size at `max_mb`.
pub fn download_cmd(site: &PostSite, url: &str, dir: &str, sidecar: &Path, max_mb: Option<u64>) -> Vec<String> {
    let mut args = expand_tokens(tokenize(site.download_or_default()), &Wild { url, dir, device_id: &site.device_id, ..Default::default() });
    if let Some(mb) = max_mb {
        args.extend(["--max-filesize".to_string(), format!("{mb}M")]);
    }
    let sidecar = sidecar.to_string_lossy().replace('%', "%%");
    for template in ["after_move:filepath", "after_move:%(.{timestamp,upload_date,duration})j"] {
        args.extend(["--print-to-file".to_string(), template.to_string(), sidecar.clone()]);
    }
    args
}

/// Paths in yt-dlp output or a sidecar file, last line first.
pub fn path_lines(text: &str) -> impl Iterator<Item = PathBuf> + '_ {
    text.lines().map(str::trim).rev().filter(|l| !l.is_empty()).map(PathBuf::from)
}

/// Arguments that print the stream playlist URL of one post.
pub fn m3u8_cmd(site: &PostSite, url: &str) -> Vec<String> {
    expand(site.m3u8_or_default(), url, "")
}

/// The notification for new posts of one account.
pub fn new_posts_message(account: &str, posts: &[Post]) -> notify::Message {
    let first = posts.first().map(|p| p.title.as_str()).filter(|t| !t.is_empty()).unwrap_or("New post");
    let body = if posts.len() > 1 { format!("{first}\n+{} more", posts.len() - 1) } else { first.to_string() };
    let title = if posts.len() > 1 { format!("{} new posts from @{account}", posts.len()) } else { format!("New post from @{account}") };
    notify::Message { title, body, click: posts.first().map(|p| p.url.clone()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiktok_video_urls_give_their_owner() {
        let owner = tiktok_video_owner("https://www.tiktok.com/@ash/video/77?lang=en");
        assert_eq!(owner, Some(("ash".into(), "https://www.tiktok.com/@ash".into())));
        assert_eq!(tiktok_video_owner("https://www.tiktok.com/@ash"), None);
        assert_eq!(tiktok_video_owner("https://example.com/@ash/video/1"), None);
    }

    #[test]
    fn checker_user_agent_is_read_from_the_arguments() {
        let site = PostSite::from_preset(Preset::Tiktok);
        assert!(checker_user_agent(&site).is_some_and(|ua| ua.starts_with("Mozilla/5.0")));
        assert_eq!(checker_user_agent(&PostSite::from_preset(Preset::Blank)), None);
    }

    #[test]
    fn channel_id_is_read_from_a_json_line() {
        assert_eq!(channel_id_of(r#"{"id":"1","channel_id":"MS4w"}"#), Some("MS4w".into()));
        assert_eq!(channel_id_of(r#"{"id":"1"}"#), None);
    }

    #[test]
    fn entry_reads_core_fields() {
        let l = r#"{"id":"123","webpage_url":"https://tiktok.com/@a/video/123","title":"hi\nthere","timestamp":1700000000.0,"duration":12.4}"#;
        let e = parse_entry(l).unwrap();
        assert_eq!((e.id.as_str(), e.title.as_str()), ("123", "hi"));
        assert_eq!((e.posted_at, e.duration), (Some(1700000000), Some(12)));
        assert!(parse_entry("not json").is_none());
        assert!(parse_entry(r#"{"id":"1"}"#).is_none());
    }

    #[test]
    fn entry_is_found_after_traffic_text_on_the_same_line() {
        let json = r#"{"id":"abc","url":"https://www.youtube.com/watch?v=abc","title":"t","duration":334}"#;
        let glued = format!("header: Permissions-Policy: ch-ua-arch=*{json}");
        let e = parse_entry(&glued).unwrap();
        assert_eq!((e.id.as_str(), e.title.as_str(), e.duration), ("abc", "t", Some(334)));
        assert_eq!(parse_entry(&format!("{json} trailing text")).unwrap().id, "abc");
        assert!(parse_entry(r#"header: Report-To: {"group":"youtube_main","endpoints":[{"url":"https://x.test"}]}"#).is_none());
    }

    #[test]
    fn channel_id_is_found_after_traffic_text_on_the_same_line() {
        assert_eq!(channel_id_of(r#"header: X: y{"id":"1","channel_id":"MS4w"}"#), Some("MS4w".into()));
    }

    #[test]
    fn meta_line_gives_time_and_duration() {
        let t = "C:\\a.mp4\n{\"timestamp\": 1700000000, \"upload_date\": \"20231114\", \"duration\": 20.6}\n";
        assert_eq!(parse_meta(t), (Some(1700000000), Some(21)));
        assert_eq!(parse_meta("{\"timestamp\": null, \"upload_date\": \"20240101\", \"duration\": null}"), (Some(1704067200), None));
        assert_eq!(parse_meta("a.mp4"), (None, None));
    }

    #[test]
    fn upload_date_parses() {
        assert_eq!(date_to_secs("20240101"), Some(1704067200));
        assert_eq!(date_to_secs("2024"), None);
    }

    fn tiktok() -> PostSite {
        PostSite::from_preset(Preset::Tiktok)
    }

    #[test]
    fn accounts_from_names_and_urls() {
        let mut site = tiktok();
        let a = site.account_from_input(" @Emiru ").unwrap();
        assert_eq!((a.name.as_str(), a.url.as_str()), ("emiru", "https://www.tiktok.com/@emiru"));
        site.accounts.push(a);
        assert!(site.account_from_input("emiru").is_none());
        assert!(site.account_from_input("two words").is_none());
        let b = site.account_from_input("https://www.tiktok.com/@ash/?lang=en").unwrap();
        assert_eq!(b.name, "ash");
    }

    #[test]
    fn blank_site_needs_a_url_for_accounts() {
        let site = PostSite::from_preset(Preset::Blank);
        assert!(site.account_from_input("someone").is_none());
        assert!(site.account_from_input("https://example.com/u/someone").is_some());
    }

    #[test]
    fn site_names_are_unique() {
        let mut cfg = PostsConfig::default();
        assert!(cfg.add_site(tiktok()).is_some());
        assert!(cfg.add_site(tiktok()).is_none());
    }

    #[test]
    fn templates_default_cleanup_days() {
        assert_eq!(tiktok().auto_delete_days, Some(30));
        assert_eq!(PostSite::from_preset(Preset::YoutubeShorts).auto_delete_days, Some(30));
        assert_eq!(PostSite::from_preset(Preset::YoutubeVideos).auto_delete_days, Some(30));
        assert_eq!(PostSite::from_preset(Preset::TwitterX).auto_delete_days, Some(30));
        assert_eq!(PostSite::from_preset(Preset::Blank).auto_delete_days, Some(30));
        assert_eq!(tiktok().interval_for(CheckPriority::Normal), 900);
    }

    #[test]
    fn commands_fill_placeholders() {
        let mut site = tiktok();
        let dl = download_cmd(&site, "https://x/v/1", "C:\\out dir", Path::new("s%1.txt"), None);
        assert!(dl.contains(&"C:\\out dir".to_string()) && dl.contains(&"https://x/v/1".to_string()));
        let tail = [
            "--print-to-file", "after_move:filepath", "s%%1.txt",
            "--print-to-file", "after_move:%(.{timestamp,upload_date,duration})j", "s%%1.txt",
        ];
        assert_eq!(&dl[dl.len() - 6..], tail);
        assert!(site.user_agent().unwrap().starts_with("Mozilla/5.0"));
        site.checker_args = "--dump-json".into();
        assert_eq!(checker_cmd(&site, "u"), vec!["--dump-json", "u"]);
        assert_eq!(site.user_agent(), None);
    }

    #[test]
    fn the_tiktok_checker_lists_one_feed_with_the_plugin_and_the_device_id() {
        let site = tiktok();
        let mut acct = site.account_from_input("emiru").unwrap();
        acct.channel_id = Some(format!("MS4wLjABAAAA{}", "a".repeat(64)));
        let args = account_checker_cmd(&site, &acct);
        assert_eq!(args.last().unwrap(), &format!("jjtiktokfeed:MS4wLjABAAAA{}", "a".repeat(64)));
        assert!(args.windows(2).any(|w| w[0] == "--extractor-args" && w[1] == format!("tiktok:device_id={}", site.device_id)));
        let dir = args.iter().position(|a| a == "--plugin-dirs").map(|i| args[i + 1].clone()).unwrap();
        assert!(dir.ends_with("/yt-dlp-custom") && !dir.contains('{'));
        assert!(!args.iter().any(|a| a.contains("tiktok.com")), "the profile URL must not be appended: {args:?}");
    }

    #[test]
    fn an_account_without_an_id_is_listed_by_username() {
        let site = tiktok();
        let acct = site.account_from_input("emiru").unwrap();
        assert!(acct.channel_id.is_none());
        assert_eq!(account_checker_cmd(&site, &acct).last().unwrap(), "jjtiktokfeed:@emiru");
    }

    #[test]
    fn tiktok_downloads_share_the_device_id() {
        let site = tiktok();
        let dl = download_cmd(&site, "https://x/v/1", "d", Path::new("s.txt"), None);
        assert!(dl.windows(2).any(|w| w[0] == "--extractor-args" && w[1] == format!("tiktok:device_id={}", site.device_id)));
    }

    #[test]
    fn a_secuid_template_does_not_get_the_url_appended() {
        let w = Wild { url: "U", sec_uid: "S", ..Default::default() };
        assert_eq!(expand_tokens(tokenize("--a feed:{secUid}"), &w), vec!["--a", "feed:S"]);
        assert_eq!(expand_tokens(tokenize("--a"), &w), vec!["--a", "U"]);
    }

    #[test]
    fn a_missing_plugin_is_recognised_in_yt_dlp_errors() {
        assert!(plugin_missing("ERROR: Unable to handle request: Unsupported url scheme: \"jjtiktokfeed\" (requests, urllib)"));
        assert!(plugin_missing("ValueError: Invalid plugin directory: yt-dlp-custom"));
        assert!(plugin_missing("ERROR: Unsupported URL: jjtiktokfeed:@a"));
        assert!(!plugin_missing("ERROR: Unable to extract secondary user ID"));
    }

    #[test]
    fn device_ids_are_generated_in_range_and_checked() {
        let id: u64 = new_device_id().parse().unwrap();
        assert!((7_250_000_000_000_000_000..7_325_099_899_999_994_577).contains(&id));
        assert!(device_id_ok("7300000000000000123") && device_id_ok(" 123 "));
        assert!(!device_id_ok("") && !device_id_ok("  ") && !device_id_ok("12a3") && !device_id_ok("-5"));
    }

    #[test]
    fn a_saved_site_without_a_device_id_gets_one_and_keeps_its_own() {
        let json = serde_json::to_value(PostSite::from_preset(Preset::Tiktok)).unwrap();
        let mut without = json.clone();
        without.as_object_mut().unwrap().remove("device_id");
        let made: PostSite = serde_json::from_value(without).unwrap();
        assert!(device_id_ok(&made.device_id));
        let mut own = json;
        own["device_id"] = "7300000000000000123".into();
        let kept: PostSite = serde_json::from_value(own).unwrap();
        assert_eq!(kept.device_id, "7300000000000000123");
    }

    #[test]
    fn twitch_vods_preset_is_manual_and_streams() {
        let site = PostSite::from_preset(Preset::TwitchVods);
        assert!(!site.auto_download && !site.backfill && site.open_m3u8 && site.auto_delete_days.is_none());
        assert!(!tiktok().open_m3u8 && !PostSite::from_preset(Preset::Blank).open_m3u8);
        let a = site.account_from_input("Emiru").unwrap();
        assert_eq!(a.url, "https://www.twitch.tv/emiru/videos?filter=archives");
        let b = site.account_from_input("https://www.twitch.tv/ash/videos?filter=archives").unwrap();
        assert_eq!(b.name, "ash");
    }

    #[test]
    fn named_presets_are_every_preset_but_blank() {
        let names: Vec<&str> = Preset::NAMED.into_iter().map(Preset::label).collect();
        assert_eq!(names, ["TikTok", "Youtube Shorts", "Youtube Videos", "Twitch Vods", "Twitter/X", "Instagram Posts", "Snapchat"]);
        assert!(!Preset::NAMED.contains(&Preset::Blank));
    }

    #[test]
    fn auto_download_limits_default_except_tiktok_and_youtube_videos_and_size_becomes_an_argument() {
        for preset in Preset::NAMED.into_iter().chain([Preset::Blank]) {
            let site = PostSite::from_preset(preset);
            let want = match preset {
                Preset::YoutubeVideos => (Some(1000), Some(120)),
                Preset::Tiktok => (Some(30), Some(120)),
                _ => (Some(15), Some(30)),
            };
            assert_eq!((site.auto_download_limit_mb, site.auto_download_secs), want);
        }
        let dl = download_cmd(&tiktok(), "u", "d", Path::new("s.txt"), Some(15));
        assert!(dl.windows(2).any(|w| w == ["--max-filesize", "15M"]));
    }

    #[test]
    fn path_lines_are_newest_first_and_skip_blanks() {
        let got: Vec<PathBuf> = path_lines("a.mp4\r\n\n b.mp4 \n").collect();
        assert_eq!(got, [PathBuf::from("b.mp4"), PathBuf::from("a.mp4")]);
    }

    #[test]
    fn twitter_x_downloads_are_named_by_post_id() {
        let site = PostSite::from_preset(Preset::TwitterX);
        assert!(site.download_args.contains("%(display_id)s"));
        assert!(!site.download_args.contains("--print"));
    }

    #[test]
    fn tiktok_preset_enables_the_photos_scraper() {
        assert!(PostSite::from_preset(Preset::Tiktok).use_tiktok_photos);
        assert!(!PostSite::from_preset(Preset::TwitterX).use_tiktok_photos);
        assert!(!PostSite::default().use_tiktok_photos);
    }

    fn tikwm_post(account: &str) -> Post {
        Post { id: "77".into(), account: account.into(), url: "https://www.tiktok.com/@a/video/77".into(), ..Default::default() }
    }

    fn tikwm_site(on: bool, account: Option<bool>) -> PostSite {
        let acct = Account { name: "a".into(), url: "https://www.tiktok.com/@a".into(), enabled: true, baselined: true, log_stdout: false, log_stderr: false, channel_id: None, latest_id: None, priority: CheckPriority::Normal, tikwm: account };
        PostSite { use_tikwm: on, accounts: vec![acct], ..Default::default() }
    }

    #[test]
    fn tikwm_is_off_by_default_and_follows_the_site() {
        assert!(!PostSite::default().use_tikwm && !PostSite::default().tikwm_fallback);
        assert!(!PostSite::from_preset(Preset::Tiktok).use_tikwm);
        assert!(tikwm_site(true, None).resolves_with_tikwm(&tikwm_post("a")));
        assert!(!tikwm_site(false, None).resolves_with_tikwm(&tikwm_post("a")));
    }

    #[test]
    fn an_accounts_tikwm_choice_overrides_the_site() {
        assert!(!tikwm_site(true, Some(false)).resolves_with_tikwm(&tikwm_post("a")));
        assert!(tikwm_site(false, Some(true)).resolves_with_tikwm(&tikwm_post("a")));
        assert!(tikwm_site(true, None).resolves_with_tikwm(&tikwm_post("other")));
    }

    #[test]
    fn a_one_off_request_overrides_the_site_and_the_account() {
        let mut post = tikwm_post("a");
        post.hq_want = true;
        assert!(tikwm_site(false, Some(false)).resolves_with_tikwm(&post));
    }

    #[test]
    fn tikwm_only_resolves_tiktok_videos() {
        let mut photo = tikwm_post("a");
        photo.photo = true;
        photo.hq_want = true;
        assert!(!tikwm_site(true, Some(true)).resolves_with_tikwm(&photo));
        let mut other = tikwm_post("a");
        other.url = "https://www.instagram.com/p/77/".into();
        assert!(!tikwm_site(true, Some(true)).resolves_with_tikwm(&other));
    }

    #[test]
    fn a_site_saved_before_tikwm_loads_with_its_defaults() {
        let site: PostSite = serde_json::from_str(r#"{"id": 3, "name": "TikTok"}"#).unwrap();
        assert!(!site.use_tikwm && !site.tikwm_fallback);
        assert_eq!(site.tikwm_check_times(), vec![10, 60]);
        let acct: Account = serde_json::from_str(r#"{"name": "a", "url": "u", "enabled": true, "baselined": true}"#).unwrap();
        assert_eq!(acct.tikwm, None);
        let post: Post = serde_json::from_str(r#"{"id": "1"}"#).unwrap();
        assert!(!post.hq && !post.hq_want);
    }

    #[test]
    fn removed_tikwm_gap_and_relisted_fields_load_from_old_json() {
        let site: PostSite = serde_json::from_str(r#"{"id": 3, "name": "TikTok", "tikwm_gap_secs": 3}"#).unwrap();
        assert_eq!(site.name, "TikTok");
        let post: Post = serde_json::from_str(r#"{"id": "1", "relisted": true}"#).unwrap();
        assert_eq!(post.id, "1");
    }

    #[test]
    fn photo_ids_and_titles_number_the_photos() {
        assert_eq!(photo_id("77", 1), "77");
        assert_eq!(photo_id("77", 3), "77_3");
        assert_eq!(photo_title("hi", 2, 4), "hi (2/4)");
        assert_eq!(photo_title("", 2, 4), "(2/4)");
        assert_eq!(photo_title("hi", 1, 1), "hi");
    }

    #[test]
    fn twitter_x_preset_uses_gallery_dl_and_the_default_intervals() {
        let site = PostSite::from_preset(Preset::TwitterX);
        assert_eq!(site.post_lister, PostLister::GalleryDl);
        assert_eq!((site.photo_downloader, site.video_downloader), (PhotoDownloader::Direct, VideoDownloader::Direct));
        assert!(site.gallery_dl_args.contains("--post-range 1-3"));
        assert_eq!(site.check_every, CheckEvery::default());
        assert_eq!(site.gallery_dl_args, TWITTER_X_GALLERY_DL_ARGS);
        assert!(site.gallery_dl_args.ends_with("{url}/tweets"));
        assert!(site.checker_args.contains("--cookies-from-browser firefox"));
        assert!(site.download_args.contains("--cookies-from-browser firefox"));
        assert_eq!(PostSite::default().post_lister, PostLister::Off);
    }

    #[test]
    fn post_lister_choices_are_labelled() {
        let labels: Vec<String> = PostLister::ALL.iter().map(PostLister::to_string).collect();
        assert_eq!(labels, ["yt-dlp", "Basic HTML scraper (X only)", "gallery-dl"]);
    }

    #[test]
    fn gallery_dl_defaults_and_command() {
        let mut site = PostSite::default();
        assert_eq!(site.gallery_dl_exe_or_default(), DEFAULT_GALLERY_DL_EXE);
        assert_eq!(site.gallery_dl_args_or_default(), DEFAULT_GALLERY_DL_ARGS);
        let args = gallery_cmd(&site, "https://x.com/a");
        assert_eq!(args.last().map(String::as_str), Some("https://x.com/a"));
        assert_eq!(gallery_cmd(&site, "https://x.com/a/").last(), args.last());
        assert!(args.contains(&"--post-range".to_string()) && args.contains(&"1-5".to_string()));
        assert!(args.contains(&"--dump-json".to_string()));
        let insta = gallery_cmd(&site, "https://www.instagram.com/a/");
        assert_eq!(insta.last().map(String::as_str), Some("https://www.instagram.com/a"));
        site.gallery_dl_args = "--dump-json {url}/tweets --post-range 1-5".into();
        assert_eq!(gallery_cmd(&site, "https://x.com/a/"), ["--dump-json", "https://x.com/a/tweets", "--post-range", "1-5"]);
        site.gallery_dl_args = "--dump-json --post-range 1-5".into();
        assert_eq!(gallery_cmd(&site, "https://x.com/a"), ["--dump-json", "--post-range", "1-5"]);
    }

    #[test]
    fn twitter_x_preset_lists_the_tweets_tab() {
        let site = PostSite::from_preset(Preset::TwitterX);
        let args = gallery_cmd(&site, "https://x.com/a/");
        assert_eq!(args.last().map(String::as_str), Some("https://x.com/a/tweets"));
        assert_eq!(args.iter().filter(|a| a.contains("x.com")).count(), 1);
    }

    #[test]
    fn instagram_preset_lists_posts_from_the_profile_url() {
        let site = PostSite::from_preset(Preset::Instagram);
        let args = gallery_cmd(&site, "https://www.instagram.com/a/posts/");
        assert_eq!(args.last().map(String::as_str), Some("https://www.instagram.com/a"));
        assert_eq!(args.iter().filter(|a| a.contains("instagram.com")).count(), 1);
        for flag in ["--resolve-json", "include=posts", "pinned=false", "1-12"] {
            assert!(args.iter().any(|a| a == flag), "missing {flag}");
        }
    }

    #[test]
    fn fast_check_command_needs_the_toggle_and_arguments() {
        let mut site = PostSite::from_preset(Preset::Instagram);
        assert_eq!(gallery_fast_cmd(&site, "https://www.instagram.com/a/"), None);
        site.gallery_dl_fast = true;
        let fast = gallery_fast_cmd(&site, "https://www.instagram.com/a/").unwrap();
        assert_eq!(fast.last().map(String::as_str), Some("https://www.instagram.com/a"));
        assert!(fast.iter().any(|a| a == "1-1") && !fast.iter().any(|a| a == "1-5"));
        assert_eq!(gallery_fast_cmd(&PostSite::from_preset(Preset::TwitterX), "https://x.com/a"), None);
        site.gallery_dl_fast_args = "  ".into();
        assert_eq!(gallery_fast_cmd(&site, "https://www.instagram.com/a/"), None);
        site.gallery_dl_fast_args = INSTAGRAM_GALLERY_DL_FAST_ARGS.into();
        site.gallery_dl_fast = false;
        assert_eq!(gallery_fast_cmd(&site, "https://www.instagram.com/a/"), None);
        let (x, blank) = (PostSite::from_preset(Preset::TwitterX), PostSite::default());
        assert!(!x.gallery_dl_fast && x.gallery_dl_fast_args.is_empty() && !blank.gallery_dl_fast);
    }

    #[test]
    fn instagram_preset_lists_with_gallery_dl_and_downloads_directly() {
        let site = PostSite::from_preset(Preset::Instagram);
        assert_eq!((site.name.as_str(), site.site_key.as_str()), ("Instagram Posts", "instagram"));
        assert_eq!(site.check_every, CheckEvery { highest: Some(3600), high: Some(21600), normal: Some(43200), low: Some(86400), lowest: Some(172800) });
        assert!(!site.gallery_dl_fast);
        assert_eq!((site.photo_downloader, site.video_downloader), (PhotoDownloader::Direct, VideoDownloader::Direct));
        assert_eq!((site.download_wait_secs, site.download_jitter_secs), (45, 30));
        assert_eq!(site.gallery_dl_download_or_default(), DEFAULT_GALLERY_DL_DOWNLOAD_ARGS);
        assert_eq!(site.account_from_input("@IceyWifey444").unwrap().url, "https://www.instagram.com/iceywifey444/");
        assert_eq!(site.account_from_input("https://www.instagram.com/ash/posts/").unwrap().name, "ash");
    }

    #[test]
    fn snapchat_preset_lists_the_profile_and_downloads_snaps_directly() {
        let site = PostSite::from_preset(Preset::Snapchat);
        assert_eq!((site.name.as_str(), site.site_key.as_str(), site.interval_for(CheckPriority::Normal)), ("Snapchat", "snapchat", 900));
        assert_eq!((site.post_lister, site.photo_downloader, site.video_downloader), (PostLister::GalleryDl, PhotoDownloader::Direct, VideoDownloader::Direct));
        assert!(!site.gallery_dl_fast);
        assert_eq!(site.account_from_input("@Charli").unwrap().url, "https://www.snapchat.com/@charli");
        assert_eq!(site.account_from_input("https://www.snapchat.com/@carlyjoy.b").unwrap().name, "carlyjoy.b");
        let args = gallery_cmd(&site, "https://www.snapchat.com/@charli/");
        assert_eq!(args.last().map(String::as_str), Some("https://www.snapchat.com/@charli"));
        assert!(!args.iter().any(|a| a == "--range" || a == "--post-range"));
        let filter = args.iter().position(|a| a == "--filter").unwrap();
        assert_eq!(args[filter + 1], "highlight is False");
        let sources = args.iter().position(|a| a == "--extractors").unwrap();
        assert!(args[sources + 1].ends_with("/gallery-dl-custom") && !args[sources + 1].contains('{'));
        assert_eq!(PostSite::default().video_downloader, VideoDownloader::YtDlp);
    }

    #[test]
    fn dir_tokens_follow_the_bundled_executables_not_the_configured_paths() {
        let mut site = PostSite::from_preset(Preset::Snapchat);
        let bundled = format!("{}/gallery-dl-custom", crate::engine::exepath::bundled_dir("gallery-dl"));
        assert!(gallery_cmd(&site, "https://www.snapchat.com/@charli").contains(&bundled));
        site.gallery_dl_exe = "/opt/gdl/gallery-dl".into();
        assert!(gallery_cmd(&site, "https://www.snapchat.com/@charli").contains(&bundled));
        let mut tiktok = PostSite::from_preset(Preset::Tiktok);
        let acct = tiktok.account_from_input("emiru").unwrap();
        let plugin = format!("{}/yt-dlp-custom", crate::engine::exepath::bundled_dir("yt-dlp"));
        assert!(account_checker_cmd(&tiktok, &acct).contains(&plugin));
        tiktok.exe_path = "/opt/ytdlp/yt-dlp".into();
        assert!(account_checker_cmd(&tiktok, &acct).contains(&plugin));
    }

    #[test]
    fn gallery_dl_download_command_names_files_and_caps_size() {
        let site = PostSite::from_preset(Preset::Instagram);
        let args = gallery_download_cmd(&site, "https://www.instagram.com/p/x/", "out", "a_20261125_1", Some(15));
        assert_eq!(args.iter().filter(|a| a.as_str() == "https://www.instagram.com/p/x/").count(), 1);
        let tail: Vec<&str> = args.iter().rev().take(6).rev().map(String::as_str).collect();
        assert_eq!(tail, ["-D", "out", "-f", "a_20261125_1_{num}.{extension}", "--filesize-max", "15M"]);
        assert!(!gallery_download_cmd(&site, "u", "out", "s", None).contains(&"--filesize-max".to_string()));
    }

    #[test]
    fn old_posts_json_without_the_new_fields_still_loads() {
        let site: PostSite = serde_json::from_str(r#"{"id":3,"name":"Twitter/X","use_x_scraper":true}"#).unwrap();
        assert_eq!((site.post_lister, site.photo_downloader, site.video_downloader), (PostLister::Off, PhotoDownloader::Direct, VideoDownloader::YtDlp));
        assert!(site.site_key.is_empty());
        assert_eq!((site.download_wait_secs, site.download_jitter_secs), (DEFAULT_DOWNLOAD_WAIT_SECS, DEFAULT_DOWNLOAD_JITTER_SECS));
        let post: Post = serde_json::from_str(r#"{"id":"1"}"#).unwrap();
        assert!(post.image_urls.is_empty() && post.video_url.is_none() && post.num == 0);
        let saved = serde_json::to_string(&post).unwrap();
        assert!(!saved.contains("video_url") && !saved.contains("\"num\""));
    }

    #[test]
    fn old_interval_is_ignored_and_accounts_start_at_normal() {
        let site: PostSite = serde_json::from_str(r#"{"id":3,"name":"A","interval_secs":45,"accounts":[{"name":"x","url":"u","enabled":true,"baselined":true}]}"#).unwrap();
        let secs: Vec<u64> = CheckPriority::ALL.iter().map(|p| site.interval_for(*p)).collect();
        assert_eq!(secs, vec![60, 300, 900, 3600, 21600]);
        assert_eq!(site.accounts[0].priority, CheckPriority::Normal);
    }

    #[test]
    fn interval_for_never_goes_below_the_minimum() {
        let mut site = PostSite::default();
        site.check_every.set(CheckPriority::Highest, Some(1));
        assert_eq!(site.interval_for(CheckPriority::Highest), MIN_INTERVAL_SECS);
    }

    #[test]
    fn next_download_wait_stays_within_wait_and_jitter() {
        let site = PostSite { download_wait_secs: 45, download_jitter_secs: 30, ..Default::default() };
        for _ in 0..50 {
            let secs = site.next_download_wait().as_secs();
            assert!((45..=75).contains(&secs));
        }
        let fixed = PostSite { download_wait_secs: 10, download_jitter_secs: 0, ..Default::default() };
        assert_eq!(fixed.next_download_wait().as_secs(), 10);
    }

    #[test]
    fn renamed_helper_field_and_removed_toggles_load_from_old_posts_json() {
        let json = r#"{"id":3,"name":"Twitter/X","x_helper":"GalleryDl","gallery_dl_photos":false}"#;
        let site: PostSite = serde_json::from_str(json).unwrap();
        assert_eq!((site.post_lister, site.photo_downloader), (PostLister::GalleryDl, PhotoDownloader::Direct));
        let saved = serde_json::to_string(&site).unwrap();
        assert!(saved.contains("\"post_lister\":\"GalleryDl\"") && !saved.contains("x_helper"));
    }

    #[test]
    fn twitter_x_preset_builds_profile_urls() {
        let site = PostSite::from_preset(Preset::TwitterX);
        assert_eq!(site.name, "Twitter/X");
        assert_eq!(site.account_from_input("@smeepsx").unwrap().url, "https://x.com/smeepsx");
        assert_eq!(site.account_from_input("https://x.com/ash/").unwrap().name, "ash");
    }

    #[test]
    fn presets_are_found_by_name() {
        assert_eq!(Preset::from_name(" twitter/x "), Preset::TwitterX);
        assert_eq!(Preset::from_name("Blank"), Preset::Blank);
        assert_eq!(Preset::from_name("other"), Preset::Blank);
    }

    #[test]
    fn m3u8_command_fills_the_url() {
        assert_eq!(m3u8_cmd(&tiktok(), "https://x/v/1"), vec!["--no-warnings", "--no-playlist", "--get-url", "https://x/v/1"]);
    }

    #[test]
    fn thumb_names_are_filesystem_safe() {
        assert_eq!(thumb_name("a/b:1"), "a_b_1.jpg");
    }
}
