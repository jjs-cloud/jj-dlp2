use super::*;
use crate::testutil::{Sandbox, FAKE_FAILING};
use std::time::Duration;

fn write_settings(dir: &std::path::Path, script: &std::path::Path, enabled: bool) {
    let settings = Settings {
        next_id: 10,
        default_output_dir: dir.join("out").to_string_lossy().into(),
        max_recordings: None,
        notifications: Default::default(),
        web: Default::default(),
        startup_delay: Default::default(),
        players: Default::default(),
        log_new: false,
        sites: vec![Site {
            id: 1,
            name: "Fake".into(),
            site_key: String::new(),
            tools: crate::api::SiteTools {
                exe_path: script.to_string_lossy().into(),
                check_every: crate::api::CheckEvery { normal: Some(5), ..Default::default() },
                check_every_live: None,
                checker_args: "--dump-json {urls}".into(),
                recorder_args: "RECORD {url}".into(),
                stream_checker: Default::default(),
                gallery_dl_exe: String::new(),
                gallery_dl_args: String::new(),
            },
            checking: crate::api::SiteChecking {
                new_priority: crate::api::CheckPriority::Normal,
                log_checker_stdout: true,
                log_checker_stderr: true,
                end_after_minutes: Some(30),
                paused: false,
                quick_check: false,
                quick_check_secs: None,
            },
            recording: crate::api::SiteRecording {
                output_dir: String::new(),
                folder_layout: FolderLayout::default(),
                upgrade_quality: false,
            },
            url_template: String::new(),
            health: crate::api::SiteHealth {
                file_exists_grace_secs: Some(60),
                growth_grace_secs: Some(60),
                stall_window_secs: Some(120),
                file_check_interval_secs: Some(30),
                restart_threshold: Some(1),
                restart_stalled: true,
            },
            warnings: crate::api::SiteWarnings {
                warning_clear_minutes: Some(1440),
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
            players: Default::default(),
        }],
        streamers: vec![Streamer {
            id: 2,
            site_id: 1,
            name: "live1".into(),
            url: "https://x.test/live1".into(),
            enabled,
            options: StreamerOptions { log_stdout: true, log_stderr: true, ..Default::default() },
            schedule_runs: Default::default(),
        }],
    };
    settings::save(&settings).unwrap();
}

async fn wait_for(p: &mut EngineParts, secs: u64, mut pred: impl FnMut(&Event) -> bool) -> Event {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(secs);
    while tokio::time::Instant::now() < deadline {
        if let Ok(Some(ev)) = tokio::time::timeout(Duration::from_secs(1), p.events.recv()).await {
            if pred(&ev) {
                return ev;
            }
        }
    }
    panic!("timed out waiting for event");
}

#[test]
fn records_reloads_and_confirms_exit() {
    let sb = Sandbox::new("engine");
    let (dir, script) = (sb.dir.clone(), sb.script.clone());
    write_settings(&dir, &script, true);

    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let mut p = start(Control::Autonomous, Vec::new);
        let mut seen_pids: Vec<u32> = Vec::new();
        let full = |info: &ProcessInfo| info.has_bootloader && info.ytdlp.is_some() && !info.ffmpeg.is_empty();
        let ev = wait_for(&mut p, 60, |e| matches!(e, Event::ProcessUpdate(i) if full(i))).await;
        let Event::ProcessUpdate(info) = ev else { unreachable!() };
        assert_ne!(info.root.as_ref().unwrap().pid, info.ytdlp.as_ref().unwrap().pid);
        for s in info.root.iter().chain(info.ytdlp.iter()).chain(info.ffmpeg.iter()) {
            seen_pids.push(s.pid);
        }

        let logs = settings::config_dir().join("logs");
        let checker_out = std::fs::read_to_string(logs.join("fake.checker.stdout.log")).unwrap();
        assert!(checker_out.contains("(exit ") && checker_out.contains("vid1"), "{checker_out}");
        assert!(logs.join("fake.checker.stderr.log").exists());

        write_settings(&dir, &script, false);
        p.client.send(Command::Reload);
        wait_for(&mut p, 30, |e| matches!(e, Event::ProcessRemoved(_))).await;
        for kind in ["stdout", "stderr"] {
            let path = logs.join(format!("fake.live1.{kind}.log"));
            let mut text = String::new();
            for _ in 0..20 {
                text = std::fs::read_to_string(&path).unwrap();
                if text.contains("exit: code") {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            assert!(text.contains("start: ") && text.contains("exit: code"), "{kind}: {text}");
        }
        for pid in &seen_pids {
            let state = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok().and_then(|t| t.rsplit(") ").next().and_then(|r| r.chars().next()));
            assert!(matches!(state, None | Some('Z')), "pid {pid} still alive at removal (state {state:?})");
        }

        std::fs::write(settings::settings_path(), "{ not json").unwrap();
        p.client.send(Command::Reload);
        wait_for(&mut p, 10, |e| matches!(e, Event::Log(m) if m.contains("reload failed"))).await;

        write_settings(&dir, &script, true);
        p.client.send(Command::Reload);
        wait_for(&mut p, 40, |e| matches!(e, Event::ProcessUpdate(i) if full(i))).await;

        p.client.send(Command::Shutdown);
        let thread = p.thread;
        tokio::task::spawn_blocking(move || thread.join()).await.unwrap().unwrap();
    });
}

#[test]
fn managed_engine_records_only_when_told() {
    let sb = Sandbox::new("engine-managed");
    write_settings(&sb.dir, &sb.script, true);

    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let mut p = start(Control::Managed, Vec::new);
        let ev = wait_for(&mut p, 40, |e| matches!(e, Event::StreamerStatus { status, .. } if status.live)).await;
        let Event::StreamerStatus { id, status } = ev else { unreachable!() };
        assert!(!status.recording);

        let started = async {
            while let Some(ev) = p.events.recv().await {
                if matches!(ev, Event::ProcessUpdate(_)) {
                    return;
                }
            }
        };
        assert!(tokio::time::timeout(Duration::from_secs(3), started).await.is_err(), "recorder started unasked");

        p.client.send(Command::StartRecording { id });
        wait_for(&mut p, 40, |e| matches!(e, Event::ProcessUpdate(_))).await;
        p.client.send(Command::StopRecording { id });
        wait_for(&mut p, 30, |e| matches!(e, Event::ProcessRemoved(_))).await;

        p.client.send(Command::Shutdown);
        let thread = p.thread;
        tokio::task::spawn_blocking(move || thread.join()).await.unwrap().unwrap();
    });
}

#[test]
fn only_site_or_priority_changes_wake_a_worker() {
    use crate::sites::{new_site, Preset};
    let site = new_site(Preset::Tiktok).with_id(1);
    let snap = |urls: &[&str]| SiteSnapshot { site: site.clone(), urls: urls.iter().map(|u| u.to_string()).collect(), priority: CheckPriority::Normal, live: false };
    assert!(!needs_wake(&snap(&["a", "b"]), &snap(&["a", "b", "c"])));
    assert!(!needs_wake(&snap(&["a", "b"]), &snap(&["a"])));
    assert!(!needs_wake(&snap(&["a"]), &snap(&["a"])));
    let mut paused = snap(&["a"]);
    paused.site.checking.paused = true;
    assert!(needs_wake(&snap(&["a"]), &paused));
    let mut raised = snap(&["a"]);
    raised.priority = CheckPriority::High;
    assert!(needs_wake(&snap(&["a"]), &raised));
}

#[test]
fn live_snapshot_uses_the_live_interval_only_when_the_site_has_one() {
    use crate::sites::{new_site, Preset};
    let mut site = new_site(Preset::TwitterX).with_id(1);
    let mut snap = SiteSnapshot { site: site.clone(), urls: Vec::new(), priority: CheckPriority::High, live: true };
    assert_eq!((snap.interval_secs(), snap.slot()), (900, Slot::Live));
    snap.live = false;
    assert_eq!((snap.interval_secs(), snap.slot()), (site.interval_for(CheckPriority::High), Slot::Group(CheckPriority::High)));
    site.tools.check_every_live = None;
    snap.site = site.clone();
    snap.live = true;
    assert_eq!(snap.interval_secs(), site.interval_for(CheckPriority::High));
}

#[test]
fn only_unpaused_streamers_are_rechecked() {
    let streamer = |id: u64, pause: bool, priority: CheckPriority| Streamer {
        id,
        site_id: 1,
        name: format!("s{id}"),
        url: format!("https://x.test/s{id}"),
        enabled: true,
        options: StreamerOptions { pause_checking: pause, priority, ..Default::default() },
        schedule_runs: Default::default(),
    };
    let ids = |old: &[Streamer], new: &[Streamer]| streamers_to_recheck(old, new).iter().map(|s| s.id).collect::<Vec<_>>();
    let n = CheckPriority::Normal;
    let old = [streamer(1, true, n), streamer(2, false, n), streamer(3, false, n), streamer(4, false, n), streamer(5, true, n)];
    let new = [streamer(1, false, n), streamer(2, true, n), streamer(3, false, CheckPriority::High), streamer(4, false, n), streamer(5, true, CheckPriority::Low), streamer(6, false, n)];
    assert_eq!(ids(&old, &new), [1]);
    assert!(ids(&old, &old).is_empty());
}

#[test]
fn reports_problems_and_ignores_offline_errors() {
    let sb = Sandbox::with_script("engine-issues", FAKE_FAILING);
    let streamer = |id: u64, name: &str| Streamer {
        id,
        site_id: 1,
        name: name.into(),
        url: format!("https://x.test/{name}"),
        enabled: true,
        options: StreamerOptions::default(),
        schedule_runs: Default::default(),
    };
    let settings = Settings {
        next_id: 10,
        default_output_dir: sb.dir.join("out").to_string_lossy().into(),
        max_recordings: None,
        notifications: Default::default(),
        web: Default::default(),
        startup_delay: Default::default(),
        players: Default::default(),
        log_new: false,
        sites: vec![Site {
            id: 1,
            name: "Fake".into(),
            site_key: String::new(),
            tools: crate::api::SiteTools {
                exe_path: sb.script.to_string_lossy().into(),
                check_every: crate::api::CheckEvery { normal: Some(5), ..Default::default() },
                check_every_live: None,
                checker_args: "--dump-json {urls}".into(),
                recorder_args: "RECORD {url}".into(),
                stream_checker: Default::default(),
                gallery_dl_exe: String::new(),
                gallery_dl_args: String::new(),
            },
            checking: crate::api::SiteChecking {
                new_priority: crate::api::CheckPriority::Normal,
                log_checker_stdout: false,
                log_checker_stderr: false,
                end_after_minutes: Some(30),
                paused: false,
                quick_check: false,
                quick_check_secs: None,
            },
            recording: crate::api::SiteRecording {
                output_dir: String::new(),
                folder_layout: FolderLayout::default(),
                upgrade_quality: false,
            },
            url_template: String::new(),
            health: crate::api::SiteHealth {
                file_exists_grace_secs: Some(60),
                growth_grace_secs: Some(60),
                stall_window_secs: Some(120),
                file_check_interval_secs: Some(30),
                restart_threshold: Some(1),
                restart_stalled: true,
            },
            warnings: crate::api::SiteWarnings {
                warning_clear_minutes: Some(1440),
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
            players: Default::default(),
        }],
        streamers: vec![streamer(2, "offline1"), streamer(3, "broken1"), streamer(4, "live1")],
    };
    settings::save(&settings).unwrap();

    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let mut p = start(Control::Autonomous, Vec::new);
        let ev = wait_for(&mut p, 30, |e| matches!(e, Event::SiteChecked { ok: false, .. })).await;
        let Event::SiteChecked { problem, .. } = ev else { unreachable!() };
        assert!(problem.unwrap().contains("Something unexpected"));

        let ev = wait_for(&mut p, 40, |e| matches!(e, Event::StreamerIssue { issue: Some(m), .. } if m.contains("ffmpeg"))).await;
        let Event::StreamerIssue { id, .. } = ev else { unreachable!() };
        assert_eq!(id, 4);

        p.client.send(Command::Shutdown);
        let thread = p.thread;
        tokio::task::spawn_blocking(move || thread.join()).await.unwrap().unwrap();
    });
}
