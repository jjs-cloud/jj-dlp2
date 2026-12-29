use super::*;
use crate::api::{CheckEvery, FolderLayout, StreamChecker};
use crate::testutil::Sandbox;
use std::time::Duration;

async fn wait_for(p: &mut PolicyParts, secs: u64, mut pred: impl FnMut(&PolicyEvent) -> bool) -> PolicyEvent {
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

/// A web front end that does nothing.
struct NoWeb;

impl WebHost for NoWeb {
    fn apply(&mut self, _: &WebConfig, _: &Settings) -> WebStatus {
        WebStatus::Off
    }

    fn observer(&self) -> EventObserver {
        Box::new(|_| {})
    }

    fn stop(&mut self) {}
}

fn no_web(_: PolicyClient) -> Box<dyn WebHost> {
    Box::new(NoWeb)
}

#[test]
fn edits_are_saved_and_reach_the_engine() {
    let sb = Sandbox::new("policy");
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let mut p = start(no_web, Vec::new());
        p.client.send(PolicyCommand::AddSite(Site {
            id: 0,
            name: "Fake".into(),
            site_key: String::new(),
            tools: crate::api::SiteTools {
                exe_path: sb.script.to_string_lossy().into(),
                check_every: CheckEvery { normal: Some(5), ..Default::default() },
                check_every_live: None,
                checker_args: "--dump-json {urls}".into(),
                recorder_args: "RECORD {url}".into(),
                stream_checker: StreamChecker::default(),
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
                output_dir: sb.dir.join("out").to_string_lossy().into(),
                folder_layout: FolderLayout::default(),
                upgrade_quality: false,
            },
            url_template: "https://x.test/{username}".into(),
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
            players: crate::api::SitePlayers {
                video_player: String::new(),
                image_player: String::new(),
            },
        }));
        let ev = wait_for(&mut p, 10, |e| matches!(e, PolicyEvent::Settings(s) if !s.sites.is_empty())).await;
        let PolicyEvent::Settings(s) = ev else { unreachable!() };
        let site_id = s.sites[0].id;

        p.client.send(PolicyCommand::AddStreamer { site_id, name: String::new(), username: "live1".into() });
        let ev = wait_for(&mut p, 60, |e| matches!(e, PolicyEvent::Engine(Event::ProcessUpdate(i)) if i.ytdlp.is_some())).await;
        let PolicyEvent::Engine(Event::ProcessUpdate(info)) = ev else { unreachable!() };
        assert_eq!(info.streamer_name, "live1");
        let saved = settings::try_load().unwrap();
        assert_eq!(saved.streamers.len(), 1);

        let options = StreamerOptions { log_stdout: true, log_stderr: false, ..Default::default() };
        p.client.send(PolicyCommand::SetStreamerOptions { id: info.streamer_id, options: options.clone() });
        wait_for(&mut p, 10, |e| matches!(e, PolicyEvent::Settings(s) if s.streamers[0].options == options)).await;
        assert_eq!(settings::try_load().unwrap().streamers[0].options, options);

        p.client.send(PolicyCommand::SetStreamerEnabled { id: info.streamer_id, enabled: false });
        wait_for(&mut p, 30, |e| matches!(e, PolicyEvent::Engine(Event::ProcessRemoved(_)))).await;
        assert!(!settings::try_load().unwrap().streamers[0].enabled);

        p.client.send(PolicyCommand::Shutdown);
        let thread = p.thread;
        tokio::task::spawn_blocking(move || thread.join()).await.unwrap().unwrap();
    });
}

fn bare_policy() -> (Policy, UnboundedReceiver<Command>) {
    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
    let (ev_tx, _) = mpsc::unbounded_channel();
    let (upd_tx, _) = mpsc::unbounded_channel();
    let (file_tx, _) = mpsc::unbounded_channel();
    let (gql_tx, _) = mpsc::unbounded_channel();
    let (posts_tx, _) = mpsc::unbounded_channel();
    (Policy::new(settings::default_settings(), EngineClient::new(cmd_tx), ev_tx, upd_tx, file_tx, gql_tx, posts_tx), cmd_rx)
}

fn one_streamer(p: &mut Policy, options: StreamerOptions, enabled: bool) {
    let site = new_site(Preset::Blank).with_id(1);
    let streamer = Streamer { id: 2, site_id: 1, name: "n".into(), url: "u".into(), enabled, options, schedule_runs: Default::default() };
    p.rec.settings = Settings { next_id: 10, default_output_dir: "out".into(), max_recordings: None, notifications: Default::default(), web: Default::default(), startup_delay: Default::default(), players: Default::default(), log_new: false, sites: vec![site], streamers: vec![streamer] };
}

fn live_status(p: &mut Policy, recording: bool, checked: u64) {
    let status = StreamerStatus { live: true, recording, last_checked: Some(checked), check_failed: false, quality: None };
    p.rec.on_engine_event(Event::StreamerStatus { id: 2, status });
}

fn sent(rx: &mut UnboundedReceiver<Command>) -> Vec<Command> {
    std::iter::from_fn(|| rx.try_recv().ok()).collect()
}

fn delay(minutes: u64) -> StreamerOptions {
    StreamerOptions { intro_delay_enabled: true, intro_delay_minutes: minutes, ..Default::default() }
}

#[test]
fn schedule_past_its_end_disables_the_streamer_once() {
    let _sb = Sandbox::new("policy-schedule");
    let (mut p, _rx) = bare_policy();
    let now = chrono::Local::now().naive_local();
    let schedule = crate::api::Schedule {
        enabled: true,
        one_off_start: Some(now - chrono::Duration::hours(2)),
        one_off_end: Some(now - chrono::Duration::hours(1)),
        ..Default::default()
    };
    one_streamer(&mut p, StreamerOptions { schedule, ..Default::default() }, true);
    p.rec.run_schedules();
    assert!(!p.rec.settings.streamers[0].enabled);
    assert!(p.rec.settings.streamers[0].schedule_runs.last_disable.is_some());

    p.rec.settings.streamers[0].enabled = true;
    p.rec.run_schedules();
    assert!(p.rec.settings.streamers[0].enabled);
}

fn two_streamers(p: &mut Policy, max: Option<u32>) {
    let site = new_site(Preset::Blank).with_id(1);
    let mk = |id, name: &str| Streamer {
        id,
        site_id: 1,
        name: name.into(),
        url: "u".into(),
        enabled: true,
        options: StreamerOptions::default(),
        schedule_runs: Default::default(),
    };
    p.rec.settings = Settings {
        next_id: 10,
        default_output_dir: "out".into(),
        max_recordings: max,
        notifications: Default::default(),
        web: Default::default(),
        startup_delay: Default::default(),
        players: Default::default(),
        log_new: false,
        sites: vec![site],
        streamers: vec![mk(2, "hi"), mk(3, "lo")],
    };
}

fn set_status(p: &mut Policy, id: StreamerId, live: bool, recording: bool) {
    let status = StreamerStatus { live, recording, last_checked: Some(now_secs()), check_failed: false, quality: None };
    p.rec.on_engine_event(Event::StreamerStatus { id, status });
}

#[test]
fn higher_priority_streamer_evicts_the_lowest_at_the_limit() {
    let _sb = Sandbox::new("policy-evict");
    let (mut p, mut rx) = bare_policy();
    two_streamers(&mut p, Some(1));
    set_status(&mut p, 3, true, true);
    sent(&mut rx);
    set_status(&mut p, 2, true, false);
    let cmds = sent(&mut rx);
    assert!(cmds.iter().any(|c| matches!(c, Command::StartRecording { id: 2 })));
    assert!(cmds.iter().any(|c| matches!(c, Command::StopRecording { id: 3 })));
}

#[test]
fn lower_priority_streamer_waits_then_starts_when_a_slot_frees() {
    let _sb = Sandbox::new("policy-wait");
    let (mut p, mut rx) = bare_policy();
    two_streamers(&mut p, Some(1));
    set_status(&mut p, 2, true, true);
    sent(&mut rx);
    set_status(&mut p, 3, true, false);
    assert!(sent(&mut rx).is_empty());
    set_status(&mut p, 2, false, false);
    assert!(sent(&mut rx).iter().any(|c| matches!(c, Command::StartRecording { id: 3 })));
}

#[test]
fn always_record_starts_at_the_limit_and_evicts_the_lowest() {
    let _sb = Sandbox::new("policy-always");
    let (mut p, mut rx) = bare_policy();
    two_streamers(&mut p, Some(1));
    p.rec.settings.streamers[0].options.always_record = true;
    set_status(&mut p, 3, true, true);
    sent(&mut rx);
    set_status(&mut p, 2, true, false);
    let cmds = sent(&mut rx);
    assert!(cmds.iter().any(|c| matches!(c, Command::StartRecording { id: 2 })));
    assert!(cmds.iter().any(|c| matches!(c, Command::StopRecording { id: 3 })));
}

#[test]
fn live_streamer_without_a_delay_is_started() {
    let _sb = Sandbox::new("policy-start");
    let (mut p, mut rx) = bare_policy();
    one_streamer(&mut p, StreamerOptions::default(), true);
    live_status(&mut p, false, now_secs());
    assert!(matches!(sent(&mut rx).as_slice(), [Command::StartRecording { id: 2 }]));
}

#[test]
fn restarted_recording_moves_to_the_next_part() {
    let _sb = Sandbox::new("policy-restart-part");
    let (mut p, mut rx) = bare_policy();
    one_streamer(&mut p, StreamerOptions::default(), true);
    let now = now_secs();
    live_status(&mut p, false, now);
    assert!(matches!(sent(&mut rx).as_slice(), [Command::StartRecording { id: 2 }]));
    live_status(&mut p, true, now + 1);
    sent(&mut rx);
    live_status(&mut p, false, now + 2);
    let cmds = sent(&mut rx);
    assert!(
        matches!(cmds.as_slice(), [Command::SetRecorderOverride { streamer_id: 2, args: Some(a) }, Command::StartRecording { id: 2 }] if a.contains("_part2")),
        "{cmds:?}"
    );
}

#[test]
fn restart_queues_the_part_one_rename_instead_of_doing_it() {
    let _sb = Sandbox::new("policy-restart-queued-rename");
    let (mut p, mut rx) = bare_policy();
    one_streamer(&mut p, StreamerOptions::default(), true);
    let now = now_secs();
    live_status(&mut p, false, now);
    live_status(&mut p, true, now + 1);
    sent(&mut rx);
    let rec = p.rec.live.part(2).cloned().unwrap();
    p.rec.live.set_part(2, PartRecord { file: Some("/rec/a.mp4".into()), ..rec });
    live_status(&mut p, false, now + 2);
    sent(&mut rx);
    let rec = p.rec.live.part(2).unwrap();
    assert_eq!((rec.part, rec.file.as_deref(), rec.pending_one.as_deref()), (2, None, Some("/rec/a.mp4")));
}

#[test]
fn no_part_is_prepared_once_shutdown_begins() {
    let _sb = Sandbox::new("policy-shutdown-part");
    let (mut p, mut rx) = bare_policy();
    one_streamer(&mut p, StreamerOptions::default(), true);
    let now = now_secs();
    live_status(&mut p, false, now);
    live_status(&mut p, true, now + 1);
    p.handle(PolicyCommand::Shutdown);
    sent(&mut rx);
    live_status(&mut p, false, now + 2);
    assert!(sent(&mut rx).is_empty());
    assert_eq!(p.rec.live.part(2).map(|r| r.part), Some(1));
}

#[test]
fn restart_reuses_the_part_number_when_no_file_was_created() {
    let _sb = Sandbox::new("policy-restart-unused-part");
    let (mut p, mut rx) = bare_policy();
    one_streamer(&mut p, StreamerOptions::default(), true);
    let now = now_secs();
    live_status(&mut p, false, now);
    live_status(&mut p, true, now + 1);
    sent(&mut rx);
    let rec = p.rec.live.part(2).cloned().unwrap();
    p.rec.live.set_part(2, PartRecord { unused: true, ..rec });
    live_status(&mut p, false, now + 2);
    let cmds = sent(&mut rx);
    assert!(matches!(cmds.as_slice(), [Command::StartRecording { id: 2 }]), "{cmds:?}");
    assert_eq!(p.rec.live.part(2).map(|r| (r.part, r.unused)), Some((1, false)));
}

#[test]
fn failed_starts_do_not_advance_the_part() {
    let _sb = Sandbox::new("policy-failed-start");
    let (mut p, mut rx) = bare_policy();
    one_streamer(&mut p, StreamerOptions::default(), true);
    let now = now_secs();
    for i in 0..3 {
        live_status(&mut p, false, now + i);
    }
    let cmds = sent(&mut rx);
    assert!(cmds.iter().all(|c| matches!(c, Command::StartRecording { id: 2 })), "{cmds:?}");
    assert_eq!(p.rec.live.part(2).map(|r| r.part), Some(1));
}

#[test]
fn restart_keeps_the_name_when_auto_suffix_and_split_are_off() {
    let _sb = Sandbox::new("policy-restart-plain");
    let (mut p, mut rx) = bare_policy();
    one_streamer(&mut p, StreamerOptions { auto_suffix: Some(false), ..Default::default() }, true);
    let now = now_secs();
    live_status(&mut p, false, now);
    live_status(&mut p, false, now + 1);
    let cmds = sent(&mut rx);
    assert!(matches!(cmds.as_slice(), [Command::StartRecording { id: 2 }, Command::StartRecording { id: 2 }]), "{cmds:?}");
}

fn quality_status(p: &mut Policy, recording: bool, checked: u64, quality: Quality) {
    let status = StreamerStatus { live: true, recording, last_checked: Some(checked), check_failed: false, quality: Some(quality) };
    p.rec.on_engine_event(Event::StreamerStatus { id: 2, status });
}

fn probed(p: &mut Policy, quality: Quality) {
    p.rec.on_probe(ProbeMsg { streamer_id: 2, result: Ok(quality) });
}

/// Runs a live stream offering `first`, a recording probed at `probe`, then a check offering `later`; true when the recording is stopped.
fn upgrade_stops(options: StreamerOptions, first: Quality, probe: Quality, later: Quality) -> bool {
    let (mut p, mut rx) = bare_policy();
    one_streamer(&mut p, options, true);
    let now = now_secs();
    quality_status(&mut p, false, now, first);
    quality_status(&mut p, true, now + 1, first);
    probed(&mut p, probe);
    quality_status(&mut p, true, now + 2, later);
    sent(&mut rx).iter().any(|c| matches!(c, Command::StopRecording { id: 2 }))
}

#[test]
fn armed_recording_restarts_once_into_the_next_part_when_the_stream_offers_more() {
    let _sb = Sandbox::new("policy-upgrade-quality");
    let (mut p, mut rx) = bare_policy();
    one_streamer(&mut p, StreamerOptions { upgrade_quality: Some(true), ..Default::default() }, true);
    let (low, high) = (Quality::new(1280, 720, None), Quality::new(1920, 1080, None));
    let now = now_secs();
    quality_status(&mut p, false, now, low);
    quality_status(&mut p, true, now + 1, low);
    probed(&mut p, low);
    sent(&mut rx);
    quality_status(&mut p, true, now + 2, high);
    let cmds = sent(&mut rx);
    assert!(cmds.iter().any(|c| matches!(c, Command::StopRecording { id: 2 })), "{cmds:?}");
    assert!(p.rec.live.upgraded(2));
    quality_status(&mut p, false, now + 3, high);
    let cmds = sent(&mut rx);
    assert!(
        matches!(cmds.as_slice(), [Command::SetRecorderOverride { streamer_id: 2, args: Some(a) }, Command::StartRecording { id: 2 }] if a.contains("_part2")),
        "{cmds:?}"
    );
    quality_status(&mut p, true, now + 4, high);
    probed(&mut p, low);
    quality_status(&mut p, true, now + 5, high);
    assert!(!sent(&mut rx).iter().any(|c| matches!(c, Command::StopRecording { .. })));
}

#[test]
fn site_setting_applies_unless_the_streamer_overrides_it() {
    let _sb = Sandbox::new("policy-upgrade-inherit");
    let (low, high) = (Quality::new(1280, 720, None), Quality::new(1920, 1080, None));
    assert!(upgrade_stops(StreamerOptions::default(), low, low, high));
    assert!(!upgrade_stops(StreamerOptions { upgrade_quality: Some(false), ..Default::default() }, low, low, high));
}

#[test]
fn unarmed_recording_is_never_restarted() {
    let _sb = Sandbox::new("policy-upgrade-unarmed");
    let (low, high, higher) = (Quality::new(1280, 720, None), Quality::new(1920, 1080, None), Quality::new(2560, 1440, None));
    assert!(!upgrade_stops(StreamerOptions::default(), high, low, higher));
}

#[test]
fn intro_delay_holds_the_start_until_it_ends() {
    let _sb = Sandbox::new("policy-hold");
    let (mut p, mut rx) = bare_policy();
    one_streamer(&mut p, delay(15), true);
    live_status(&mut p, false, now_secs() - 600);
    assert!(sent(&mut rx).is_empty());
    assert!(p.rec.waiting.contains(&2));

    p.rec.settings.streamers[0].options.intro_delay_minutes = 5;
    p.rec.release_due_delays();
    assert!(matches!(sent(&mut rx).as_slice(), [Command::StartRecording { id: 2 }]));
    assert!(!p.rec.waiting.contains(&2));
}

#[test]
fn intro_delay_never_stops_a_running_recording() {
    let _sb = Sandbox::new("policy-running");
    let (mut p, mut rx) = bare_policy();
    one_streamer(&mut p, delay(15), true);
    live_status(&mut p, true, now_secs() - 60);
    assert!(sent(&mut rx).is_empty());
    assert!(p.rec.waiting.is_empty());
}

#[test]
fn disabled_streamer_is_stopped_and_not_started() {
    let _sb = Sandbox::new("policy-disabled");
    let (mut p, mut rx) = bare_policy();
    one_streamer(&mut p, StreamerOptions::default(), false);
    live_status(&mut p, true, now_secs());
    assert!(matches!(sent(&mut rx).as_slice(), [Command::StopRecording { id: 2 }]));
    live_status(&mut p, false, now_secs() + 60);
    assert!(sent(&mut rx).is_empty());
}
