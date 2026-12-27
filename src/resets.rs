//! One-time resets of stored settings, applied on the first launch after a release that adds them.

use crate::api::{FolderLayout, Settings, Site, SiteKey, Streamer, StreamerOptions};
use crate::disabled::{self, DisabledSites};
use crate::prefs;
use crate::posts::{self, PostSite, PostsConfig, Preset as PostsPreset};
use crate::policy::update::{self, UpdateConfig};
use crate::sites::{key_for_name, new_site, Preset};
use crate::settings;
pub use crate::reset_rules::*;
mod backfill;
use backfill::backfill_site_keys;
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

fn describe(field: &str, change: Option<String>) -> Option<String> {
    change.map(|c| format!("{field} reset: {c}"))
}

/// Like `reset_field` with the template value as target; sites without a template are skipped.
fn reset_preset<T: Resettable + PartialEq + Debug>(cur: &mut T, to: Option<T>, field: &str, when: &When) -> Option<String> {
    to.and_then(|v| describe(field, reset_field(cur, v, when)))
}

/// The Livestreams template the site's key belongs to, if any.
fn preset_for(site: &Site) -> Option<Site> {
    let preset = Preset::from_key(site.key()?);
    (!matches!(preset, Preset::Blank)).then(|| new_site(preset))
}

fn reset_site(site: &mut Site, field: LiveField, when: &When) -> Option<String> {
    let p = preset_for(site);
    match field {
        LiveField::ExePath => describe("exe_path", reset_field(&mut site.tools.exe_path, String::new(), when)),
        LiveField::CheckerArgs => reset_preset(&mut site.tools.checker_args, p.map(|p| p.tools.checker_args), "checker_args", when),
        LiveField::RecorderArgs => {
            reset_preset(&mut site.tools.recorder_args, p.map(|p| p.tools.recorder_args), "recorder_args", when)
        }
        LiveField::GalleryDlArgs => reset_preset(&mut site.gallery_dl_args, p.map(|p| p.gallery_dl_args), "gallery_dl_args", when),
        LiveField::CheckEveryLive => {
            reset_preset(&mut site.tools.check_every_live, p.map(|p| p.tools.check_every_live), "check_every_live", when)
        }
        LiveField::QuickCheck => describe("quick_check", reset_field(&mut site.quick_check, true, when)),
        LiveField::UrlTemplate => reset_preset(&mut site.url_template, p.map(|p| p.url_template), "url_template", when),
        LiveField::Color => reset_preset(&mut site.color, p.map(|p| p.color), "color", when),
        LiveField::FlashErrors => reset_preset(&mut site.warnings.flash_errors, p.map(|p| p.warnings.flash_errors), "flash_errors", when),
        LiveField::WarnStalled => reset_preset(&mut site.warnings.warn_stalled, p.map(|p| p.warnings.warn_stalled), "warn_stalled", when),
        LiveField::FlashStalled => reset_preset(&mut site.warnings.flash_stalled, p.map(|p| p.warnings.flash_stalled), "flash_stalled", when),
        LiveField::OutputDir => describe("output_dir", reset_field(&mut site.output_dir, String::new(), when)),
        LiveField::FolderLayout => {
            describe("folder_layout", reset_field(&mut site.folder_layout, FolderLayout::default(), when))
        }
        LiveField::LogCheckerStdout => describe("log_checker_stdout", reset_field(&mut site.log_checker_stdout, false, when)),
        LiveField::LogCheckerStderr => describe("log_checker_stderr", reset_field(&mut site.log_checker_stderr, false, when)),
        LiveField::EndAfterMinutes => describe("end_after_minutes", reset_field(&mut site.end_after_minutes, None, when)),
        LiveField::FileExistsGraceSecs => {
            describe("file_exists_grace_secs", reset_field(&mut site.health.file_exists_grace_secs, None, when))
        }
        LiveField::GrowthGraceSecs => describe("growth_grace_secs", reset_field(&mut site.health.growth_grace_secs, None, when)),
        LiveField::StallWindowSecs => describe("stall_window_secs", reset_field(&mut site.health.stall_window_secs, None, when)),
        LiveField::FileCheckIntervalSecs => {
            describe("file_check_interval_secs", reset_field(&mut site.health.file_check_interval_secs, None, when))
        }
        LiveField::WarningClearMinutes => {
            describe("warning_clear_minutes", reset_field(&mut site.warnings.warning_clear_minutes, None, when))
        }
        LiveField::RestartThreshold => describe("restart_threshold", reset_field(&mut site.health.restart_threshold, None, when)),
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
                        for (name, from, to) in crate::sites::retarget_streamers(&mut s.streamers, site, &old_template) {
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
mod tests;
