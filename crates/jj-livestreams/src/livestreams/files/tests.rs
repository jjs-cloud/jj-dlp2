use super::*;
use crate::api::ProcSample;

fn th() -> Thresholds {
    Thresholds {
        exists_grace: Duration::from_secs(60),
        growth_grace: Duration::from_secs(60),
        stall_window: Duration::from_secs(120),
        interval: Duration::from_secs(30),
    }
}

fn info(state: RecorderState, pids: &[u32]) -> ProcessInfo {
    ProcessInfo {
        id: 1,
        streamer_id: 2,
        streamer_name: "名前".into(),
        site_name: "Site".into(),
        state,
        uptime_secs: 0,
        root: None,
        ytdlp: None,
        has_bootloader: false,
        ffmpeg: pids
            .iter()
            .map(|pid| ProcSample { pid: *pid, name: "ffmpeg".into(), cpu_percent: 0.0, mem_bytes: 0 })
            .collect(),
        other: Vec::new(),
        last_line: String::new(),
        cmdline: String::new(),
    }
}

fn running(pids: &[u32]) -> ProcessInfo {
    info(RecorderState::Running, pids)
}

fn sidecar(items: &[(&str, &str)]) -> Vec<SidecarPath> {
    items.iter().map(|(tag, path)| SidecarPath { tag: tag.to_string(), path: PathBuf::from(path) }).collect()
}

/// A probe result with no stat.
fn probe(ffmpeg: Option<&str>, items: &[(&str, &str)]) -> JobResult {
    JobResult { ffmpeg_output: ffmpeg.map(PathBuf::from), sidecar: sidecar(items), stat: None }
}

/// A result whose paths agree on `/r/a.ts`, carrying a stat of `path`.
fn stat_of(path: &str, stat: Stat) -> JobResult {
    JobResult {
        ffmpeg_output: Some(PathBuf::from("/r/a.ts")),
        sidecar: sidecar(&[("BDP", "/r/a.ts")]),
        stat: Some((PathBuf::from(path), stat)),
    }
}

fn at(t0: Instant, secs: u64) -> Instant {
    t0 + Duration::from_secs(secs)
}

/// A tracker whose recording 1 agreed on `/r/a.ts` at `t0`, with no job in flight.
fn agreed(t0: Instant) -> FileTracker {
    let mut tr = FileTracker::default();
    assert!(tr.on_update(&running(&[10]), th(), t0).job.is_some());
    tr.on_job(1, probe(Some("/r/a.ts"), &[("BDP", "/r/a.ts")]), t0);
    assert_eq!(tr.trusted_path(1), Some(Path::new("/r/a.ts")));
    tr
}

#[test]
fn probing_needs_an_ffmpeg_process_and_repeats_every_two_seconds() {
    let t0 = Instant::now();
    let mut tr = FileTracker::default();
    assert!(tr.on_update(&running(&[]), th(), t0).job.is_none());
    let job = tr.on_update(&running(&[10]), th(), at(t0, 1)).job.expect("probe due");
    assert_eq!((job.streamer_id, job.pids, job.stat_path), (2, vec![10], None));
    assert!(tr.on_update(&running(&[10]), th(), at(t0, 2)).job.is_none());
    tr.on_job(1, probe(None, &[]), at(t0, 2));
    assert!(tr.on_update(&running(&[10]), th(), at(t0, 2)).job.is_none());
    assert!(tr.on_update(&running(&[10]), th(), at(t0, 3)).job.is_some());
}

#[test]
fn agrees_when_any_sidecar_form_matches_ffmpeg() {
    let t0 = Instant::now();
    let mut tr = FileTracker::default();
    tr.on_update(&running(&[10]), th(), t0);
    tr.on_job(1, probe(Some("/r/a.ts"), &[("BDP", "/r/other.ts"), ("BDN", "/r/a.ts")]), t0);
    assert_eq!(tr.trusted_path(1), Some(Path::new("/r/a.ts")));
}

#[test]
fn disagreement_becomes_a_silent_conflict_after_the_settle_time() {
    let t0 = Instant::now();
    let mut tr = FileTracker::default();
    tr.on_update(&running(&[10]), th(), t0);
    let mismatch = || probe(Some("/r/a.ts"), &[("BDP", "/r/b.ts")]);
    assert!(tr.on_job(1, mismatch(), t0).logs.is_empty());
    assert!(tr.on_job(1, mismatch(), at(t0, 4)).logs.is_empty());
    let up = tr.on_job(1, mismatch(), at(t0, 5));
    assert_eq!(up.logs.len(), 1);
    assert!(up.logs[0].starts_with("warning:") && up.logs[0].contains("disagree"), "{:?}", up.logs);
    assert_eq!(tr.trusted_path(1), None);
    assert!(tr.on_job(1, mismatch(), at(t0, 6)).logs.is_empty());
    assert!(tr.on_update(&running(&[10]), th(), at(t0, 60)).job.is_none());
    assert_eq!(tr.snapshot()[&1], RecordingFile { openable: false, stalled: false });
}

#[test]
fn a_late_sidecar_match_within_the_settle_time_still_agrees() {
    let t0 = Instant::now();
    let mut tr = FileTracker::default();
    tr.on_update(&running(&[10]), th(), t0);
    tr.on_job(1, probe(Some("/r/a.ts"), &[("BDP", "/r/b.ts")]), t0);
    tr.on_job(1, probe(Some("/r/a.ts"), &[("BDP", "/r/b.ts"), ("BDN", "/r/a.ts")]), at(t0, 2));
    assert_eq!(tr.trusted_path(1), Some(Path::new("/r/a.ts")));
}

#[test]
fn a_changed_ffmpeg_path_after_agreement_ends_in_conflict() {
    let t0 = Instant::now();
    let mut tr = agreed(t0);
    let moved = || probe(Some("/r/b.ts"), &[("BDP", "/r/a.ts")]);
    assert!(tr.on_job(1, moved(), at(t0, 30)).logs.is_empty());
    let up = tr.on_job(1, moved(), at(t0, 60));
    assert!(up.logs[0].contains("disagree"), "{:?}", up.logs);
    assert_eq!(tr.trusted_path(1), None);
}

#[test]
fn unverified_recording_logs_once() {
    let t0 = Instant::now();
    let mut tr = FileTracker::default();
    let p = running(&[]);
    assert!(tr.on_update(&p, th(), t0).logs.is_empty());
    assert_eq!(tr.on_update(&p, th(), at(t0, 120)).logs.len(), 1);
    assert!(tr.on_update(&p, th(), at(t0, 121)).logs.is_empty());
}

#[test]
fn stats_are_requested_once_per_interval() {
    let t0 = Instant::now();
    let mut tr = agreed(t0);
    let p = running(&[10]);
    let job = tr.on_update(&p, th(), at(t0, 1)).job.expect("stat due");
    assert_eq!(job.stat_path, Some(PathBuf::from("/r/a.ts")));
    assert!(tr.on_update(&p, th(), at(t0, 2)).job.is_none());
    tr.on_job(1, stat_of("/r/a.ts", Stat::Size(10)), at(t0, 2));
    assert!(tr.on_update(&p, th(), at(t0, 30)).job.is_none());
    assert!(tr.on_update(&p, th(), at(t0, 31)).job.is_some());
}

#[test]
fn stats_continue_after_ffmpeg_exits() {
    let t0 = Instant::now();
    let mut tr = agreed(t0);
    assert!(tr.on_update(&running(&[]), th(), at(t0, 1)).job.is_some());
}

#[test]
fn missing_file_stalls_only_after_the_exists_grace_and_a_live_check() {
    let t0 = Instant::now();
    let mut tr = agreed(t0);
    assert!(tr.on_job(1, stat_of("/r/a.ts", Stat::Missing), at(t0, 59)).probe_for.is_none());
    let up = tr.on_job(1, stat_of("/r/a.ts", Stat::Missing), at(t0, 60));
    assert_eq!(up.probe_for, Some(2));
    assert!(up.logs.is_empty());
    assert!(!tr.snapshot()[&1].stalled);
    let up = tr.on_probe(1, ProbeOutcome::Live);
    assert!(up.logs[0].contains("does not exist"), "{:?}", up.logs);
    assert!(tr.snapshot()[&1].stalled);
    tr.on_job(1, stat_of("/r/a.ts", Stat::Size(5)), at(t0, 70));
    assert_eq!(tr.snapshot()[&1], RecordingFile { openable: true, stalled: false });
}

#[test]
fn a_file_that_never_grows_is_checked_after_grace_plus_window() {
    let t0 = Instant::now();
    let mut tr = agreed(t0);
    tr.on_job(1, stat_of("/r/a.ts", Stat::Size(0)), at(t0, 1));
    assert!(tr.on_job(1, stat_of("/r/a.ts", Stat::Size(0)), at(t0, 120)).probe_for.is_none());
    assert_eq!(tr.on_job(1, stat_of("/r/a.ts", Stat::Size(0)), at(t0, 180)).probe_for, Some(2));
    assert!(!tr.snapshot()[&1].stalled);
    tr.on_probe(1, ProbeOutcome::Live);
    assert!(tr.snapshot()[&1].stalled);
}

#[test]
fn growth_resets_the_stall_window_and_recovery_is_logged() {
    let t0 = Instant::now();
    let mut tr = agreed(t0);
    let size = |n| stat_of("/r/a.ts", Stat::Size(n));
    tr.on_job(1, size(100), at(t0, 30));
    tr.on_job(1, size(200), at(t0, 90));
    tr.on_job(1, size(200), at(t0, 200));
    assert!(!tr.snapshot()[&1].stalled);
    assert_eq!(tr.on_job(1, size(200), at(t0, 210)).probe_for, Some(2));
    let up = tr.on_probe(1, ProbeOutcome::Live);
    assert!(up.logs[0].contains("no file growth"), "{:?}", up.logs);
    assert!(tr.snapshot()[&1].stalled);
    let up = tr.on_job(1, size(300), at(t0, 240));
    assert!(up.logs[0].contains("growing again"), "{:?}", up.logs);
    assert!(!tr.snapshot()[&1].stalled);
}

#[test]
fn growth_is_confirmed_once_and_a_stall_is_checked_and_flagged_once() {
    let t0 = Instant::now();
    let mut tr = agreed(t0);
    let size = |n| stat_of("/r/a.ts", Stat::Size(n));
    assert_eq!(tr.on_job(1, size(100), at(t0, 30)).confirmed_for, None);
    assert_eq!(tr.on_job(1, size(200), at(t0, 60)).confirmed_for, Some(2));
    assert_eq!(tr.on_job(1, size(300), at(t0, 90)).confirmed_for, None);
    assert_eq!(tr.on_job(1, size(300), at(t0, 200)).probe_for, None);
    assert_eq!(tr.on_job(1, size(300), at(t0, 215)).probe_for, Some(2));
    assert_eq!(tr.on_job(1, size(300), at(t0, 245)).probe_for, None);
    assert_eq!(tr.on_probe(1, ProbeOutcome::Live).stalled_for, Some(2));
    assert_eq!(tr.on_probe(1, ProbeOutcome::Live).stalled_for, None);
    assert_eq!(tr.on_job(1, size(300), at(t0, 275)).probe_for, None);
}

#[test]
fn a_stall_reports_its_reason_and_streamer_while_it_lasts() {
    let t0 = Instant::now();
    let mut tr = agreed(t0);
    let size = |n| stat_of("/r/a.ts", Stat::Size(n));
    tr.on_job(1, size(300), at(t0, 90));
    tr.on_job(1, size(300), at(t0, 215));
    assert!(tr.stalled_streamers().is_empty());
    let up = tr.on_probe(1, ProbeOutcome::Live);
    assert_eq!(up.stall_reason.as_deref(), Some("no file growth in 120s"));
    assert!(tr.stalled_streamers().contains(&2));
    tr.on_job(1, size(400), at(t0, 245));
    assert!(tr.stalled_streamers().is_empty());
}

#[test]
fn unreadable_file_counts_as_a_failure_after_the_grace() {
    let t0 = Instant::now();
    let mut tr = agreed(t0);
    let up = tr.on_job(1, stat_of("/r/a.ts", Stat::Failed("denied".into())), at(t0, 61));
    assert_eq!(up.probe_for, Some(2));
    let up = tr.on_probe(1, ProbeOutcome::Live);
    assert!(up.logs[0].contains("cannot read file: denied"), "{:?}", up.logs);
    assert!(tr.snapshot()[&1].stalled);
}

#[test]
fn a_stat_of_a_path_that_is_no_longer_trusted_is_ignored() {
    let t0 = Instant::now();
    let mut tr = agreed(t0);
    tr.on_job(1, stat_of("/r/old.ts", Stat::Size(5)), at(t0, 5));
    assert_eq!(tr.snapshot()[&1], RecordingFile { openable: false, stalled: false });
}

#[test]
fn checks_pause_while_stopping_and_the_stall_clears() {
    let t0 = Instant::now();
    let mut tr = agreed(t0);
    tr.on_job(1, stat_of("/r/a.ts", Stat::Missing), at(t0, 61));
    tr.on_probe(1, ProbeOutcome::Live);
    assert!(tr.snapshot()[&1].stalled);
    let up = tr.on_update(&info(RecorderState::Stopping, &[10]), th(), at(t0, 62));
    assert!(up.job.is_none());
    assert!(!tr.snapshot()[&1].stalled);
    assert!(tr.on_job(1, stat_of("/r/a.ts", Stat::Missing), at(t0, 63)).logs.is_empty());
}

#[test]
fn an_ended_stream_declares_no_stall_and_is_not_checked_again() {
    let t0 = Instant::now();
    let mut tr = agreed(t0);
    let size = |n| stat_of("/r/a.ts", Stat::Size(n));
    tr.on_job(1, size(300), at(t0, 90));
    assert_eq!(tr.on_job(1, size(300), at(t0, 215)).probe_for, Some(2));
    let up = tr.on_probe(1, ProbeOutcome::Ended);
    assert_eq!((up.ended_for, up.stalled_for), (Some(2), None));
    assert!(up.logs[0].contains("stream has ended") && up.logs[0].contains("no file growth"), "{:?}", up.logs);
    assert!(!tr.snapshot()[&1].stalled && tr.stalled_streamers().is_empty());
    let up = tr.on_job(1, size(300), at(t0, 245));
    assert!(up.probe_for.is_none() && up.logs.is_empty());
    tr.on_job(1, size(400), at(t0, 275));
    assert_eq!(tr.on_job(1, size(400), at(t0, 400)).probe_for, Some(2));
}

#[test]
fn a_failed_live_check_declares_the_stall() {
    let t0 = Instant::now();
    let mut tr = agreed(t0);
    tr.on_job(1, stat_of("/r/a.ts", Stat::Missing), at(t0, 61));
    let up = tr.on_probe(1, ProbeOutcome::Failed("boom".into()));
    assert_eq!(up.stalled_for, Some(2));
    assert!(up.logs[0].contains("boom") && up.logs[1].starts_with("warning:"), "{:?}", up.logs);
    assert!(tr.snapshot()[&1].stalled);
}

#[test]
fn a_late_live_check_after_growth_resumed_is_ignored() {
    let t0 = Instant::now();
    let mut tr = agreed(t0);
    let size = |n| stat_of("/r/a.ts", Stat::Size(n));
    tr.on_job(1, size(300), at(t0, 90));
    assert_eq!(tr.on_job(1, size(300), at(t0, 215)).probe_for, Some(2));
    tr.on_job(1, size(400), at(t0, 220));
    let up = tr.on_probe(1, ProbeOutcome::Live);
    assert!(up.stalled_for.is_none() && up.logs.is_empty());
    assert!(!tr.snapshot()[&1].stalled);
    assert!(tr.on_probe(9, ProbeOutcome::Live).stalled_for.is_none());
}

#[test]
fn remove_forgets_the_recording_and_names_its_streamer() {
    let t0 = Instant::now();
    let mut tr = agreed(t0);
    assert_eq!(tr.remove(1), Some(2));
    assert_eq!(tr.trusted_path(1), None);
    assert!(tr.snapshot().is_empty());
}
