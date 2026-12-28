//! Applies table entries to settings held in memory. Loading and saving are the runner's job.

use crate::api::{FolderLayout, Settings, Site, SiteKey, Streamer, StreamerOptions};
use crate::disabled::{self, DisabledSites};
use crate::policy::update::UpdateConfig;
use crate::posts::{self, PostSite, PostsConfig, Preset as PostsPreset};
use crate::reset_rules::*;
use crate::settings;
use crate::sites::{new_site, Preset};
use std::fmt::Debug;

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
        LiveField::GalleryDlArgs => reset_preset(&mut site.tools.gallery_dl_args, p.map(|p| p.tools.gallery_dl_args), "gallery_dl_args", when),
        LiveField::CheckEveryLive => {
            reset_preset(&mut site.tools.check_every_live, p.map(|p| p.tools.check_every_live), "check_every_live", when)
        }
        LiveField::QuickCheck => describe("quick_check", reset_field(&mut site.checking.quick_check, true, when)),
        LiveField::UrlTemplate => reset_preset(&mut site.url_template, p.map(|p| p.url_template), "url_template", when),
        LiveField::Color => reset_preset(&mut site.color, p.map(|p| p.color), "color", when),
        LiveField::FlashErrors => reset_preset(&mut site.warnings.flash_errors, p.map(|p| p.warnings.flash_errors), "flash_errors", when),
        LiveField::WarnStalled => reset_preset(&mut site.warnings.warn_stalled, p.map(|p| p.warnings.warn_stalled), "warn_stalled", when),
        LiveField::FlashStalled => reset_preset(&mut site.warnings.flash_stalled, p.map(|p| p.warnings.flash_stalled), "flash_stalled", when),
        LiveField::OutputDir => describe("output_dir", reset_field(&mut site.recording.output_dir, String::new(), when)),
        LiveField::FolderLayout => {
            describe("folder_layout", reset_field(&mut site.recording.folder_layout, FolderLayout::default(), when))
        }
        LiveField::LogCheckerStdout => describe("log_checker_stdout", reset_field(&mut site.checking.log_checker_stdout, false, when)),
        LiveField::LogCheckerStderr => describe("log_checker_stderr", reset_field(&mut site.checking.log_checker_stderr, false, when)),
        LiveField::EndAfterMinutes => describe("end_after_minutes", reset_field(&mut site.checking.end_after_minutes, None, when)),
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
pub(super) fn reset_posts(cfg: &mut PostsConfig, resets: &[&Reset]) -> Vec<String> {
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
pub(super) fn reset_settings(s: &mut Settings, resets: &[&Reset]) -> Vec<String> {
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
pub(super) fn reset_update(cfg: &mut UpdateConfig, resets: &[&Reset]) -> Vec<String> {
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
pub(super) fn reset_disabled(d: &mut DisabledSites, resets: &[&Reset]) -> Vec<String> {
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
