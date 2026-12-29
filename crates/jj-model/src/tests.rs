use crate::*;

#[test]
fn check_groups_are_named_after_their_site_and_level() {
    assert_eq!(CheckGroup::priority("Twitch", CheckPriority::Highest).to_string(), "Twitch \u{2013} Highest");
    assert_eq!(CheckGroup::live("Twitch").to_string(), "Twitch \u{2013} Live");
    assert_eq!(CheckGroup::account("X", CheckPriority::Normal, "alice").to_string(), "X posts \u{2013} Normal (alice)");
}

#[test]
fn site_key_slugs_are_unique_and_round_trip() {
    for k in SiteKey::ALL {
        assert_eq!(SiteKey::from_slug(k.slug()), Some(k));
    }
    assert_eq!(SiteKey::from_slug(""), None);
    assert_eq!(SiteKey::from_slug("nope"), None);
}

#[test]
fn old_sites_json_without_gallery_dl_fields_loads_as_yt_dlp() {
    let mut v = serde_json::to_value(site_with(false, None)).unwrap();
    for k in ["stream_checker", "gallery_dl_exe", "gallery_dl_args"] {
        v.as_object_mut().unwrap().remove(k);
    }
    let site: Site = serde_json::from_value(v).unwrap();
    assert_eq!(site.tools.stream_checker, StreamChecker::YtDlp);
    assert!(site.tools.gallery_dl_exe.is_empty() && site.tools.gallery_dl_args.is_empty());
    assert_eq!(site.gallery_dl_exe_or_default(), DEFAULT_GALLERY_DL_EXE);
}

#[test]
fn old_sites_json_without_player_fields_loads_blank() {
    let mut v = serde_json::to_value(site_with(false, None)).unwrap();
    for k in ["video_player", "image_player"] {
        v.as_object_mut().unwrap().remove(k);
    }
    let site: Site = serde_json::from_value(v).unwrap();
    assert!(site.players.video_player.is_empty() && site.players.image_player.is_empty());
}

#[test]
fn old_sites_json_without_site_key_still_loads() {
    let mut v = serde_json::to_value(site_with(false, None)).unwrap();
    v.as_object_mut().unwrap().remove("site_key");
    let site: Site = serde_json::from_value(v).unwrap();
    assert!(site.site_key.is_empty() && site.key().is_none());
}

fn site_with(split_enabled: bool, split_minutes: Option<u64>) -> Site {
    Site {
        id: 1,
        name: "s".into(),
        site_key: String::new(),
        tools: crate::SiteTools {
            exe_path: String::new(),
            check_every: CheckEvery::default(),
            check_every_live: None,
            checker_args: String::new(),
            recorder_args: String::new(),
            stream_checker: StreamChecker::default(),
            gallery_dl_exe: String::new(),
            gallery_dl_args: String::new(),
        },
        checking: crate::SiteChecking {
            new_priority: CheckPriority::Normal,
            log_checker_stdout: false,
            log_checker_stderr: false,
            end_after_minutes: None,
            paused: false,
            quick_check: false,
            quick_check_secs: None,
        },
        recording: crate::SiteRecording {
            output_dir: String::new(),
            folder_layout: FolderLayout::default(),
            upgrade_quality: false,
        },
        url_template: String::new(),
        health: crate::SiteHealth {
            file_exists_grace_secs: None,
            growth_grace_secs: None,
            stall_window_secs: None,
            file_check_interval_secs: None,
            restart_threshold: None,
            restart_stalled: true,
        },
        warnings: crate::SiteWarnings {
            warning_clear_minutes: None,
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
        color: None,
        alerts: crate::SiteAlerts {
            notify: false,
            notify_desktop: false,
            notify_ntfy: false,
            ntfy_topic: String::new(),
            notify_cooldown_minutes: None,
            notify_timeout_secs: None,
            notify_confirmed: false,
            notify_stalled: false,
            notify_restarted: false,
            notify_on_launch: false,
            notify_live: true,
            notify_interrupts: false,
            notify_errors: false,
        },
        split: crate::SiteSplit {
            split_enabled,
            split_minutes,
            auto_suffix: true,
        },
        players: Default::default(),
    }
}

#[test]
fn streamer_split_inherits_overrides_or_turns_off() {
    let site = site_with(true, Some(60));
    let opts = |split, minutes| StreamerOptions { split, split_minutes: minutes, ..Default::default() };
    assert_eq!(opts(None, Some(10)).effective_split_minutes(&site), Some(60));
    assert_eq!(opts(Some(false), Some(10)).effective_split_minutes(&site), None);
    assert_eq!(opts(Some(true), Some(10)).effective_split_minutes(&site), Some(10));
    assert_eq!(opts(Some(true), None).effective_split_minutes(&site), Some(60));
}

#[test]
fn split_needs_a_length_from_somewhere() {
    let off = site_with(false, Some(60));
    let blank = site_with(true, None);
    let on = StreamerOptions { split: Some(true), ..Default::default() };
    assert_eq!(StreamerOptions::default().effective_split_minutes(&off), None);
    assert_eq!(StreamerOptions::default().effective_split_minutes(&blank), None);
    assert_eq!(on.effective_split_minutes(&off), None);
}

#[test]
fn intro_split_needs_the_delay_on_a_length_and_the_switch() {
    let opts = |enabled, minutes, split| StreamerOptions {
        intro_delay_enabled: enabled,
        intro_delay_minutes: minutes,
        intro_delay_split: split,
        ..Default::default()
    };
    assert_eq!(opts(true, 5, Some(true)).intro_split_minutes(), Some(5));
    assert_eq!(opts(false, 5, Some(true)).intro_split_minutes(), None);
    assert_eq!(opts(true, 0, Some(true)).intro_split_minutes(), None);
    assert_eq!(opts(true, 5, None).intro_split_minutes(), None);
}

#[test]
fn auto_suffix_follows_site_unless_overridden() {
    let site = site_with(false, None);
    assert!(StreamerOptions::default().effective_auto_suffix(&site));
    let off = StreamerOptions { auto_suffix: Some(false), ..Default::default() };
    assert!(!off.effective_auto_suffix(&site));
}

#[test]
fn output_kind_is_detected_from_flags() {
    assert_eq!(CheckOutput::detect("--dump-json {urls}"), Some(CheckOutput::Json));
    assert_eq!(CheckOutput::detect("-s --print x {urls}"), Some(CheckOutput::Simulate));
    assert_eq!(CheckOutput::detect("--simulate --dump-json {urls}"), Some(CheckOutput::Json));
    assert_eq!(CheckOutput::detect("--cookies-from-browser firefox {urls}"), None);
}

#[test]
fn site_deserializes_without_the_newer_notification_fields() {
    let mut value = serde_json::to_value(site_with(false, None)).unwrap();
    let map = value.as_object_mut().unwrap();
    for key in ["notify_interrupts", "notify_errors", "warn_stalled", "warn_restarts", "upgrade_quality"] {
        map.remove(key);
    }
    let site: Site = serde_json::from_value(value).unwrap();
    assert!(!site.alerts.notify_interrupts && !site.alerts.notify_errors && !site.warnings.warn_stalled && !site.warnings.warn_restarts && !site.recording.upgrade_quality);
}

#[test]
fn streamer_options_without_priority_are_normal() {
    let mut value = serde_json::to_value(StreamerOptions::default()).unwrap();
    value.as_object_mut().unwrap().remove("priority");
    let opts: StreamerOptions = serde_json::from_value(value).unwrap();
    assert_eq!(opts.priority, CheckPriority::Normal);
}

#[test]
fn old_interval_fields_are_ignored_and_defaults_apply() {
    let mut value = serde_json::to_value(site_with(false, None)).unwrap();
    value.as_object_mut().unwrap().remove("check_every");
    value.as_object_mut().unwrap().insert("interval_secs".into(), serde_json::json!(45));
    let site: Site = serde_json::from_value(value).unwrap();
    let secs: Vec<u64> = CheckPriority::ALL.iter().map(|p| site.interval_for(*p)).collect();
    assert_eq!(secs, vec![60, 120, 180, 300, 900]);
}

#[test]
fn check_every_overrides_one_level_and_raising_stops_at_highest() {
    let mut every = CheckEvery::default();
    every.set(CheckPriority::Low, Some(250));
    assert_eq!(every.secs(CheckPriority::Low, &LIVE_INTERVAL_DEFAULTS), 250);
    assert_eq!(every.secs(CheckPriority::Normal, &LIVE_INTERVAL_DEFAULTS), 180);
    assert_eq!(CheckPriority::Lowest.raised(), CheckPriority::Low);
    assert_eq!(CheckPriority::Highest.raised(), CheckPriority::Highest);
}

#[test]
fn site_without_restart_stalled_keeps_it_on() {
    let mut value = serde_json::to_value(site_with(false, None)).unwrap();
    value.as_object_mut().unwrap().remove("restart_stalled");
    let site: Site = serde_json::from_value(value).unwrap();
    assert!(site.health.restart_stalled);
}

#[test]
fn site_without_live_and_warning_switches_keeps_them_on() {
    let mut value = serde_json::to_value(site_with(false, None)).unwrap();
    for key in ["notify_live", "warnings_enabled", "flash_stalled", "flash_restarts", "flash_interrupts", "flash_errors"] {
        value.as_object_mut().unwrap().remove(key);
    }
    let site: Site = serde_json::from_value(value).unwrap();
    assert!(site.alerts.notify_live && site.warnings.warnings_enabled);
    assert!(site.warnings.flash_stalled && site.warnings.flash_restarts && site.warnings.flash_interrupts && site.warnings.flash_errors);
}

#[test]
fn global_notify_fills_missing_fields_with_defaults() {
    let g: GlobalNotify = serde_json::from_str("{}").unwrap();
    assert_eq!(g, GlobalNotify::default());
}

#[test]
fn streamer_options_without_pause_checking_load_as_off() {
    let mut value = serde_json::to_value(StreamerOptions::default()).unwrap();
    value.as_object_mut().unwrap().remove("pause_checking");
    let o: StreamerOptions = serde_json::from_value(value).unwrap();
    assert!(!o.pause_checking);
}

#[test]
fn streamer_options_without_recorder_args_load_as_blank() {
    let mut value = serde_json::to_value(StreamerOptions::default()).unwrap();
    value.as_object_mut().unwrap().remove("recorder_args");
    let o: StreamerOptions = serde_json::from_value(value).unwrap();
    assert!(o.recorder_args.is_empty());
}

#[test]
fn recorder_args_follow_site_unless_overridden() {
    let site = site_with(false, None);
    let mut o = StreamerOptions::default();
    assert_eq!(o.recorder_or_site(&site), site.recorder_or_default());
    o.recorder_args = "  --x {url} ".into();
    assert_eq!(o.recorder_or_site(&site), "--x {url}");
}

#[test]
fn upgrade_quality_follows_site_unless_overridden() {
    let mut site = site_with(false, None);
    assert!(!StreamerOptions::default().effective_upgrade_quality(&site));
    site.recording.upgrade_quality = true;
    assert!(StreamerOptions::default().effective_upgrade_quality(&site));
    let off = StreamerOptions { upgrade_quality: Some(false), ..Default::default() };
    assert!(!off.effective_upgrade_quality(&site));
    site.recording.upgrade_quality = false;
    let on = StreamerOptions { upgrade_quality: Some(true), ..Default::default() };
    assert!(on.effective_upgrade_quality(&site));
}

#[test]
fn quick_check_follows_site_unless_overridden() {
    let mut site = site_with(false, None);
    assert!(!StreamerOptions::default().effective_quick_check(&site));
    site.checking.quick_check = true;
    assert!(StreamerOptions::default().effective_quick_check(&site));
    let off = StreamerOptions { quick_check: Some(false), ..Default::default() };
    assert!(!off.effective_quick_check(&site));
    site.checking.quick_check = false;
    let on = StreamerOptions { quick_check: Some(true), ..Default::default() };
    assert!(on.effective_quick_check(&site));
}

#[test]
fn live_interval_is_blank_by_default_and_clamped_to_the_minimum() {
    let mut site = site_with(false, None);
    assert_eq!(site.live_interval(), None);
    site.tools.check_every_live = Some(900);
    assert_eq!(site.live_interval(), Some(900));
    site.tools.check_every_live = Some(1);
    assert_eq!(site.live_interval(), Some(MIN_LIVE_INTERVAL_SECS));
}

#[test]
fn old_sites_json_without_check_every_live_still_loads() {
    let mut v = serde_json::to_value(site_with(false, None)).unwrap();
    v.as_object_mut().unwrap().remove("check_every_live");
    let site: Site = serde_json::from_value(v).unwrap();
    assert_eq!(site.tools.check_every_live, None);
}

#[test]
fn quick_check_delay_defaults_when_blank() {
    let mut site = site_with(false, None);
    assert_eq!(site.quick_check_or_default(), DEFAULT_QUICK_CHECK_SECS);
    site.checking.quick_check_secs = Some(12);
    assert_eq!(site.quick_check_or_default(), 12);
}

#[test]
fn old_settings_deserialize_without_the_quick_check_fields() {
    let mut value = serde_json::to_value(site_with(false, None)).unwrap();
    for key in ["quick_check", "quick_check_secs"] {
        value.as_object_mut().unwrap().remove(key);
    }
    let site: Site = serde_json::from_value(value).unwrap();
    assert!(!site.checking.quick_check && site.checking.quick_check_secs.is_none());
    let mut opts = serde_json::to_value(StreamerOptions::default()).unwrap();
    opts.as_object_mut().unwrap().remove("quick_check");
    let opts: StreamerOptions = serde_json::from_value(opts).unwrap();
    assert_eq!(opts.quick_check, None);
}

#[test]
fn quality_rounds_and_prints_its_frame_rate() {
    assert_eq!(Quality::new(1920, 1080, Some(60.039)).to_string(), "1920x1080@60");
    assert_eq!(Quality::new(1280, 720, Some(29.97)).fps_rounded(), Some(30));
    assert_eq!(Quality::new(640, 1280, None).to_string(), "640x1280");
    assert_eq!(Quality::new(640, 1280, Some(0.0)).fps_milli, None);
    assert_eq!(Quality::new(1920, 1080, None).area(), 2_073_600);
}

#[test]
fn streamer_options_deserializes_without_upgrade_quality() {
    let mut value = serde_json::to_value(StreamerOptions::default()).unwrap();
    value.as_object_mut().unwrap().remove("upgrade_quality");
    let opts: StreamerOptions = serde_json::from_value(value).unwrap();
    assert_eq!(opts.upgrade_quality, None);
}

#[test]
fn streamer_options_deserializes_without_always_record() {
    let mut value = serde_json::to_value(StreamerOptions::default()).unwrap();
    value.as_object_mut().unwrap().remove("always_record");
    let opts: StreamerOptions = serde_json::from_value(value).unwrap();
    assert!(!opts.always_record);
}
