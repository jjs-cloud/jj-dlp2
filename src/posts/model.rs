//! Data model of the Posts monitor: sites, accounts and posts, and the yt-dlp command lines built from them.

use crate::api::{CheckEvery, CheckPriority, SiteKey, DEFAULT_EXE};
use crate::engine::template::tokenize;
use crate::notify;
use crate::sites::retarget_url;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fmt;
use std::path::{Path, PathBuf};

/// Default seconds between checks of an account, Highest to Lowest.
pub const POSTS_INTERVAL_DEFAULTS: [u64; 5] = [60, 300, 900, 3600, 21600];
/// Days before unstarred posts are deleted, in every template but Twitch Vods.
pub const DEFAULT_AUTO_DELETE_DAYS: u64 = 30;
/// Megabytes above which automatic downloads are skipped.
pub const DEFAULT_AUTO_DOWNLOAD_LIMIT_MB: u64 = 30;
/// Seconds after which automatic downloads are cancelled.
pub const DEFAULT_AUTO_DOWNLOAD_SECS: u64 = 120;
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
mod tests;
