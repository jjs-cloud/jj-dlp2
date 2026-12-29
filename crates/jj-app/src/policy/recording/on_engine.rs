//! Reacts to what the engine and the file, probe and recorder workers report.

use super::check_rules::{announces_live, closed_by, quick_step, reached, QuickStep};
use super::*;

impl Recording {
    /// Feeds check results to the live tracker, then forwards the event.
    pub(in crate::policy) fn on_engine_event(&mut self, ev: Event) {
        if let Event::Matched { id, recorder, matches } = &ev {
            self.on_matches(*id, *recorder, matches);
            return;
        }
        match &ev {
            Event::StreamerStatus { id, status } => {
                self.statuses.insert(*id, *status);
                self.quality.on_check(*id, status.quality);
                self.quality.on_recording(*id, status.recording);
                if status.live && status.quality.is_none() && self.upgrade_on(*id) && self.quality.first_missing_quality(*id) {
                    let name = self.streamer_name(*id);
                    self.log(format!("{name}: quality upgrade inactive: the checker output has no video resolution"));
                }
                self.live.streamer_checked(*id, !status.check_failed);
                if let (Some(at), Some((_, secs))) = (status.last_checked, live::lookup(&self.settings, *id)) {
                    let first = self.notifier.gate.first_check(*id);
                    let on_launch = self.site_of(*id).is_some_and(|s| s.alerts.notify_on_launch);
                    let started = self.live.status(*id, at, status.live, secs);
                    if started {
                        self.notifier.gate.take_deferred(*id);
                    }
                    if announces_live(started, first, on_launch) {
                        self.notify_event(*id, Kind::Live, 0);
                    }
                }
                if !status.live && self.live.skipping(*id) && self.live.span_start(*id).is_none() {
                    self.resume_skipped(*id);
                }
                let closed = closed_by(status);
                if closed.pending_part {
                    self.parts.pending.remove(id);
                }
                if closed.recording {
                    self.evictions.recording_ended(*id);
                }
                if closed.span {
                    self.notifier.gate.take_held(*id);
                    self.chips.warnings.end_span(*id);
                    self.quality.end_span(*id);
                }
                self.reconcile(*id);
                self.maybe_upgrade(*id);
            }
            Event::RecordingStarted { id } => self.on_recording_changed(*id, true),
            Event::RecordingEnded { id } => self.on_recording_changed(*id, false),
            // Stopping the old part of a split does not end the recording on purpose.
            Event::StopRequested { id, recorder } => {
                if !self.parts.retiring.contains(recorder) {
                    self.chips.restarts.stopping(*id);
                }
            }
            Event::ProcessUpdate(p) => self.on_process_update(p),
            Event::LiveProbe { id, live } => self.on_live_probe(*id, live.clone()),
            Event::ProcessRemoved(id) => {
                self.recorders.exited(*id);
                self.log_hit_summary(*id);
                let exit = self.parts.recorder_exited(*id, Instant::now());
                let was_retiring = exit.was_retiring;
                if let Some((streamer_id, path)) = exit.rename {
                    self.rename_part_one(streamer_id, &path);
                }
                if let Some(step) = exit.step {
                    self.run_step(step);
                }
                if let Some(streamer_id) = self.files.remove(*id) {
                    if !self.recorders.records(streamer_id) {
                        if !was_retiring {
                            self.note_part_unused(streamer_id);
                        }
                        outpath::remove_sidecar(streamer_id);
                        self.emit(PolicyEvent::Resolution(streamer_id, None));
                    }
                }
                self.emit_files();
            }
            _ => {}
        }
        self.emit(PolicyEvent::Engine(ev));
    }

    /// Tells the restart tracker and the quick check that a streamer's recording started or ended.
    fn on_recording_changed(&mut self, id: StreamerId, started: bool) {
        let Some((_, end_after_secs)) = live::lookup(&self.settings, id) else { return };
        let enabled = self.settings.streamers.iter().any(|s| s.id == id && s.enabled);
        let before = self.chips.restarts.count(id);
        let span = self.live.span_start(id);
        let change = if started {
            self.chips.restarts.started(id, Duration::from_secs(end_after_secs), Instant::now(), span)
        } else {
            self.chips.restarts.ended(id, enabled, Instant::now())
        };
        if matches!(change, Change::Ended { .. }) && self.quick.is_armed(id) {
            self.live.stamp_live(id, now_secs());
            self.flush_live();
        }
        match quick_step(change) {
            QuickStep::Cancel => self.quick.cancel(id),
            QuickStep::Schedule => self.schedule_quick_check(id),
            QuickStep::Keep => {}
        }
        let after = self.chips.restarts.count(id);
        let threshold = self.site_of(id).map_or(1, |s| s.restart_threshold_or_default());
        if reached(before, after, threshold) {
            self.notify_event(id, Kind::Restarted, after);
        }
        self.flush_restarts();
    }

    /// Sends the live notification that was waiting for the file to be confirmed growing.
    pub(in crate::policy) fn on_growth_confirmed(&mut self, id: StreamerId) {
        let evicted = self.evictions.take_note(id);
        if !self.notifier.gate.take_held(id) {
            return;
        }
        let Some((st, site)) = self.notify_target(id, Kind::Live) else { return };
        let now = Instant::now();
        let cooldown = Duration::from_secs(site.notify_cooldown_or_default().saturating_mul(60));
        if self.notifier.gate.ready(id, Kind::Live, cooldown, now) {
            self.send_notification(&st, &site, Kind::Live, 0, LiveStatus::Confirmed, &evicted, now);
        }
    }

    /// Counts a recorder's pattern matches, logs the first of each kind per live span and notifies.
    pub(in crate::policy) fn on_matches(&mut self, id: StreamerId, recorder: RecorderId, matches: &Matches) {
        let settings = &self.settings;
        let site = settings.streamers.iter().find(|s| s.id == id).and_then(|st| settings.sites.iter().find(|x| x.id == st.site_id));
        let Some(site) = site else { return };
        let hits = self.chips.warnings.on_matches(id, self.live.span_start(id), site, matches);
        let name = self.streamer_name(id);
        let times = self.recorders.hits.entry(recorder).or_insert_with(|| warnings::HitTimes { streamer: id, ..Default::default() });
        times.interrupts.extend(matches.interrupts.at_secs.iter().copied());
        times.errors.extend(matches.errors.at_secs.iter().copied());
        for hit in hits {
            if hit.fresh {
                let at = crate::filemgr::jobs::fmt_hms(u32::try_from(hit.secs).unwrap_or(u32::MAX));
                self.log(format!("{name}: {}: {} at {at}", warnings::log_text(hit.kind), hit.pattern));
            }
            let kind = match hit.kind {
                WarnKind::Interrupt => Kind::Interrupt,
                WarnKind::Error => Kind::Error,
            };
            self.notify_event(id, kind, 0);
        }
    }

    /// Logs one message per kind listing when output patterns matched during a recorder that has ended.
    pub(in crate::policy) fn log_hit_summary(&mut self, recorder: RecorderId) {
        let Some(hits) = self.recorders.hits.remove(&recorder) else { return };
        let name = self.streamer_name(hits.streamer);
        let file = self.files.trusted_path(recorder).and_then(|p| p.file_name()).map(|n| format!("{} ", n.to_string_lossy())).unwrap_or_default();
        for (kind, times) in [("interrupts", &hits.interrupts), ("errors", &hits.errors)] {
            if !times.is_empty() {
                self.log(format!("{name}: {file}recording ended with {kind} detected at: {}", warnings::summarize(times)));
            }
        }
    }

    pub(in crate::policy) fn on_process_update(&mut self, p: &ProcessInfo) {
        if matches!(p.state, RecorderState::Starting | RecorderState::Running) {
            self.parts.splitter.on_running(p.streamer_id, p.id, Instant::now());
        }
        match (&p.state, &p.root) {
            (RecorderState::Exited(_), _) | (_, None) => {
                self.recorders.pids.remove(&p.id);
            }
            (_, Some(root)) => {
                self.recorders.pids.insert(p.id, (p.streamer_id, root.pid));
            }
        }
        let Some(th) = self.thresholds_for(p.streamer_id) else { return };
        let up = self.files.on_update(p, th, Instant::now());
        self.apply_file_update(p.id, up);
    }

    pub(in crate::policy) fn on_file_job(&mut self, m: FileJob) {
        let up = self.files.on_job(m.id, m.result, Instant::now());
        self.apply_file_update(m.id, up);
    }

    /// Logs the tracker's messages, starts a requested job on a blocking thread and publishes changes.
    pub(in crate::policy) fn apply_file_update(&mut self, id: RecorderId, up: files::Update) {
        if let Some(streamer_id) = up.probe_for {
            self.engine.send(Command::LiveProbe { id: streamer_id });
        }
        if let Some(streamer_id) = up.stalled_for {
            self.notify_event(streamer_id, Kind::Stalled, 0);
        }
        if let Some(streamer_id) = up.confirmed_for {
            self.quick.arm(streamer_id);
            self.on_growth_confirmed(streamer_id);
            self.commit_part_one(streamer_id, id);
            if let Some(step) = self.parts.splitter.on_confirmed(streamer_id, id) {
                self.run_step(step);
            }
        }
        if let Some(streamer_id) = up.confirmed_for {
            self.probe_resolution(id, streamer_id);
        }
        self.note_part_one_file(id);
        self.note_owner(id);
        for line in up.logs {
            self.log(line);
        }
        if let Some(streamer_id) = up.ended_for {
            self.on_stream_ended(streamer_id);
        }
        if let (Some(streamer_id), Some(reason)) = (up.stalled_for, up.stall_reason) {
            self.on_stall(streamer_id, &reason);
        }
        if let Some(job) = up.job {
            let cwd = self.recording_dir(job.streamer_id);
            let tx = self.jobs.files.clone();
            tokio::task::spawn_blocking(move || {
                let _ = tx.send(FileJob { id, result: files::run_job(&job, &cwd) });
            });
        }
        self.emit_files();
    }

    /// Hands a live check's answer to the streamer's recordings that were waiting for it.
    pub(in crate::policy) fn on_live_probe(&mut self, streamer_id: StreamerId, live: Result<bool, String>) {
        let outcome = match live {
            Ok(true) => files::ProbeOutcome::Live,
            Ok(false) => files::ProbeOutcome::Ended,
            Err(why) => files::ProbeOutcome::Failed(why),
        };
        for recorder in self.files.probing(streamer_id) {
            let up = self.files.on_probe(recorder, outcome.clone());
            self.apply_file_update(recorder, up);
        }
    }

    /// Stops a streamer's recorders once the live check found the stream over; they are not restarted.
    pub(in crate::policy) fn on_stream_ended(&mut self, id: StreamerId) {
        self.parts.splitter.cancel(id);
        self.engine.send(Command::StopRecording { id });
    }

    /// Counts a stall on the streamer's chip and, when its site allows, restarts the stalled recording up to the per-span limit.
    pub(in crate::policy) fn on_stall(&mut self, id: StreamerId, reason: &str) {
        let span = self.live.span_start(id);
        self.chips.stall.chips.on_stall(id, span);
        self.flush_stalls();
        if !self.site_of(id).is_some_and(|site| site.health.restart_stalled) {
            return;
        }
        let Some(streamer) = self.settings.streamers.iter().find(|s| s.id == id).cloned() else { return };
        let recording = self.statuses.get(&id).is_some_and(|s| s.recording);
        if !recording || self.decision_for(&streamer) != Decision::Record {
            return;
        }
        match self.chips.stall.restarts.fire(id, span) {
            Restart::Go(n) => {
                self.log(format!("{}: restarting stalled recording ({n}/{}): {reason}", streamer.name, stalls::MAX_RESTARTS_PER_SPAN));
                self.parts.splitter.cancel(id);
                self.engine.send(Command::StopRecording { id });
            }
            Restart::Capped { first } => {
                if first {
                    self.log(format!(
                        "{}: stalled recording restart limit of {} reached for this live span",
                        streamer.name,
                        stalls::MAX_RESTARTS_PER_SPAN
                    ));
                }
            }
        }
    }

    /// Runs ffprobe on the recording's file in the background and feeds its quality back to the policy loop.
    pub(in crate::policy) fn probe_resolution(&self, id: RecorderId, streamer_id: StreamerId) {
        let Some(path) = self.files.trusted_path(id).map(Path::to_path_buf) else { return };
        let tx = self.jobs.probes.clone();
        tokio::spawn(async move {
            let result = probe::quality(&path).await;
            let _ = tx.send(ProbeMsg { streamer_id, result });
        });
    }

    /// Shows a probed recording's quality or logs the probe failure, and feeds the upgrade tracker.
    pub(in crate::policy) fn on_probe(&mut self, m: ProbeMsg) {
        let ProbeMsg { streamer_id, result } = m;
        match result {
            Ok(q) => {
                self.emit(PolicyEvent::Resolution(streamer_id, Some(q)));
                self.quality.on_probe(streamer_id, q, Instant::now());
                self.maybe_upgrade(streamer_id);
            }
            Err(e) => {
                let name = self.streamer_name(streamer_id);
                if self.upgrade_on(streamer_id) && self.quality.first_probe_failure(streamer_id) {
                    self.log(format!("{name}: quality upgrade inactive: ffprobe could not read the recording"));
                }
                self.log(match e {
                    probe::ProbeError::NotFound => format!("{name}: ffprobe not found in PATH; resolution not shown"),
                    probe::ProbeError::Failed(why) => format!("{name}: ffprobe could not read the resolution: {why}"),
                });
            }
        }
    }
}
