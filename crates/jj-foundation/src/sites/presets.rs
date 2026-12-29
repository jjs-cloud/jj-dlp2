//! Presets for new sites; only site-specific fields are pre-filled, the rest fall back at run time.

use crate::api::{CheckEvery, CheckPriority, FolderLayout, Site, SiteAlerts, SiteHealth, SiteKey, SiteChecking, SitePlayers, SiteRecording, SiteSplit, SiteTools, SiteWarnings, StreamChecker};

/// Colour given to new blank sites.
pub const DEFAULT_SITE_COLOR: &str = "#7AA2F7";

/// ffmpeg error phrases every new site starts with.
const DEFAULT_ERROR_PATTERNS: &str = "timestamp discontinuity|Packet corrupt";

/// Ad-break phrases the Twitch preset starts with.
const TWITCH_INTERRUPT_PATTERNS: &str =
    "EXT-X-DISCONTINUITY|amazon|twitch-ad|/ad/|admanifest|/ads/|EXT-X-TWITCH-AD|twitch-stitched-ad";

/// gallery-dl arguments of the Twitter/X preset: the newest 3 posts of the profile's `/tweets`, with live cards kept as items.
const TWITTER_X_GALLERY_DL_ARGS: &str = "--verbose --cookies-from-browser firefox -o cards=ytdl --dump-json --post-range 1-3 {url}/tweets";

/// Seconds between checks of a live streamer on the Twitter/X and YouTube presets.
const LIVE_CHECK_SECS: u64 = 900;

/// Starting point for a new site.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    Twitch,
    Tiktok,
    Chaturbate,
    Kick,
    Youtube,
    TwitterX,
    Blank,
}

impl Preset {
    /// Every named preset, in dropdown order.
    pub const NAMED: [Preset; 6] = [Preset::Twitch, Preset::Tiktok, Preset::Chaturbate, Preset::Kick, Preset::Youtube, Preset::TwitterX];

    /// The key stored on sites made from this preset; `None` for blank.
    pub fn site_key(self) -> Option<SiteKey> {
        match self {
            Preset::Twitch => Some(SiteKey::Twitch),
            Preset::Tiktok => Some(SiteKey::Tiktok),
            Preset::Chaturbate => Some(SiteKey::Chaturbate),
            Preset::Kick => Some(SiteKey::Kick),
            Preset::Youtube => Some(SiteKey::Youtube),
            Preset::TwitterX => Some(SiteKey::TwitterX),
            Preset::Blank => None,
        }
    }

    /// True when this preset is switched off in `disabled_sites.json` and left out of the site dropdown.
    pub fn is_disabled(self) -> bool {
        self.site_key().is_some_and(crate::disabled::live)
    }

    /// The preset a stored key belongs to, else blank.
    pub fn from_key(key: SiteKey) -> Preset {
        Preset::NAMED.into_iter().find(|p| p.site_key() == Some(key)).unwrap_or(Preset::Blank)
    }
}

/// The named preset whose site name matches `name` (ignoring case), else `Blank`.
pub fn preset_for_name(name: &str) -> Preset {
    Preset::NAMED
        .into_iter()
        .find(|p| new_site(*p).name.eq_ignore_ascii_case(name.trim()))
        .unwrap_or(Preset::Blank)
}

/// The key slug of the built-in site named `name`, or empty when it is not one.
pub fn key_for_name(name: &str) -> String {
    preset_for_name(name).site_key().map(|k| k.slug().to_string()).unwrap_or_default()
}

/// A new site for `preset`, with id 0 until the policy layer gives it one: name, URL template, checker/recorder arguments and colour (Twitter/X also sets the interval and gallery-dl checker); the rest is blank.
pub fn new_site(preset: Preset) -> Site {
    let (name, url_template, checker, recorder, color) = match preset {
        Preset::Twitch => (
            "Twitch",
            "https://twitch.tv/{username}",
            "--verbose --print-traffic --cookies-from-browser firefox --dump-json {urls}",
            r#"--verbose --cookies-from-browser firefox --fixup never --no-part --output "%(title)s [%(id)s].%(ext)s" {url}"#,
            "#9146FF",
        ),
        Preset::Tiktok => (
            "Tiktok",
            "https://tiktok.com/@{username}/live",
            r#"--verbose --print-traffic --cookies-from-browser firefox --plugin-dirs "{yt_dlp_dir}/yt-dlp-custom" --dump-json {urls}"#,
            r#"--cookies-from-browser firefox --plugin-dirs "{yt_dlp_dir}/yt-dlp-custom" --downloader ffmpeg --no-part --retries 0 --output "%(uploader)s %(epoch>%Y-%m-%d %H_%M_%S)s.%(ext)s" {url}"#,
            "#25F4EE",
        ),
        Preset::Chaturbate => (
            "Chaturbate",
            "https://chaturbate.com/{username}",
            "--verbose --print-traffic --dump-json {urls}",
            r#"--fixup never --no-part --downloader-args ffmpeg:"-fps_mode passthrough -copyts -avoid_negative_ts make_zero" --output "%(title)s.%(ext)s" {url}"#,
            "#F89C1C",
        ),
        Preset::Kick => (
            "Kick",
            "https://kick.com/{username}",
            "--verbose --print-traffic --dump-json {urls}",
            r#"--cookies-from-browser firefox --fixup never --no-part --output "%(uploader)s %(epoch>%Y-%m-%d %H_%M_%S)s.%(ext)s" {url}"#,
            "#53FC18",
        ),
        Preset::Youtube => (
            "Youtube",
            "https://www.youtube.com/@{username}/live",
            "--verbose --print-traffic --dump-json {urls}",
            r#"--fixup never --no-part --replace-in-metadata uploader_id "^@" "" --output "%(uploader_id)s %(epoch>%Y-%m-%d %H_%M_%S)s [%(id)s].%(ext)s" {url}"#,
            "#FF0000",
        ),
        Preset::TwitterX => (
            "Twitter/X",
            "https://x.com/{username}",
            "--verbose --print-traffic --cookies-from-browser firefox --dump-json {urls}",
            r#"--cookies-from-browser firefox --fixup never --no-part --output "%(uploader_id)s %(epoch>%Y-%m-%d %H_%M_%S)s [%(id)s].%(ext)s" {url}"#,
            "#1D9BF0",
        ),
        Preset::Blank => ("", "", "", "", DEFAULT_SITE_COLOR),
    };
    let twitch = matches!(preset, Preset::Twitch);
    let twitter_x = matches!(preset, Preset::TwitterX);
    Site {
        id: 0,
        name: name.into(),
        site_key: String::new(),
        tools: SiteTools {
            exe_path: String::new(),
            check_every: CheckEvery::default(),
            check_every_live: matches!(preset, Preset::TwitterX | Preset::Youtube).then_some(LIVE_CHECK_SECS),
            checker_args: checker.into(),
            recorder_args: recorder.into(),
            stream_checker: if twitter_x { StreamChecker::GalleryDl } else { StreamChecker::YtDlp },
            gallery_dl_exe: String::new(),
            gallery_dl_args: if twitter_x { TWITTER_X_GALLERY_DL_ARGS.into() } else { String::new() },
        },
        checking: SiteChecking {
            new_priority: CheckPriority::Normal,
            log_checker_stdout: false,
            log_checker_stderr: false,
            end_after_minutes: None,
            paused: false,
            quick_check: true,
            quick_check_secs: None,
        },
        recording: SiteRecording {
            output_dir: String::new(),
            folder_layout: FolderLayout::default(),
            upgrade_quality: !matches!(preset, Preset::Tiktok),
        },
        url_template: url_template.into(),
        health: SiteHealth {
            file_exists_grace_secs: None,
            growth_grace_secs: None,
            stall_window_secs: None,
            file_check_interval_secs: None,
            restart_threshold: None,
            restart_stalled: true,
        },
        warnings: SiteWarnings {
            warning_clear_minutes: None,
            interrupt_patterns: if twitch { TWITCH_INTERRUPT_PATTERNS.into() } else { String::new() },
            error_patterns: DEFAULT_ERROR_PATTERNS.into(),
            warn_interrupts: twitch,
            warn_errors: true,
            warnings_enabled: true,
            flash_stalled: !twitter_x,
            flash_restarts: true,
            flash_interrupts: true,
            flash_errors: !twitter_x,
            warn_stalled: !twitter_x,
            warn_restarts: false,
        },
        color: Some(color.into()),
        alerts: SiteAlerts {
            notify: true,
            notify_desktop: true,
            notify_ntfy: false,
            ntfy_topic: String::new(),
            notify_cooldown_minutes: None,
            notify_timeout_secs: None,
            notify_confirmed: true,
            notify_stalled: false,
            notify_restarted: false,
            notify_on_launch: true,
            notify_live: true,
            notify_interrupts: false,
            notify_errors: false,
        },
        split: SiteSplit { split_enabled: false, split_minutes: None, auto_suffix: true },
        players: SitePlayers::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{CheckPriority, DEFAULT_CHECKER_ARGS, DEFAULT_EXE, LIVE_INTERVAL_DEFAULTS};

    #[test]
    fn blank_site_has_no_values_and_falls_back() {
        let site = new_site(Preset::Blank);
        assert!(site.name.is_empty() && site.url_template.is_empty());
        assert_eq!(site.interval_for(CheckPriority::Normal), LIVE_INTERVAL_DEFAULTS[2]);
        assert_eq!(site.checker_or_default(), DEFAULT_CHECKER_ARGS);
        assert_eq!(site.exe_or_default(), DEFAULT_EXE);
    }

    #[test]
    fn tiktok_preset_loads_the_live_plugin() {
        let site = new_site(Preset::Tiktok);
        assert!(site.tools.checker_args.contains(r#"--plugin-dirs "{yt_dlp_dir}/yt-dlp-custom""#));
        assert!(site.tools.recorder_args.contains(r#"--plugin-dirs "{yt_dlp_dir}/yt-dlp-custom""#));
        assert!(!new_site(Preset::Kick).tools.checker_args.contains("--plugin-dirs"));
    }

    #[test]
    fn warning_patterns_default_on_per_preset() {
        assert!(new_site(Preset::Twitch).warnings.interrupt_patterns.contains("twitch-stitched-ad"));
        assert!(new_site(Preset::Kick).warnings.interrupt_patterns.is_empty());
        assert!(new_site(Preset::Blank).warnings.error_patterns.contains("Packet corrupt"));
    }

    #[test]
    fn interrupt_warnings_default_on_only_with_patterns() {
        for preset in [Preset::Twitch, Preset::Tiktok, Preset::Chaturbate, Preset::Kick, Preset::Youtube, Preset::Blank] {
            let site = new_site(preset);
            assert_eq!(site.warnings.warn_interrupts, !site.warnings.interrupt_patterns.is_empty());
            assert!(!site.alerts.notify_interrupts);
        }
    }

    #[test]
    fn quick_check_defaults_on_for_every_preset() {
        for preset in [Preset::Twitch, Preset::Tiktok, Preset::Chaturbate, Preset::Kick, Preset::Youtube, Preset::TwitterX, Preset::Blank] {
            let site = new_site(preset);
            assert!(site.checking.quick_check && site.checking.quick_check_secs.is_none());
        }
    }

    #[test]
    fn live_check_interval_is_set_for_twitter_x_and_youtube_only() {
        assert_eq!(new_site(Preset::TwitterX).tools.check_every_live, Some(900));
        assert_eq!(new_site(Preset::Youtube).tools.check_every_live, Some(900));
        for preset in [Preset::Twitch, Preset::Tiktok, Preset::Chaturbate, Preset::Kick, Preset::Blank] {
            assert_eq!(new_site(preset).tools.check_every_live, None);
        }
    }

    #[test]
    fn twitter_x_preset_lists_with_gallery_dl() {
        let x = new_site(Preset::TwitterX);
        assert_eq!((x.tools.stream_checker, x.tools.check_every), (StreamChecker::GalleryDl, CheckEvery::default()));
        assert!(x.tools.gallery_dl_args.contains("cards=ytdl") && x.tools.gallery_dl_args.contains("--post-range 1-3") && x.tools.gallery_dl_args.ends_with("{url}/tweets"));
        assert!(x.tools.gallery_dl_exe.is_empty());
        assert!(matches!(preset_for_name("twitter/x"), Preset::TwitterX));
        for preset in [Preset::Twitch, Preset::Tiktok, Preset::Chaturbate, Preset::Kick, Preset::Youtube, Preset::Blank] {
            let site = new_site(preset);
            assert_eq!(site.tools.stream_checker, StreamChecker::YtDlp);
            assert!(site.tools.gallery_dl_args.is_empty() && site.tools.check_every == CheckEvery::default());
        }
    }

    #[test]
    fn error_flash_defaults_off_for_twitter_x_only() {
        assert!(!new_site(Preset::TwitterX).warnings.flash_errors);
        for preset in [Preset::Twitch, Preset::Tiktok, Preset::Chaturbate, Preset::Kick, Preset::Youtube, Preset::Blank] {
            assert!(new_site(preset).warnings.flash_errors);
        }
    }

    #[test]
    fn restart_stalled_defaults_on_for_every_preset() {
        for preset in [Preset::Twitch, Preset::Tiktok, Preset::Chaturbate, Preset::Kick, Preset::Youtube, Preset::Blank] {
            assert!(new_site(preset).health.restart_stalled);
        }
    }

    #[test]
    fn upgrade_quality_defaults_on_except_for_tiktok() {
        for preset in [Preset::Twitch, Preset::Chaturbate, Preset::Kick, Preset::Youtube, Preset::Blank] {
            assert!(new_site(preset).recording.upgrade_quality);
        }
        assert!(!new_site(Preset::Tiktok).recording.upgrade_quality);
    }

    #[test]
    fn stalled_warn_and_flash_default_off_for_twitter_x() {
        let site = new_site(Preset::TwitterX);
        assert!(!site.warnings.warn_stalled && !site.warnings.flash_stalled);
    }

    #[test]
    fn stalled_warn_and_flash_default_on_for_every_preset_and_kick_uses_cookies() {
        for preset in [Preset::Twitch, Preset::Tiktok, Preset::Chaturbate, Preset::Kick, Preset::Youtube, Preset::Blank] {
            let site = new_site(preset);
            assert!(site.warnings.warn_stalled && site.warnings.flash_stalled);
            assert!(!site.warnings.warn_restarts);
        }
        assert!(new_site(Preset::Kick).tools.recorder_args.contains("--cookies-from-browser firefox"));
    }

    #[test]
    fn presets_are_found_by_name() {
        assert!(matches!(preset_for_name("youtube"), Preset::Youtube));
        assert!(matches!(preset_for_name("unknown"), Preset::Blank));
    }
}
