use super::*;
use crate::api::{CheckEvery, FolderLayout, StreamChecker};

#[test]
fn clip_line_cuts_on_a_char_boundary() {
    let long = "é".repeat(MAX_OUTPUT_LINE_CHARS + 5);
    assert_eq!(clip_line(&long).chars().count(), MAX_OUTPUT_LINE_CHARS);
    assert_eq!(clip_line("short"), "short");
}

pub(super) fn site(id: SiteId, output_dir: &str) -> Site {
    Site {
        id,
        name: "s".into(),
        site_key: String::new(),
        tools: crate::api::SiteTools {
            exe_path: "yt-dlp".into(),
            check_every: CheckEvery { normal: Some(60), ..Default::default() },
            check_every_live: None,
            checker_args: String::new(),
            recorder_args: String::new(),
            stream_checker: StreamChecker::default(),
        },
        url_template: String::new(),
        output_dir: output_dir.into(),
        folder_layout: FolderLayout::default(),
        log_checker_stdout: false,
        log_checker_stderr: false,
        end_after_minutes: Some(30),
        health: crate::api::SiteHealth {
            file_exists_grace_secs: Some(60),
            growth_grace_secs: Some(60),
            stall_window_secs: Some(120),
            file_check_interval_secs: Some(30),
            restart_threshold: Some(1),
            restart_stalled: true,
        },
        warnings: crate::api::SiteWarnings {
            warning_clear_minutes: Some(0),
            interrupt_patterns: String::new(),
            error_patterns: String::new(),
            warn_interrupts: true,
            warn_errors: true,
            warnings_enabled: true,
            flash_stalled: true,
            flash_restarts: true,
            flash_interrupts: true,
            flash_errors: true,
            warn_stalled: true,
            warn_restarts: true,
        },
        forward_output: false,
        color: None,
        alerts: crate::api::SiteAlerts {
            notify: false,
            notify_desktop: true,
            notify_ntfy: false,
            ntfy_topic: String::new(),
            notify_cooldown_minutes: None,
            notify_timeout_secs: None,
            notify_confirmed: true,
            notify_stalled: true,
            notify_restarted: true,
            notify_on_launch: false,
            notify_live: true,
            notify_interrupts: false,
            notify_errors: false,
        },
        split: crate::api::SiteSplit {
            split_enabled: false,
            split_minutes: None,
            auto_suffix: true,
        },
        paused: false,
        upgrade_quality: false,
        quick_check: false,
        quick_check_secs: None,
        new_priority: crate::api::CheckPriority::Normal,
        gallery_dl_exe: String::new(),
        gallery_dl_args: String::new(),
        players: Default::default(),
    }
}

#[test]
fn output_dir_prefers_site_then_global() {
    let mut s = Settings {
        next_id: 1,
        default_output_dir: "/global".into(),
        max_recordings: None,
        notifications: Default::default(),
        web: Default::default(),
        startup_delay: Default::default(),
        players: Default::default(),
        log_new: false,
        sites: vec![site(1, " /custom "), site(2, "  ")],
        streamers: Vec::new(),
    };
    assert_eq!(output_dir(&s, 1), "/custom");
    assert_eq!(output_dir(&s, 2), "/global");
    assert_eq!(output_dir(&s, 99), "/global");
    s.default_output_dir = "/other".into();
    assert_eq!(output_dir(&s, 2), "/other");
}

#[test]
fn derive_name_uses_last_segment() {
    assert_eq!(derive_name("https://www.youtube.com/@someone/live"), "someone");
    assert_eq!(derive_name("https://www.twitch.tv/name/"), "name");
}
