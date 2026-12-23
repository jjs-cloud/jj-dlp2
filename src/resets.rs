//! One-time resets of stored settings, applied on the first launch after a release that adds them.

use crate::api::{CheckEvery, FolderLayout, Settings, Site, SiteKey, Streamer, StreamerOptions};
use crate::disabled::{self, DisabledSites};
use crate::gui::prefs;
use crate::policy::posts::{self, PostSite, PostsConfig, Preset as PostsPreset};
use crate::policy::update::{self, UpdateConfig};
use crate::policy::{key_for_name, new_site, Preset};
use crate::settings;
use serde::{Deserialize, Serialize};
use std::fmt::Debug;
use std::path::PathBuf;
use std::sync::Mutex;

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

/// A previously stored value to match; `Unset` matches a blank (`None`) field.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
pub enum Val {
    Text(&'static str),
    Num(u64),
    Flag(bool),
    Float(f32),
    Layout(FolderLayout),
    Unset,
}

/// Whether a reset overrides every value or only a known old one.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
pub enum When {
    Always,
    IfEquals(Val),
}

/// A resettable setting; each variant wraps the fields of one settings file, named like the field.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Settings(SettingsField),
    /// A Livestreams site (`sites.json`).
    Live(LiveField),
    Streamer(StreamerField),
    /// A Posts site (`posts.json`).
    Posts(PostsField),
    Update(UpdateField),
    Gui(GuiField),
    /// A built-in site's on/off switch (`disabled_sites.json`); it goes back to the site's default.
    Disabled(DisabledField),
}

/// Sections of `disabled_sites.json`.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisabledField {
    Live,
    Posts,
}

/// Fields of `settings.json`.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsField {
    DefaultOutputDir,
}

/// Livestreams site fields; checker args, recorder args, gallery-dl args, URL template and color re-apply the site template.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveField {
    ExePath,
    CheckerArgs,
    RecorderArgs,
    GalleryDlArgs,
    CheckEveryLive,
    QuickCheck,
    UrlTemplate,
    OutputDir,
    FolderLayout,
    LogCheckerStdout,
    LogCheckerStderr,
    EndAfterMinutes,
    FileExistsGraceSecs,
    GrowthGraceSecs,
    StallWindowSecs,
    FileCheckIntervalSecs,
    WarningClearMinutes,
    RestartThreshold,
    Color,
    FlashErrors,
    WarnStalled,
    FlashStalled,
}

/// Streamer option fields.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamerField {
    LogStdout,
    LogStderr,
    FolderLayout,
}

/// Posts site fields; the first group re-applies the site template, the rest use the plain default.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PostsField {
    Name,
    CheckerArgs,
    CheckEvery,
    DownloadArgs,
    UrlTemplate,
    PostLister,
    GalleryDlArgs,
    GalleryDlFastArgs,
    GalleryDlFast,
    PhotoDownloader,
    VideoDownloader,
    DownloadWaitSecs,
    DownloadJitterSecs,
    UseTiktokPhotos,
    AutoDownload,
    AutoDownloadLimitMb,
    AutoDownloadSecs,
    Backfill,
    OpenM3u8,
    AutoDeleteDays,
    ExePath,
    OutputDir,
    MarkOnOpen,
    Notify,
    NotifyDesktop,
    NotifyNtfy,
    NtfyTopic,
    M3u8Args,
    PlayerPath,
    LogDownloadStdout,
    LogDownloadStderr,
}

/// Fields of `update.json`.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateField {
    Enabled,
    IncludeRc,
}

/// Fields of `gui.json`.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuiField {
    Theme,
    Compact,
    RowMin,
    RowMax,
    NameClip,
    LogLines,
    LogErrorWords,
    LogErrorNotWords,
    LogWarnWords,
    LogGoodWords,
    RememberSize,
    WinW,
    WinH,
}

/// One entry of `RESETS`.
#[derive(Debug, Clone, Copy)]
pub struct Reset {
    pub rev: u32,
    pub key: Key,
    pub when: When,
    /// Limits a `Live` or `Posts` reset to the site with this key; `None` means every site.
    pub site: Option<SiteKey>,
}

#[allow(dead_code)]
impl Reset {
    /// Resets the setting whatever its current value.
    pub const fn always(rev: u32, key: Key) -> Self {
        Self { rev, key, when: When::Always, site: None }
    }

    /// Resets the setting only if it still holds `old`.
    pub const fn if_equals(rev: u32, key: Key, old: Val) -> Self {
        Self { rev, key, when: When::IfEquals(old), site: None }
    }

    /// Limits the reset to the built-in site with this key, even if it was renamed; custom sites are skipped.
    pub const fn site(self, key: SiteKey) -> Self {
        Self { rev: self.rev, key: self.key, when: self.when, site: Some(key) }
    }

    /// Whether a site with this stored `site_key` is in scope.
    fn targets(&self, site_key: &str) -> bool {
        match self.site {
            Some(k) => k.slug() == site_key,
            None => true,
        }
    }
}

/// A field type that can be compared with a `Val`.
pub trait Resettable {
    fn eq_val(&self, v: &Val) -> bool;

    fn matches(&self, when: &When) -> bool {
        match when {
            When::Always => true,
            When::IfEquals(v) => self.eq_val(v),
        }
    }
}

impl Resettable for String {
    fn eq_val(&self, v: &Val) -> bool {
        matches!(v, Val::Text(t) if self.trim() == *t)
    }
}

impl Resettable for bool {
    fn eq_val(&self, v: &Val) -> bool {
        matches!(v, Val::Flag(b) if self == b)
    }
}

impl Resettable for f32 {
    fn eq_val(&self, v: &Val) -> bool {
        matches!(v, Val::Float(f) if (*self - *f).abs() < 1e-3)
    }
}

impl Resettable for CheckEvery {
    fn eq_val(&self, _: &Val) -> bool {
        false
    }
}

impl Resettable for posts::PostLister {
    fn eq_val(&self, _: &Val) -> bool {
        false
    }
}

impl Resettable for posts::PhotoDownloader {
    fn eq_val(&self, _: &Val) -> bool {
        false
    }
}

impl Resettable for posts::VideoDownloader {
    fn eq_val(&self, _: &Val) -> bool {
        false
    }
}

impl Resettable for u64 {
    fn eq_val(&self, v: &Val) -> bool {
        matches!(v, Val::Num(n) if self == n)
    }
}

impl Resettable for FolderLayout {
    fn eq_val(&self, v: &Val) -> bool {
        matches!(v, Val::Layout(l) if self == l)
    }
}

impl Resettable for Option<u64> {
    fn eq_val(&self, v: &Val) -> bool {
        match v {
            Val::Num(n) => self.is_some_and(|x| x == *n),
            Val::Unset => self.is_none(),
            _ => false,
        }
    }
}

impl Resettable for Option<u32> {
    fn eq_val(&self, v: &Val) -> bool {
        match v {
            Val::Num(n) => self.is_some_and(|x| u64::from(x) == *n),
            Val::Unset => self.is_none(),
            _ => false,
        }
    }
}

impl Resettable for Option<FolderLayout> {
    fn eq_val(&self, v: &Val) -> bool {
        match v {
            Val::Layout(l) => self.is_some_and(|x| x == *l),
            Val::Unset => self.is_none(),
            _ => false,
        }
    }
}

impl Resettable for Option<String> {
    fn eq_val(&self, v: &Val) -> bool {
        match v {
            Val::Text(t) => self.as_deref().is_some_and(|s| s.eq_ignore_ascii_case(t)),
            Val::Unset => self.is_none(),
            _ => false,
        }
    }
}

/// Sets `cur` to `to` if the reset applies and the value differs; returns "old -> new" when changed.
pub fn reset_field<T: Resettable + PartialEq + Debug>(cur: &mut T, to: T, when: &When) -> Option<String> {
    if *cur == to || !cur.matches(when) {
        return None;
    }
    let change = format!("{cur:?} -> {to:?}");
    *cur = to;
    Some(change)
}

fn describe(field: &str, change: Option<String>) -> Option<String> {
    change.map(|c| format!("{field} reset: {c}"))
}

/// Like `reset_field` with the template value as target; sites without a template are skipped.
fn reset_preset<T: Resettable + PartialEq + Debug>(cur: &mut T, to: Option<T>, field: &str, when: &When) -> Option<String> {
    to.and_then(|v| describe(field, reset_field(cur, v, when)))
}

/// The Livestreams template the site's key belongs to, if any.
fn preset_for(site: &Site) -> Option<crate::policy::NewSite> {
    let preset = Preset::from_key(site.key()?);
    (!matches!(preset, Preset::Blank)).then(|| new_site(preset))
}

fn reset_site(site: &mut Site, field: LiveField, when: &When) -> Option<String> {
    let p = preset_for(site);
    match field {
        LiveField::ExePath => describe("exe_path", reset_field(&mut site.exe_path, String::new(), when)),
        LiveField::CheckerArgs => reset_preset(&mut site.checker_args, p.map(|p| p.checker_args), "checker_args", when),
        LiveField::RecorderArgs => {
            reset_preset(&mut site.recorder_args, p.map(|p| p.recorder_args), "recorder_args", when)
        }
        LiveField::GalleryDlArgs => reset_preset(&mut site.gallery_dl_args, p.map(|p| p.gallery_dl_args), "gallery_dl_args", when),
        LiveField::CheckEveryLive => {
            reset_preset(&mut site.check_every_live, p.map(|p| p.check_every_live), "check_every_live", when)
        }
        LiveField::QuickCheck => describe("quick_check", reset_field(&mut site.quick_check, true, when)),
        LiveField::UrlTemplate => reset_preset(&mut site.url_template, p.map(|p| p.url_template), "url_template", when),
        LiveField::Color => reset_preset(&mut site.color, p.map(|p| p.color), "color", when),
        LiveField::FlashErrors => reset_preset(&mut site.flash_errors, p.map(|p| p.flash_errors), "flash_errors", when),
        LiveField::WarnStalled => reset_preset(&mut site.warn_stalled, p.map(|p| p.warn_stalled), "warn_stalled", when),
        LiveField::FlashStalled => reset_preset(&mut site.flash_stalled, p.map(|p| p.flash_stalled), "flash_stalled", when),
        LiveField::OutputDir => describe("output_dir", reset_field(&mut site.output_dir, String::new(), when)),
        LiveField::FolderLayout => {
            describe("folder_layout", reset_field(&mut site.folder_layout, FolderLayout::default(), when))
        }
        LiveField::LogCheckerStdout => describe("log_checker_stdout", reset_field(&mut site.log_checker_stdout, false, when)),
        LiveField::LogCheckerStderr => describe("log_checker_stderr", reset_field(&mut site.log_checker_stderr, false, when)),
        LiveField::EndAfterMinutes => describe("end_after_minutes", reset_field(&mut site.end_after_minutes, None, when)),
        LiveField::FileExistsGraceSecs => {
            describe("file_exists_grace_secs", reset_field(&mut site.file_exists_grace_secs, None, when))
        }
        LiveField::GrowthGraceSecs => describe("growth_grace_secs", reset_field(&mut site.growth_grace_secs, None, when)),
        LiveField::StallWindowSecs => describe("stall_window_secs", reset_field(&mut site.stall_window_secs, None, when)),
        LiveField::FileCheckIntervalSecs => {
            describe("file_check_interval_secs", reset_field(&mut site.file_check_interval_secs, None, when))
        }
        LiveField::WarningClearMinutes => {
            describe("warning_clear_minutes", reset_field(&mut site.warning_clear_minutes, None, when))
        }
        LiveField::RestartThreshold => describe("restart_threshold", reset_field(&mut site.restart_threshold, None, when)),
    }
}

fn reset_streamer(streamer: &mut Streamer, field: StreamerField, when: &When) -> Option<String> {
    let d = StreamerOptions::default();
    let o = &mut streamer.options;
    match field {
        StreamerField::LogStdout => describe("log_stdout", reset_field(&mut o.log_stdout, d.log_stdout, when)),
        StreamerField::LogStderr => describe("log_stderr", reset_field(&mut o.log_stderr, d.log_stderr, when)),
        StreamerField::FolderLayout => describe("folder_layout", reset_field(&mut o.folder_layout, d.folder_layout, when)),
    }
}

/// The Posts template the site's key belongs to, if any.
fn post_preset_for(site: &PostSite) -> Option<PostSite> {
    let preset = PostsPreset::from_key(site.key()?);
    (preset != PostsPreset::Blank).then(|| PostSite::from_preset(preset))
}

fn reset_post_site(site: &mut PostSite, field: PostsField, when: &When) -> Option<String> {
    let d = PostSite::default();
    let p = post_preset_for(site);
    match field {
        PostsField::CheckerArgs => reset_preset(&mut site.checker_args, p.map(|p| p.checker_args), "checker_args", when),
        PostsField::Name => reset_preset(&mut site.name, p.map(|p| p.name), "name", when),
        PostsField::CheckEvery => reset_preset(&mut site.check_every, p.map(|p| p.check_every), "check_every", when),
        PostsField::DownloadArgs => reset_preset(&mut site.download_args, p.map(|p| p.download_args), "download_args", when),
        PostsField::UrlTemplate => reset_preset(&mut site.url_template, p.map(|p| p.url_template), "url_template", when),
        PostsField::PostLister => reset_preset(&mut site.post_lister, p.map(|p| p.post_lister), "post_lister", when),
        PostsField::GalleryDlArgs => {
            reset_preset(&mut site.gallery_dl_args, p.map(|p| p.gallery_dl_args), "gallery_dl_args", when)
        }
        PostsField::GalleryDlFastArgs => reset_preset(
            &mut site.gallery_dl_fast_args,
            p.map(|p| p.gallery_dl_fast_args),
            "gallery_dl_fast_args",
            when,
        ),
        PostsField::GalleryDlFast => {
            reset_preset(&mut site.gallery_dl_fast, p.map(|p| p.gallery_dl_fast), "gallery_dl_fast", when)
        }
        PostsField::PhotoDownloader => reset_preset(&mut site.photo_downloader, p.map(|p| p.photo_downloader), "photo_downloader", when),
        PostsField::VideoDownloader => reset_preset(&mut site.video_downloader, p.map(|p| p.video_downloader), "video_downloader", when),
        PostsField::DownloadWaitSecs => {
            reset_preset(&mut site.download_wait_secs, p.map(|p| p.download_wait_secs), "download_wait_secs", when)
        }
        PostsField::DownloadJitterSecs => {
            reset_preset(&mut site.download_jitter_secs, p.map(|p| p.download_jitter_secs), "download_jitter_secs", when)
        }
        PostsField::UseTiktokPhotos => {
            reset_preset(&mut site.use_tiktok_photos, p.map(|p| p.use_tiktok_photos), "use_tiktok_photos", when)
        }
        PostsField::AutoDownload => reset_preset(&mut site.auto_download, p.map(|p| p.auto_download), "auto_download", when),
        PostsField::AutoDownloadLimitMb => reset_preset(
            &mut site.auto_download_limit_mb,
            p.map(|p| p.auto_download_limit_mb),
            "auto_download_limit_mb",
            when,
        ),
        PostsField::AutoDownloadSecs => {
            reset_preset(&mut site.auto_download_secs, p.map(|p| p.auto_download_secs), "auto_download_secs", when)
        }
        PostsField::Backfill => reset_preset(&mut site.backfill, p.map(|p| p.backfill), "backfill", when),
        PostsField::OpenM3u8 => reset_preset(&mut site.open_m3u8, p.map(|p| p.open_m3u8), "open_m3u8", when),
        PostsField::AutoDeleteDays => {
            reset_preset(&mut site.auto_delete_days, p.map(|p| p.auto_delete_days), "auto_delete_days", when)
        }
        PostsField::ExePath => describe("exe_path", reset_field(&mut site.exe_path, d.exe_path, when)),
        PostsField::OutputDir => describe("output_dir", reset_field(&mut site.output_dir, d.output_dir, when)),
        PostsField::MarkOnOpen => describe("mark_on_open", reset_field(&mut site.mark_on_open, d.mark_on_open, when)),
        PostsField::Notify => describe("notify", reset_field(&mut site.notify, d.notify, when)),
        PostsField::NotifyDesktop => describe("notify_desktop", reset_field(&mut site.notify_desktop, d.notify_desktop, when)),
        PostsField::NotifyNtfy => describe("notify_ntfy", reset_field(&mut site.notify_ntfy, d.notify_ntfy, when)),
        PostsField::NtfyTopic => describe("ntfy_topic", reset_field(&mut site.ntfy_topic, d.ntfy_topic, when)),
        PostsField::M3u8Args => describe("m3u8_args", reset_field(&mut site.m3u8_args, d.m3u8_args, when)),
        PostsField::PlayerPath => describe("player_path", reset_field(&mut site.player_path, d.player_path, when)),
        PostsField::LogDownloadStdout => {
            describe("log_download_stdout", reset_field(&mut site.log_download_stdout, d.log_download_stdout, when))
        }
        PostsField::LogDownloadStderr => {
            describe("log_download_stderr", reset_field(&mut site.log_download_stderr, d.log_download_stderr, when))
        }
    }
}

/// Applies the posts.json resets in memory; returns log lines.
fn reset_posts(cfg: &mut PostsConfig, resets: &[&Reset]) -> Vec<String> {
    let mut log = Vec::new();
    for r in resets {
        let Key::Posts(field) = r.key else { continue };
        let names: Vec<String> = cfg.sites.iter().map(|s| s.name.trim().to_lowercase()).collect();
        for site in cfg.sites.iter_mut().filter(|s| r.targets(&s.site_key)) {
            if field == PostsField::Name && post_preset_for(site).is_some_and(|p| names.contains(&p.name.to_lowercase())) {
                continue;
            }
            let old_template = site.url_template.clone();
            if let Some(m) = reset_post_site(site, field, &r.when) {
                log.push(format!("posts site '{}' {m}", site.name));
                for (name, from, to) in site.retarget_accounts(&old_template) {
                    log.push(format!("posts site '{}' account '{name}' url reset: {from:?} -> {to:?}", site.name));
                }
            }
        }
    }
    log
}

/// Applies the settings, site and streamer resets in memory; returns log lines.
fn reset_settings(s: &mut Settings, resets: &[&Reset]) -> Vec<String> {
    let mut log = Vec::new();
    for r in resets {
        match r.key {
            Key::Settings(SettingsField::DefaultOutputDir) => {
                let to = settings::default_settings().default_output_dir;
                if let Some(m) = describe("default_output_dir", reset_field(&mut s.default_output_dir, to, &r.when)) {
                    log.push(format!("settings {m}"));
                }
            }
            Key::Live(field) => {
                for site in s.sites.iter_mut().filter(|x| r.targets(&x.site_key)) {
                    let old_template = site.url_template.clone();
                    if let Some(m) = reset_site(site, field, &r.when) {
                        log.push(format!("site '{}' {m}", site.name));
                        for (name, from, to) in crate::policy::retarget_streamers(&mut s.streamers, site, &old_template) {
                            log.push(format!("streamer '{name}' url reset: {from:?} -> {to:?}"));
                        }
                    }
                }
            }
            Key::Streamer(field) => {
                for streamer in &mut s.streamers {
                    if let Some(m) = reset_streamer(streamer, field, &r.when) {
                        log.push(format!("streamer '{}' {m}", streamer.name));
                    }
                }
            }
            _ => {}
        }
    }
    log
}

/// Applies the update.json resets in memory; returns log lines.
fn reset_update(cfg: &mut UpdateConfig, resets: &[&Reset]) -> Vec<String> {
    let d = UpdateConfig::default();
    let mut log = Vec::new();
    for r in resets {
        let Key::Update(field) = r.key else { continue };
        let msg = match field {
            UpdateField::Enabled => describe("enabled", reset_field(&mut cfg.enabled, d.enabled, &r.when)),
            UpdateField::IncludeRc => describe("include_rc", reset_field(&mut cfg.include_rc, d.include_rc, &r.when)),
        };
        if let Some(m) = msg {
            log.push(format!("update.json {m}"));
        }
    }
    log
}

/// Applies the disabled_sites.json resets in memory; returns log lines.
fn reset_disabled(d: &mut DisabledSites, resets: &[&Reset]) -> Vec<String> {
    let mut log = Vec::new();
    for r in resets {
        let Key::Disabled(field) = r.key else { continue };
        let keys: Vec<SiteKey> = match field {
            DisabledField::Live => Preset::NAMED.iter().filter_map(|p| p.site_key()).collect(),
            DisabledField::Posts => PostsPreset::NAMED.iter().filter_map(|p| p.site_key()).collect(),
        };
        for key in keys.into_iter().filter(|k| r.targets(k.slug())) {
            let (mut cur, to, section) = match field {
                DisabledField::Live => (d.live(key), disabled::live_default(key), "livestreams"),
                DisabledField::Posts => (d.posts(key), disabled::posts_default(key), "posts"),
            };
            let Some(m) = describe(key.slug(), reset_field(&mut cur, to, &r.when)) else { continue };
            match field {
                DisabledField::Live => d.set_live(key, cur),
                DisabledField::Posts => d.set_posts(key, cur),
            }
            log.push(format!("disabled_sites.json {section} {m}"));
        }
    }
    log
}

/// Sets `site_key` on Livestreams sites that have none and are named like a built-in site; returns log lines.
fn backfill_live(sites: &mut [Site]) -> Vec<String> {
    let mut log = Vec::new();
    for site in sites.iter_mut().filter(|s| s.site_key.is_empty()) {
        let key = key_for_name(&site.name);
        if !key.is_empty() {
            log.push(format!("site '{}' site_key set: {key}", site.name));
            site.site_key = key;
        }
    }
    log
}

/// Sets `site_key` on Posts sites that have none and are named like a built-in site; returns log lines.
fn backfill_posts(sites: &mut [PostSite]) -> Vec<String> {
    let mut log = Vec::new();
    for site in sites.iter_mut().filter(|s| s.site_key.is_empty()) {
        let key = posts::key_for_name(&site.name);
        if !key.is_empty() {
            log.push(format!("posts site '{}' site_key set: {key}", site.name));
            site.site_key = key;
        }
    }
    log
}

/// Keys every unkeyed site named like a built-in site and saves only if something changed; returns log lines.
fn backfill_site_keys() -> Vec<String> {
    let (mut log, mut ok) = (Vec::new(), true);
    if let Ok(mut s) = settings::try_load() {
        let lines = backfill_live(&mut s.sites);
        if !lines.is_empty() {
            match settings::save(&s) {
                Ok(()) => log.extend(lines),
                Err(e) => failed(&mut log, &mut ok, "sites.json", e),
            }
        }
    }
    if let Some(mut cfg) = posts::read_config_quiet() {
        let lines = backfill_posts(&mut cfg.sites);
        if !lines.is_empty() {
            match posts::write_config_now(&cfg) {
                Ok(()) => log.extend(lines),
                Err(e) => failed(&mut log, &mut ok, "posts.json", e),
            }
        }
    }
    log
}

#[derive(Serialize, Deserialize)]
struct RevFile {
    config_rev: u32,
}

fn rev_path() -> PathBuf {
    settings::config_dir().join("config_rev.json")
}

fn read_rev() -> Option<u32> {
    let text = std::fs::read_to_string(rev_path()).ok()?;
    serde_json::from_str::<RevFile>(&text).ok().map(|f| f.config_rev)
}

fn write_rev(rev: u32) -> std::io::Result<()> {
    std::fs::create_dir_all(settings::config_dir())?;
    let json = serde_json::to_string_pretty(&RevFile { config_rev: rev }).map_err(std::io::Error::other)?;
    std::fs::write(rev_path(), json)
}

static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Returns and clears the log lines left by `run`.
pub fn take_log() -> Vec<String> {
    std::mem::take(&mut *LOG.lock().unwrap())
}

fn failed(log: &mut Vec<String>, ok: &mut bool, what: &str, e: std::io::Error) {
    log.push(format!("config reset: cannot save {what} ({e}); will retry next launch"));
    *ok = false;
}

/// Applies the pending resets and returns their log lines plus whether every write succeeded.
fn apply(pending: &[&Reset]) -> (Vec<String>, bool) {
    let (mut log, mut ok) = (Vec::new(), true);
    if let Ok(mut s) = settings::try_load() {
        let before = s.clone();
        let lines = reset_settings(&mut s, pending);
        let saved = if s != before { settings::save(&s) } else { Ok(()) };
        match saved {
            Ok(()) => log.extend(lines),
            Err(e) => failed(&mut log, &mut ok, "settings", e),
        }
    }
    if let Some(mut cfg) = posts::read_config_quiet() {
        let before = cfg.clone();
        let lines = reset_posts(&mut cfg, pending);
        let saved = if cfg != before { posts::write_config_now(&cfg) } else { Ok(()) };
        match saved {
            Ok(()) => log.extend(lines),
            Err(e) => failed(&mut log, &mut ok, "posts.json", e),
        }
    }
    let mut cfg = update::load_config();
    let before = cfg;
    let lines = reset_update(&mut cfg, pending);
    let saved = if cfg != before { update::save_config(&cfg) } else { Ok(()) };
    match saved {
        Ok(()) => log.extend(lines),
        Err(e) => failed(&mut log, &mut ok, "update.json", e),
    }
    let mut sites = disabled::snapshot();
    let before = sites.clone();
    let lines = reset_disabled(&mut sites, pending);
    let saved = if sites != before { disabled::replace(sites) } else { Ok(()) };
    match saved {
        Ok(()) => log.extend(lines),
        Err(e) => failed(&mut log, &mut ok, "disabled_sites.json", e),
    }
    match prefs::apply_resets(pending) {
        Ok(lines) => log.extend(lines),
        Err(e) => failed(&mut log, &mut ok, "gui.json", e),
    }
    (log, ok)
}

/// Applies resets added since the stored config rev, then stamps the current rev; returns log lines.
fn run_pending() -> Vec<String> {
    let from = match read_rev() {
        Some(rev) => rev,
        None if settings::any_config_exists() => 0,
        None => {
            let _ = write_rev(CONFIG_REV);
            return Vec::new();
        }
    };
    if from >= CONFIG_REV {
        return Vec::new();
    }
    let pending: Vec<&Reset> = RESETS.iter().filter(|r| r.rev > from && r.rev <= CONFIG_REV).collect();
    let (mut log, mut ok) = apply(&pending);
    if ok {
        if let Err(e) = write_rev(CONFIG_REV) {
            failed(&mut log, &mut ok, "config_rev.json", e);
        }
    }
    log
}

/// Keys built-in sites at every launch, then applies the pending resets; call once at startup.
pub fn run() {
    let mut log = backfill_site_keys();
    log.extend(run_pending());
    LOG.lock().unwrap().extend(log);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site(name: &str) -> Site {
        let mut s = new_site(Preset::Blank).into_site(1);
        s.name = name.into();
        s.site_key = key_for_name(name);
        s
    }

    fn settings_with(sites: Vec<Site>) -> Settings {
        Settings { next_id: 10, default_output_dir: "x".into(), max_recordings: None, notifications: Default::default(), web: Default::default(), startup_delay: Default::default(), players: Default::default(), log_new: false, sites, streamers: Vec::new() }
    }

    #[test]
    fn table_revs_are_within_current_rev() {
        assert!(RESETS.iter().all(|r| r.rev > 1 && r.rev <= CONFIG_REV));
    }

    #[test]
    fn site_filter_is_only_used_on_site_fields() {
        assert!(RESETS.iter().all(|r| r.site.is_none() || matches!(r.key, Key::Live(_) | Key::Posts(_) | Key::Disabled(_))));
    }

    #[test]
    fn always_changes_value_and_skips_when_equal() {
        let mut v = Some(30u64);
        assert!(reset_field(&mut v, None, &When::Always).is_some());
        assert_eq!(v, None);
        assert!(reset_field(&mut v, None, &When::Always).is_none());
    }

    #[test]
    fn if_equals_only_matches_old_value() {
        let mut v = Some(30u64);
        assert!(reset_field(&mut v, None, &When::IfEquals(Val::Num(45))).is_none());
        assert_eq!(v, Some(30));
        assert!(reset_field(&mut v, None, &When::IfEquals(Val::Num(30))).is_some());
        assert_eq!(v, None);
    }

    #[test]
    fn unset_matches_blank_fields() {
        let mut v: Option<u64> = None;
        assert!(reset_field(&mut v, Some(5), &When::IfEquals(Val::Unset)).is_some());
        assert_eq!(v, Some(5));
    }

    #[test]
    fn preset_reset_reapplies_preset_and_skips_custom_sites() {
        let mut twitch = site("Twitch");
        twitch.checker_args = "custom".into();
        let mut mine = site("Mine");
        mine.checker_args = "custom".into();
        let mut s = settings_with(vec![twitch, mine]);
        let r = Reset::always(2, Key::Live(LiveField::CheckerArgs));
        let log = reset_settings(&mut s, &[&r]);
        assert_eq!(s.sites[0].checker_args, new_site(Preset::Twitch).checker_args);
        assert_eq!(s.sites[1].checker_args, "custom");
        assert_eq!(log.len(), 1);
    }

    #[test]
    fn site_fields_reset_to_fallback_for_every_site() {
        let mut a = site("A");
        a.exe_path = "a-exe".into();
        let mut b = site("B");
        b.exe_path = "b-exe".into();
        let mut s = settings_with(vec![a, b]);
        let r = Reset::if_equals(2, Key::Live(LiveField::ExePath), Val::Text("a-exe"));
        reset_settings(&mut s, &[&r]);
        assert_eq!(s.sites[0].exe_path, "");
        assert_eq!(s.sites[1].exe_path, "b-exe");
    }

    #[test]
    fn live_site_filter_only_touches_the_keyed_site_even_when_renamed() {
        let mut twitch = site("Twitch");
        twitch.exe_path = "x".into();
        let mut renamed = site("My Twitch");
        renamed.site_key = SiteKey::Twitch.slug().into();
        renamed.exe_path = "x".into();
        let mut kick = site("Kick");
        kick.exe_path = "x".into();
        let mut custom = site("Twitch clone");
        custom.exe_path = "x".into();
        let mut s = settings_with(vec![twitch, renamed, kick, custom]);
        let r = Reset::always(2, Key::Live(LiveField::ExePath)).site(SiteKey::Twitch);
        let log = reset_settings(&mut s, &[&r]);
        let paths: Vec<_> = s.sites.iter().map(|x| x.exe_path.as_str()).collect();
        assert_eq!(paths, vec!["", "", "x", "x"]);
        assert_eq!(log.len(), 2);
    }

    fn post_site(name: &str) -> PostSite {
        PostSite { name: name.into(), site_key: posts::key_for_name(name), ..Default::default() }
    }

    #[test]
    fn tiktok_photos_reset_enables_only_the_tiktok_site() {
        let mut cfg = PostsConfig { sites: vec![post_site("TikTok"), post_site("Twitter/X"), post_site("Mine")] };
        let r = Reset::if_equals(2, Key::Posts(PostsField::UseTiktokPhotos), Val::Flag(false)).site(SiteKey::Tiktok);
        let log = reset_posts(&mut cfg, &[&r]);
        assert!(cfg.sites[0].use_tiktok_photos);
        assert!(!cfg.sites[1].use_tiktok_photos && !cfg.sites[2].use_tiktok_photos);
        assert_eq!(log.len(), 1);
        assert!(log[0].contains("posts site 'TikTok' use_tiktok_photos reset"));
    }

    #[test]
    fn rev_19_sets_the_tiktok_arguments_and_keeps_the_device_id() {
        let mut tiktok = post_site("TikTok");
        tiktok.site_key = SiteKey::Tiktok.slug().into();
        tiktok.checker_args = "--old {url}".into();
        tiktok.download_args = "--old {url}".into();
        tiktok.device_id = "7300000000000000123".into();
        let mut mine = post_site("Mine");
        mine.checker_args = "--mine {url}".into();
        let mut cfg = PostsConfig { sites: vec![tiktok, mine] };
        let rev19: Vec<&Reset> = RESETS.iter().filter(|r| r.rev == 19).collect();
        assert_eq!(rev19.len(), 2);
        reset_posts(&mut cfg, &rev19);
        let want = posts::PostSite::from_preset(posts::Preset::Tiktok);
        assert_eq!(cfg.sites[0].checker_args, want.checker_args);
        assert_eq!(cfg.sites[0].download_args, want.download_args);
        assert!(want.checker_args.contains("jjtiktokfeed:{secUid}") && want.checker_args.contains("{yt_dlp_dir}/yt-dlp-custom") && want.checker_args.contains("{deviceID}"));
        assert_eq!(cfg.sites[0].device_id, "7300000000000000123");
        assert_eq!(cfg.sites[1].checker_args, "--mine {url}");
    }

    #[test]
    fn rev_20_sets_the_tiktok_checker_arguments_only() {
        let mut tiktok = post_site("TikTok");
        tiktok.site_key = SiteKey::Tiktok.slug().into();
        tiktok.checker_args = "--old --old-plugin".into();
        tiktok.download_args = "--keep {url}".into();
        let mut cfg = PostsConfig { sites: vec![tiktok] };
        let rev20: Vec<&Reset> = RESETS.iter().filter(|r| r.rev == 20).collect();
        assert_eq!(rev20.len(), 1);
        reset_posts(&mut cfg, &rev20);
        let want = posts::PostSite::from_preset(posts::Preset::Tiktok);
        assert_eq!(cfg.sites[0].checker_args, want.checker_args);
        assert_eq!(cfg.sites[0].download_args, "--keep {url}");
    }

    #[test]
    fn rev_21_sets_the_youtube_live_interval_only() {
        let mut yt = site("My YT");
        yt.site_key = SiteKey::Youtube.slug().into();
        yt.check_every_live = Some(60);
        let mut mine = site("Mine");
        mine.check_every_live = Some(60);
        let mut s = settings_with(vec![yt, mine]);
        let rs: Vec<&Reset> = RESETS.iter().filter(|r| r.rev == 21).collect();
        assert_eq!(rs.len(), 1);
        reset_settings(&mut s, &rs);
        assert_eq!((s.sites[0].check_every_live, s.sites[1].check_every_live), (Some(900), Some(60)));
    }

    #[test]
    fn rev_22_sets_the_tiktok_live_arguments_only() {
        let mut tt = site("My TikTok");
        tt.site_key = SiteKey::Tiktok.slug().into();
        tt.checker_args = "--old {urls}".into();
        tt.recorder_args = "--old {url}".into();
        let mut mine = site("Mine");
        mine.checker_args = "--mine {urls}".into();
        let mut s = settings_with(vec![tt, mine]);
        let rs: Vec<&Reset> = RESETS.iter().filter(|r| r.rev == 22).collect();
        assert_eq!(rs.len(), 2);
        reset_settings(&mut s, &rs);
        let want = new_site(Preset::Tiktok);
        assert_eq!((s.sites[0].checker_args.as_str(), s.sites[0].recorder_args.as_str()), (want.checker_args.as_str(), want.recorder_args.as_str()));
        assert!(want.checker_args.contains("{yt_dlp_dir}/yt-dlp-custom") && want.recorder_args.contains("{yt_dlp_dir}/yt-dlp-custom"));
        assert_eq!(s.sites[1].checker_args, "--mine {urls}");
    }

    #[test]
    fn rev_24_sets_the_tiktok_posts_auto_download_limits_only() {
        let mut cfg = PostsConfig { sites: vec![post_site("TikTok"), post_site("Twitter/X")] };
        for site in &mut cfg.sites {
            (site.auto_download_limit_mb, site.auto_download_secs) = (Some(15), Some(30));
        }
        let rs: Vec<&Reset> = RESETS.iter().filter(|r| r.rev == 24).collect();
        assert_eq!(rs.len(), 2);
        reset_posts(&mut cfg, &rs);
        assert_eq!((cfg.sites[0].auto_download_limit_mb, cfg.sites[0].auto_download_secs), (Some(30), Some(120)));
        assert_eq!((cfg.sites[1].auto_download_limit_mb, cfg.sites[1].auto_download_secs), (Some(15), Some(30)));
    }

    #[test]
    fn rev_28_only_replaces_the_old_auto_download_limits() {
        let names = ["Youtube Shorts", "Twitter/X", "Youtube Videos", "Mine"];
        let mut cfg = PostsConfig { sites: names.into_iter().map(post_site).collect() };
        for site in &mut cfg.sites {
            (site.auto_download_limit_mb, site.auto_download_secs) = (Some(15), Some(30));
        }
        (cfg.sites[1].auto_download_limit_mb, cfg.sites[1].auto_download_secs) = (Some(50), None);
        let rs: Vec<&Reset> = RESETS.iter().filter(|r| r.rev == 28).collect();
        reset_posts(&mut cfg, &rs);
        let got: Vec<_> = cfg.sites.iter().map(|s| (s.auto_download_limit_mb, s.auto_download_secs)).collect();
        assert_eq!(got, [(Some(30), Some(120)), (Some(50), None), (Some(15), Some(30)), (Some(15), Some(30))]);
    }

    #[test]
    fn rev_25_sets_the_youtube_shorts_download_arguments_only() {
        let mut shorts = post_site(posts::Preset::YoutubeShorts.label());
        shorts.download_args = "--old {url}".into();
        let mut videos = post_site(posts::Preset::YoutubeVideos.label());
        videos.download_args = "--old {url}".into();
        let mut cfg = PostsConfig { sites: vec![shorts, videos] };
        let rs: Vec<&Reset> = RESETS.iter().filter(|r| r.rev == 25).collect();
        assert_eq!(rs.len(), 1);
        reset_posts(&mut cfg, &rs);
        let want = posts::PostSite::from_preset(posts::Preset::YoutubeShorts);
        assert_eq!(cfg.sites[0].download_args, want.download_args);
        assert!(want.download_args.contains("vcodec:h264") && want.download_args.contains("--merge-output-format mp4"));
        assert_eq!(cfg.sites[1].download_args, "--old {url}");
        assert!(!posts::PostSite::from_preset(posts::Preset::YoutubeVideos).download_args.contains("vcodec:h264"));
    }

    #[test]
    fn tiktok_photos_reset_finds_a_renamed_tiktok_site() {
        let mut renamed = post_site("My TikTok");
        renamed.site_key = SiteKey::Tiktok.slug().into();
        let mut cfg = PostsConfig { sites: vec![renamed] };
        let r = Reset::if_equals(2, Key::Posts(PostsField::UseTiktokPhotos), Val::Flag(false)).site(SiteKey::Tiktok);
        reset_posts(&mut cfg, &[&r]);
        assert!(cfg.sites[0].use_tiktok_photos);
    }

    #[test]
    fn tiktok_photos_reset_is_skipped_when_already_on() {
        let mut site = post_site("TikTok");
        site.use_tiktok_photos = true;
        let mut cfg = PostsConfig { sites: vec![site] };
        let r = Reset::always(2, Key::Posts(PostsField::UseTiktokPhotos)).site(SiteKey::Tiktok);
        assert!(reset_posts(&mut cfg, &[&r]).is_empty());
    }

    #[test]
    fn post_lister_and_exe_resets_only_touch_the_twitter_x_site() {
        let mut x = post_site("Twitter/X");
        x.exe_path = "e".into();
        let mut tiktok = post_site("TikTok");
        tiktok.exe_path = "e".into();
        let mut mine = post_site("Mine");
        mine.exe_path = "e".into();
        let mut cfg = PostsConfig { sites: vec![x, tiktok, mine] };
        let r1 = Reset::always(3, Key::Posts(PostsField::PostLister)).site(SiteKey::TwitterX);
        let r2 = Reset::always(3, Key::Posts(PostsField::ExePath)).site(SiteKey::TwitterX);
        let log = reset_posts(&mut cfg, &[&r1, &r2]);
        assert_eq!((cfg.sites[0].post_lister, cfg.sites[0].exe_path.as_str()), (posts::PostLister::GalleryDl, ""));
        assert_eq!((cfg.sites[1].post_lister, cfg.sites[1].exe_path.as_str()), (posts::PostLister::Off, "e"));
        assert_eq!((cfg.sites[2].post_lister, cfg.sites[2].exe_path.as_str()), (posts::PostLister::Off, "e"));
        assert_eq!(log.len(), 2);
    }

    #[test]
    fn x_args_resets_restore_template_args_only_on_the_twitter_x_site() {
        let tpl = PostSite::from_preset(PostsPreset::TwitterX);
        let mut x = post_site("Twitter/X");
        x.checker_args = "custom".into();
        x.download_args = "custom".into();
        let mut tiktok = post_site("TikTok");
        tiktok.checker_args = "custom".into();
        tiktok.download_args = "custom".into();
        let mut cfg = PostsConfig { sites: vec![x, tiktok] };
        let r1 = Reset::always(4, Key::Posts(PostsField::CheckerArgs)).site(SiteKey::TwitterX);
        let r2 = Reset::always(4, Key::Posts(PostsField::DownloadArgs)).site(SiteKey::TwitterX);
        let log = reset_posts(&mut cfg, &[&r1, &r2]);
        assert_eq!((&cfg.sites[0].checker_args, &cfg.sites[0].download_args), (&tpl.checker_args, &tpl.download_args));
        assert_eq!((cfg.sites[1].checker_args.as_str(), cfg.sites[1].download_args.as_str()), ("custom", "custom"));
        assert_eq!(log.len(), 2);
    }

    #[test]
    fn gallery_dl_args_reset_restores_the_template_only_on_the_twitter_x_site() {
        let tpl = PostSite::from_preset(PostsPreset::TwitterX);
        let mut x = post_site("Twitter/X");
        x.gallery_dl_args = "-j --range 1-5 {url}".into();
        let mut tiktok = post_site("TikTok");
        tiktok.gallery_dl_args = "custom".into();
        let mut cfg = PostsConfig { sites: vec![x, tiktok] };
        let r = Reset::always(5, Key::Posts(PostsField::GalleryDlArgs)).site(SiteKey::TwitterX);
        let log = reset_posts(&mut cfg, &[&r]);
        assert_eq!(cfg.sites[0].gallery_dl_args, tpl.gallery_dl_args);
        assert!(tpl.gallery_dl_args.contains("--dump-json") && tpl.gallery_dl_args.contains("--post-range 1-3"));
        assert!(tpl.gallery_dl_args.ends_with("{url}/tweets"));
        assert_eq!(cfg.sites[1].gallery_dl_args, "custom");
        assert_eq!(log.len(), 1);
    }

    #[test]
    fn instagram_gallery_dl_resets_restore_the_template_without_reels() {
        let tpl = PostSite::from_preset(PostsPreset::Instagram);
        let mut ig = post_site("Instagram Posts");
        ig.gallery_dl_args = "--option include=posts,reels {url}".into();
        ig.gallery_dl_fast_args = "--option include=posts,reels {url}".into();
        let mut cfg = PostsConfig { sites: vec![ig] };
        let r1 = Reset::always(6, Key::Posts(PostsField::GalleryDlArgs)).site(SiteKey::Instagram);
        let r2 = Reset::always(6, Key::Posts(PostsField::GalleryDlFastArgs)).site(SiteKey::Instagram);
        let log = reset_posts(&mut cfg, &[&r1, &r2]);
        assert_eq!((&cfg.sites[0].gallery_dl_args, &cfg.sites[0].gallery_dl_fast_args), (&tpl.gallery_dl_args, &tpl.gallery_dl_fast_args));
        assert!(!tpl.gallery_dl_args.contains("reels") && !tpl.gallery_dl_fast_args.contains("reels"));
        assert_eq!(log.len(), 2);
    }

    #[test]
    fn rev_10_sets_downloaders_and_waits_on_the_three_gallery_dl_sites_only() {
        let (ig_tpl, x_tpl) = (PostSite::from_preset(PostsPreset::Instagram), PostSite::from_preset(PostsPreset::TwitterX));
        let mut ig = post_site("Instagram Posts");
        ig.video_downloader = posts::VideoDownloader::GalleryDl;
        ig.download_wait_secs = 1;
        ig.gallery_dl_args = "--post-range 1-5 {url}".into();
        let mut x = post_site("Twitter/X");
        x.photo_downloader = posts::PhotoDownloader::GalleryDl;
        let mut tiktok = post_site("TikTok");
        tiktok.download_wait_secs = 7;
        let mut cfg = PostsConfig { sites: vec![ig, x, tiktok] };
        let rs: Vec<&Reset> = RESETS.iter().filter(|r| r.rev == 10).collect();
        let log = reset_posts(&mut cfg, &rs);
        assert_eq!((cfg.sites[0].video_downloader, cfg.sites[0].download_wait_secs), (ig_tpl.video_downloader, ig_tpl.download_wait_secs));
        assert!(cfg.sites[0].gallery_dl_args.contains("--post-range 1-12"));
        assert_eq!((cfg.sites[1].photo_downloader, cfg.sites[1].video_downloader), (x_tpl.photo_downloader, x_tpl.video_downloader));
        assert_eq!(cfg.sites[2].download_wait_secs, 7);
        assert!(!log.is_empty());
    }

    #[test]
    fn url_template_reset_rewrites_accounts_built_from_the_old_template() {
        let mut shorts = post_site("Youtube Shorts");
        shorts.url_template = "https://www.youtube.com/@{username}/shorts".into();
        let mut a = shorts.account_from_input("ash").unwrap();
        let mut b = shorts.account_from_input("pasted").unwrap();
        a.url = "https://www.youtube.com/@ash/shorts".into();
        b.url = "https://www.youtube.com/@pasted/videos".into();
        shorts.accounts = vec![a, b];
        let mut cfg = PostsConfig { sites: vec![shorts] };
        let r = Reset::always(14, Key::Posts(PostsField::UrlTemplate)).site(SiteKey::YoutubeShorts);
        let log = reset_posts(&mut cfg, &[&r]);
        assert_eq!(cfg.sites[0].accounts[0].url, "https://www.youtube.com/@ash");
        assert_eq!(cfg.sites[0].accounts[1].url, "https://www.youtube.com/@pasted/videos");
        assert_eq!(log.len(), 2);
    }

    #[test]
    fn rev_16_turns_instagram_fast_check_off_sets_its_check_intervals_and_renames_it() {
        let tpl = PostSite::from_preset(PostsPreset::Instagram);
        let mut ig = post_site("Instagram Posts");
        ig.gallery_dl_fast = true;
        let mut tiktok = post_site("TikTok");
        tiktok.gallery_dl_fast = true;
        let mut cfg = PostsConfig { sites: vec![ig, tiktok] };
        let rs: Vec<&Reset> = RESETS.iter().filter(|r| r.rev == 16).collect();
        let log = reset_posts(&mut cfg, &rs);
        assert!(!cfg.sites[0].gallery_dl_fast && cfg.sites[1].gallery_dl_fast);
        assert_eq!(cfg.sites[0].check_every, tpl.check_every);
        assert_eq!(cfg.sites[1].check_every, CheckEvery::default());
        assert_eq!((cfg.sites[0].name.as_str(), cfg.sites[1].name.as_str()), ("Instagram Posts", "TikTok"));
        assert_eq!(log.len(), 3);
    }

    #[test]
    fn name_reset_skips_a_site_whose_template_name_is_already_used() {
        let mut ig = post_site("Instagram Posts");
        ig.name = "Insta".into();
        let other = post_site("Instagram Posts");
        let mut cfg = PostsConfig { sites: vec![ig, other] };
        let r = Reset::always(16, Key::Posts(PostsField::Name)).site(SiteKey::Instagram);
        let log = reset_posts(&mut cfg, &[&r]);
        assert_eq!(cfg.sites[0].name, "Insta");
        assert!(log.is_empty());
    }

    #[test]
    fn gallery_dl_args_reset_moves_old_profile_placeholders_to_url() {
        let mut ig = post_site("Instagram Posts");
        ig.gallery_dl_args = "--post-range 1-5 {profile}".into();
        ig.gallery_dl_fast_args = "--post-range 1-1 {profile}".into();
        let mut cfg = PostsConfig { sites: vec![ig] };
        let rs = [
            Reset::always(7, Key::Posts(PostsField::GalleryDlArgs)).site(SiteKey::Instagram),
            Reset::always(7, Key::Posts(PostsField::GalleryDlFastArgs)).site(SiteKey::Instagram),
        ];
        reset_posts(&mut cfg, &[&rs[0], &rs[1]]);
        assert!(!cfg.sites[0].gallery_dl_args.contains("{profile}") && cfg.sites[0].gallery_dl_args.contains("{url}"));
        assert!(!cfg.sites[0].gallery_dl_fast_args.contains("{profile}") && cfg.sites[0].gallery_dl_fast_args.contains("{url}"));
    }

    #[test]
    fn live_gallery_dl_args_reset_restores_the_template_only_on_the_twitter_x_site() {
        let mut x = site("My X");
        x.site_key = SiteKey::TwitterX.slug().into();
        x.gallery_dl_args = "--dump-json {url}".into();
        let mut mine = site("Mine");
        mine.gallery_dl_args = "custom".into();
        let mut s = settings_with(vec![x, mine]);
        let r = Reset::always(7, Key::Live(LiveField::GalleryDlArgs)).site(SiteKey::TwitterX);
        let log = reset_settings(&mut s, &[&r]);
        assert_eq!(s.sites[0].gallery_dl_args, new_site(Preset::TwitterX).gallery_dl_args);
        assert!(s.sites[0].gallery_dl_args.ends_with("{url}/tweets"));
        assert_eq!(s.sites[1].gallery_dl_args, "custom");
        assert_eq!(log.len(), 1);
    }

    #[test]
    fn rev_18_turns_quick_check_on_everywhere_and_sets_the_x_live_interval() {
        let mut x = site("My X");
        x.site_key = SiteKey::TwitterX.slug().into();
        x.quick_check = false;
        let mut mine = site("Mine");
        mine.quick_check = false;
        mine.quick_check_secs = Some(10);
        let mut s = settings_with(vec![x, mine]);
        let rs: Vec<&Reset> = RESETS.iter().filter(|r| r.rev == 18).collect();
        let log = reset_settings(&mut s, &rs);
        assert!(s.sites.iter().all(|x| x.quick_check));
        assert_eq!((s.sites[0].check_every_live, s.sites[1].check_every_live), (Some(900), None));
        assert_eq!((s.sites[0].quick_check_secs, s.sites[1].quick_check_secs), (None, Some(10)));
        assert_eq!(log.len(), 3);
    }

    #[test]
    fn x_resets_are_skipped_when_already_applied() {
        let x = PostSite::from_preset(PostsPreset::TwitterX);
        let mut cfg = PostsConfig { sites: vec![x] };
        let r1 = Reset::always(3, Key::Posts(PostsField::PostLister)).site(SiteKey::TwitterX);
        let r2 = Reset::always(3, Key::Posts(PostsField::ExePath)).site(SiteKey::TwitterX);
        assert!(reset_posts(&mut cfg, &[&r1, &r2]).is_empty());
    }

    #[test]
    fn posts_default_fields_reset_for_every_site() {
        let mut a = post_site("A");
        a.notify = false;
        a.exe_path = "e".into();
        let mut cfg = PostsConfig { sites: vec![a] };
        let r1 = Reset::always(2, Key::Posts(PostsField::Notify));
        let r2 = Reset::if_equals(2, Key::Posts(PostsField::ExePath), Val::Text("e"));
        reset_posts(&mut cfg, &[&r1, &r2]);
        assert!(cfg.sites[0].notify);
        assert_eq!(cfg.sites[0].exe_path, "");
    }

    #[test]
    fn update_config_resets_to_default() {
        let mut cfg = UpdateConfig { enabled: false, include_rc: true };
        let r = Reset::always(2, Key::Update(UpdateField::Enabled));
        reset_update(&mut cfg, &[&r]);
        assert!(cfg.enabled && cfg.include_rc);
    }

    #[test]
    fn backfill_keys_live_sites_by_name_and_leaves_the_rest() {
        let mut named = site("x");
        named.name = " twitch ".into();
        named.site_key = String::new();
        let mut custom = site("x");
        custom.name = "Mine".into();
        custom.site_key = String::new();
        let mut keyed = site("x");
        keyed.name = "Renamed".into();
        keyed.site_key = "kick".into();
        let mut sites = vec![named, custom, keyed];
        let log = backfill_live(&mut sites);
        let keys: Vec<_> = sites.iter().map(|s| s.site_key.as_str()).collect();
        assert_eq!(keys, vec!["twitch", "", "kick"]);
        assert_eq!(log.len(), 1);
        assert!(backfill_live(&mut sites).is_empty());
    }

    #[test]
    fn backfill_keys_posts_sites_by_name_and_leaves_the_rest() {
        let mut sites = vec![
            PostSite { name: "twitter/x".into(), ..Default::default() },
            PostSite { name: "Mine".into(), ..Default::default() },
            PostSite { name: "Renamed".into(), site_key: "tiktok".into(), ..Default::default() },
        ];
        let log = backfill_posts(&mut sites);
        let keys: Vec<_> = sites.iter().map(|s| s.site_key.as_str()).collect();
        assert_eq!(keys, vec!["twitter_x", "", "tiktok"]);
        assert_eq!(log.len(), 1);
        assert!(backfill_posts(&mut sites).is_empty());
    }

    #[test]
    fn live_and_posts_templates_map_to_their_keys_and_back() {
        for p in Preset::NAMED {
            assert_eq!(Preset::from_key(p.site_key().unwrap()), p);
        }
        for p in PostsPreset::NAMED {
            assert_eq!(PostsPreset::from_key(p.site_key().unwrap()), p);
            assert_eq!(PostSite::from_preset(p).key(), p.site_key());
        }
    }

    #[test]
    fn disabled_reset_switches_only_the_named_site_back_to_its_default() {
        let mut d = DisabledSites::default();
        d.set_live(SiteKey::Chaturbate, true);
        d.set_live(SiteKey::Kick, true);
        let r = Reset::always(2, Key::Disabled(DisabledField::Live)).site(SiteKey::Chaturbate);
        let log = reset_disabled(&mut d, &[&r]);
        assert!(!d.live(SiteKey::Chaturbate));
        assert!(d.live(SiteKey::Kick));
        assert_eq!(log.len(), 1);
    }

    #[test]
    fn disabled_reset_leaves_a_site_alone_when_it_already_holds_its_default() {
        let mut d = DisabledSites::default();
        let r = Reset::always(2, Key::Disabled(DisabledField::Posts)).site(SiteKey::Instagram);
        assert!(reset_disabled(&mut d, &[&r]).is_empty());
        assert!(d.posts(SiteKey::Instagram));
    }
}
