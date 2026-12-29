//! Default changes for existing users: the table of settings put back to a new value once, and the
//! revision that says which of them a config folder has already had. A new default is added here.

use crate::api::SiteKey;
use crate::reset_rules::*;

/// Config revision of this build; bump it whenever entries are added to `RESETS`.
pub const CONFIG_REV: u32 = 28;

/// Resets to apply; each entry's `rev` is the `CONFIG_REV` it was added at (always above 1).
///
/// A key names the field exactly as it is in the settings files; `.site(..)` limits it to one built-in site.
pub const RESETS: &[Reset] = &[
    // ---- Examples (uncomment one, set its rev to the new CONFIG_REV, and bump CONFIG_REV) ----
    // Every Livestreams site goes back to the default yt-dlp path, whatever it is set to now.
    // Reset::always(3, Key::Live(LiveField::ExePath)),
    //
    // Only the Twitch Livestreams site goes back to the default yt-dlp path.
    // Reset::always(3, Key::Live(LiveField::ExePath)).site(SiteKey::Twitch),
    //
    // Livestreams sites that still have this exact old text get the site template's checker arguments.
    // Reset::if_equals(3, Key::Live(LiveField::CheckerArgs), Val::Text("--old-args {urls}")),
    //
    // Every Posts site that uses this exact yt-dlp path goes back to the default path.
    // Reset::if_equals(3, Key::Posts(PostsField::ExePath), Val::Text("old-yt-dlp")),
    //
    // Posts sites with no download size limit get their template's limit.
    // Reset::if_equals(3, Key::Posts(PostsField::AutoDownloadLimitMb), Val::Unset),
    //
    // Turns notifications back on for every Posts site, even ones where they were switched off.
    // Reset::always(3, Key::Posts(PostsField::Notify)),
    //
    // Only the YouTube Shorts Posts site gets automatic download turned off, if it is on now.
    // Reset::if_equals(3, Key::Posts(PostsField::AutoDownload), Val::Flag(true)).site(SiteKey::YoutubeShorts),
    //
    // The global output folder goes back to its default.
    // Reset::always(3, Key::Settings(SettingsField::DefaultOutputDir)),
    //
    // Every streamer stops logging recorder output to a file.
    // Reset::always(3, Key::Streamer(StreamerField::LogStdout)),
    //
    // Update checks are turned back on.
    // Reset::always(3, Key::Update(UpdateField::Enabled)),
    //
    // Only a Compact view row height of exactly 40 goes back to the default.
    // Reset::if_equals(3, Key::Gui(GuiField::RowMax), Val::Float(40.0)),
    //
    // The Kick Livestreams site goes back to its default switch (on), even if it was switched off.
    // Reset::always(3, Key::Disabled(DisabledField::Live)).site(SiteKey::Kick),
    // ---- Entries ----
    // Turns "Use TikTok Photos scraper" on for the TikTok posts site.
    Reset::if_equals(2, Key::Posts(PostsField::UseTiktokPhotos), Val::Flag(false)).site(SiteKey::Tiktok),
    // Switches the Twitter/X posts site to the gallery-dl helper.
    Reset::always(3, Key::Posts(PostsField::PostLister)).site(SiteKey::TwitterX),
    // Sets the Twitter/X posts site's checker and downloader arguments to the template values.
    Reset::always(4, Key::Posts(PostsField::CheckerArgs)).site(SiteKey::TwitterX),
    Reset::always(4, Key::Posts(PostsField::DownloadArgs)).site(SiteKey::TwitterX),
    // Sets the Twitter/X posts site's gallery-dl listing arguments to the template value (--post-range counts posts, not files).
    Reset::always(5, Key::Posts(PostsField::GalleryDlArgs)).site(SiteKey::TwitterX),
    // Sets the Instagram posts site's gallery-dl listing and fast check arguments to the template values (reels removed).
    Reset::always(6, Key::Posts(PostsField::GalleryDlArgs)).site(SiteKey::Instagram),
    Reset::always(6, Key::Posts(PostsField::GalleryDlFastArgs)).site(SiteKey::Instagram),
    // Sets the Twitter/X and Instagram gallery-dl arguments to the template values (`{url}` is the profile URL; `/tweets` is in the arguments).
    Reset::always(7, Key::Posts(PostsField::GalleryDlArgs)).site(SiteKey::TwitterX),
    Reset::always(7, Key::Posts(PostsField::GalleryDlArgs)).site(SiteKey::Instagram),
    Reset::always(7, Key::Posts(PostsField::GalleryDlFastArgs)).site(SiteKey::Instagram),
    Reset::always(7, Key::Live(LiveField::GalleryDlArgs)).site(SiteKey::TwitterX),
    // Sets the Instagram posts site's "Fast check latest post" to the template value (on).
    Reset::always(8, Key::Posts(PostsField::GalleryDlFast)).site(SiteKey::Instagram),
    // Turns Flash for errors off on the Twitter/X Livestreams site (the template value).
    Reset::always(9, Key::Live(LiveField::FlashErrors)).site(SiteKey::TwitterX),
    // Sets the downloaders and the wait between downloads of the Twitter/X, Instagram and Snapchat sites to the template values.
    Reset::always(10, Key::Posts(PostsField::PhotoDownloader)).site(SiteKey::TwitterX),
    Reset::always(10, Key::Posts(PostsField::VideoDownloader)).site(SiteKey::TwitterX),
    Reset::always(10, Key::Posts(PostsField::DownloadWaitSecs)).site(SiteKey::TwitterX),
    Reset::always(10, Key::Posts(PostsField::DownloadJitterSecs)).site(SiteKey::TwitterX),
    Reset::always(10, Key::Posts(PostsField::PhotoDownloader)).site(SiteKey::Instagram),
    Reset::always(10, Key::Posts(PostsField::VideoDownloader)).site(SiteKey::Instagram),
    Reset::always(10, Key::Posts(PostsField::DownloadWaitSecs)).site(SiteKey::Instagram),
    Reset::always(10, Key::Posts(PostsField::DownloadJitterSecs)).site(SiteKey::Instagram),
    Reset::always(10, Key::Posts(PostsField::PhotoDownloader)).site(SiteKey::Snapchat),
    Reset::always(10, Key::Posts(PostsField::VideoDownloader)).site(SiteKey::Snapchat),
    Reset::always(10, Key::Posts(PostsField::DownloadWaitSecs)).site(SiteKey::Snapchat),
    Reset::always(10, Key::Posts(PostsField::DownloadJitterSecs)).site(SiteKey::Snapchat),
    // Lists the newest 12 Instagram posts (one feed request) instead of 5.
    Reset::always(10, Key::Posts(PostsField::GalleryDlArgs)).site(SiteKey::Instagram),
    // Adds --verbose (and --print-traffic for yt-dlp) to the checker arguments of the built-in sites, so their requests are counted.
    Reset::always(11, Key::Live(LiveField::CheckerArgs)),
    Reset::always(11, Key::Live(LiveField::GalleryDlArgs)).site(SiteKey::TwitterX),
    Reset::always(11, Key::Posts(PostsField::CheckerArgs)),
    Reset::always(11, Key::Posts(PostsField::GalleryDlArgs)).site(SiteKey::TwitterX),
    Reset::always(11, Key::Posts(PostsField::GalleryDlArgs)).site(SiteKey::Instagram),
    Reset::always(11, Key::Posts(PostsField::GalleryDlArgs)).site(SiteKey::Snapchat),
    Reset::always(11, Key::Posts(PostsField::GalleryDlFastArgs)).site(SiteKey::Instagram),
    // Turns Warn and Flash for Stalled off on the Twitter/X Livestreams site (the template values).
    Reset::always(12, Key::Live(LiveField::WarnStalled)).site(SiteKey::TwitterX),
    Reset::always(12, Key::Live(LiveField::FlashStalled)).site(SiteKey::TwitterX),
    // Lists the newest 3 Twitter/X posts instead of 5, and sets its video downloader to Direct (the template values).
    Reset::always(13, Key::Posts(PostsField::GalleryDlArgs)).site(SiteKey::TwitterX),
    Reset::always(13, Key::Posts(PostsField::VideoDownloader)).site(SiteKey::TwitterX),
    // Sets the Youtube Videos listing arguments to the template value (lists the channel's /videos tab).
    Reset::always(14, Key::Posts(PostsField::CheckerArgs)).site(SiteKey::YoutubeVideos),
    // Sets the Youtube Shorts listing arguments (lists the /shorts tab) and profile URL template (no /shorts) to the template values; accounts built from the old template follow it.
    Reset::always(14, Key::Posts(PostsField::CheckerArgs)).site(SiteKey::YoutubeShorts),
    Reset::always(14, Key::Posts(PostsField::UrlTemplate)).site(SiteKey::YoutubeShorts),
    // Sets the Snapchat posts site's gallery-dl listing arguments to the template value (live story only, custom extractor loaded with --extractors).
    Reset::always(15, Key::Posts(PostsField::GalleryDlArgs)).site(SiteKey::Snapchat),
    // Turns "Fast check latest post" off, sets the check intervals (1h, 6h, 12h, 24h, 48h) and renames the Instagram posts site to "Instagram Posts" (the template values).
    Reset::always(16, Key::Posts(PostsField::GalleryDlFast)).site(SiteKey::Instagram),
    Reset::always(16, Key::Posts(PostsField::CheckEvery)).site(SiteKey::Instagram),
    Reset::always(16, Key::Posts(PostsField::Name)).site(SiteKey::Instagram),
    // Sets the log amber words to the defaults, which add "not confirmed".
    Reset::always(17, Key::Gui(GuiField::LogWarnWords)),
    // Turns Quick check on for every Livestreams site, and sets the Twitter/X site's live check interval to 900 seconds (the template value).
    Reset::always(18, Key::Live(LiveField::QuickCheck)),
    Reset::always(18, Key::Live(LiveField::CheckEveryLive)).site(SiteKey::TwitterX),
    // Sets the TikTok posts site's checker and downloader arguments to the template values (feed plugin, {secUid} and {deviceID}).
    Reset::always(19, Key::Posts(PostsField::CheckerArgs)).site(SiteKey::Tiktok),
    Reset::always(19, Key::Posts(PostsField::DownloadArgs)).site(SiteKey::Tiktok),
    // Sets the TikTok posts site's checker arguments to the template value (plugin folder is now {yt_dlp_dir}/yt-dlp-custom).
    Reset::always(20, Key::Posts(PostsField::CheckerArgs)).site(SiteKey::Tiktok),
    // Sets the Youtube Livestreams site's live check interval to 900 seconds (the template value).
    Reset::always(21, Key::Live(LiveField::CheckEveryLive)).site(SiteKey::Youtube),
    // Sets the TikTok Livestreams site's checker and recorder arguments to the template values (loads the jj-tiktok-live plugin).
    Reset::always(22, Key::Live(LiveField::CheckerArgs)).site(SiteKey::Tiktok),
    Reset::always(22, Key::Live(LiveField::RecorderArgs)).site(SiteKey::Tiktok),
    // Sets the log red words (adds "stalled"), the red not words ("reset:") and the amber words (adds "reset:", "auto-deleted", "skipping", "waiting"; drops "stalled") to the defaults.
    Reset::always(23, Key::Gui(GuiField::LogErrorWords)),
    Reset::always(23, Key::Gui(GuiField::LogErrorNotWords)),
    Reset::always(23, Key::Gui(GuiField::LogWarnWords)),
    // Sets the TikTok posts site's automatic download limits to the template values (30 MB, 120 seconds).
    Reset::always(24, Key::Posts(PostsField::AutoDownloadLimitMb)).site(SiteKey::Tiktok),
    Reset::always(24, Key::Posts(PostsField::AutoDownloadSecs)).site(SiteKey::Tiktok),
    // Sets the YouTube Shorts posts site's downloader arguments to the template value (prefers H.264/AAC MP4).
    Reset::always(25, Key::Posts(PostsField::DownloadArgs)).site(SiteKey::YoutubeShorts),
    // Switches the Chaturbate Livestreams site back on; Instagram Posts stays off.
    Reset::always(26, Key::Disabled(DisabledField::Live)).site(SiteKey::Chaturbate),
    // Sets the log green words to the defaults, which drop "is live".
    Reset::always(27, Key::Gui(GuiField::LogGoodWords)),
    // Raises automatic download limits still at the old 15 MB and 30 seconds to the template values (30 MB, 120 seconds).
    Reset::if_equals(28, Key::Posts(PostsField::AutoDownloadLimitMb), Val::Num(15)).site(SiteKey::YoutubeShorts),
    Reset::if_equals(28, Key::Posts(PostsField::AutoDownloadSecs), Val::Num(30)).site(SiteKey::YoutubeShorts),
    Reset::if_equals(28, Key::Posts(PostsField::AutoDownloadLimitMb), Val::Num(15)).site(SiteKey::TwitchVods),
    Reset::if_equals(28, Key::Posts(PostsField::AutoDownloadSecs), Val::Num(30)).site(SiteKey::TwitchVods),
    Reset::if_equals(28, Key::Posts(PostsField::AutoDownloadLimitMb), Val::Num(15)).site(SiteKey::TwitterX),
    Reset::if_equals(28, Key::Posts(PostsField::AutoDownloadSecs), Val::Num(30)).site(SiteKey::TwitterX),
    Reset::if_equals(28, Key::Posts(PostsField::AutoDownloadLimitMb), Val::Num(15)).site(SiteKey::Instagram),
    Reset::if_equals(28, Key::Posts(PostsField::AutoDownloadSecs), Val::Num(30)).site(SiteKey::Instagram),
    Reset::if_equals(28, Key::Posts(PostsField::AutoDownloadLimitMb), Val::Num(15)).site(SiteKey::Snapchat),
    Reset::if_equals(28, Key::Posts(PostsField::AutoDownloadSecs), Val::Num(30)).site(SiteKey::Snapchat),
];
