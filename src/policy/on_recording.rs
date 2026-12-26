//! Decides which streamers record: priority, delays, schedules, skips, quick checks and quality upgrades.

use super::*;

impl Policy {
    /// Looks up the file-check timing of the site a streamer belongs to.
    pub(super) fn thresholds_for(&self, streamer_id: StreamerId) -> Option<Thresholds> {
        let streamer = self.settings.streamers.iter().find(|s| s.id == streamer_id)?;
        let site = self.settings.sites.iter().find(|s| s.id == streamer.site_id)?;
        Some(Thresholds::from_site(site))
    }

    /// Schedules the quick check for a streamer whose confirmed recording just ended, when quick check is on for it.
    pub(super) fn schedule_quick_check(&mut self, id: StreamerId) {
        let Some(streamer) = self.settings.streamers.iter().find(|s| s.id == id) else { return };
        let Some(site) = self.site_of(id) else { return };
        if !streamer.options.effective_quick_check(site) {
            self.quick.cancel(id);
            return;
        }
        let delay = Duration::from_secs(site.quick_check_or_default());
        self.quick.on_exit(id, delay, Instant::now());
    }

    /// Sends each due quick check to the engine, unless the streamer no longer qualifies or the span's limit is reached.
    pub(super) fn quick_check_tick(&mut self) {
        for id in self.quick.take_due(Instant::now()) {
            let Some(streamer) = self.settings.streamers.iter().find(|s| s.id == id) else { continue };
            let Some(site) = self.site_of(id) else { continue };
            let status = self.statuses.get(&id);
            let skip = !streamer.enabled
                || site.paused
                || streamer.options.pause_checking
                || !streamer.options.effective_quick_check(site)
                || status.is_some_and(|s| s.recording || s.live);
            if skip {
                continue;
            }
            let name = streamer.name.clone();
            match self.quick.fire(id, self.live.span_start(id)) {
                Fire::Go(n) => {
                    self.log(format!("{name}: running a quick check to verify stream has ended ({n}/{})", quick::MAX_PER_SPAN));
                    self.engine.send(Command::QuickCheck { id });
                }
                Fire::Capped { first } => {
                    if first {
                        self.log(format!("{name}: quick check limit of {} reached for this live span", quick::MAX_PER_SPAN));
                    }
                }
            }
        }
    }

    /// True when upgrade-quality is on for the streamer, by its own setting or its site's.
    pub(super) fn upgrade_on(&self, id: StreamerId) -> bool {
        let Some(streamer) = self.settings.streamers.iter().find(|s| s.id == id) else { return false };
        self.site_of(id).is_some_and(|site| streamer.options.effective_upgrade_quality(site))
    }

    /// Restarts a recording once per live span when the stream now offers a higher quality than is being recorded.
    pub(super) fn maybe_upgrade(&mut self, id: StreamerId) {
        let Some(streamer) = self.settings.streamers.iter().find(|s| s.id == id).cloned() else { return };
        let on = self.upgrade_on(id);
        let recording = self.statuses.get(&id).is_some_and(|s| s.recording);
        if !on || !recording || self.live.upgraded(id) || self.decision_for(&streamer) != Decision::Record {
            return;
        }
        let Some(up) = self.quality.upgrade(id) else { return };
        self.live.mark_upgraded(id);
        self.log(format!("{}: upgrading quality {} -> {}; restarting the recording", streamer.name, up.from, up.to));
        self.chips.restarts.stopping(id);
        self.parts.splitter.cancel(id);
        self.engine.send(Command::StopRecording { id });
        self.flush_live();
    }

    /// Logs once for each streamer whose quality check is still unarmed after its window.
    pub(super) fn quality_tick(&mut self) {
        let on: HashSet<StreamerId> = self
            .settings
            .streamers
            .iter()
            .filter(|s| self.settings.sites.iter().any(|x| x.id == s.site_id && s.options.effective_upgrade_quality(x)))
            .map(|s| s.id)
            .collect();
        for u in self.quality.unarmed(Instant::now(), |id| on.contains(&id)) {
            let name = self.streamer_name(u.id);
            self.log(format!(
                "{name}: quality upgrade not armed: the stream reports {} but the recording is {}",
                u.stream, u.recording
            ));
        }
    }

    /// The absolute folder a streamer's recordings are written to.
    pub(super) fn recording_dir(&self, streamer_id: StreamerId) -> PathBuf {
        let site_id = self.settings.streamers.iter().find(|s| s.id == streamer_id).map(|s| s.site_id);
        let dir = site_id.map_or_else(|| layout::base_dir("", &self.settings.default_output_dir), |id| output_dir(&self.settings, id));
        let dir = PathBuf::from(dir);
        std::path::absolute(&dir).unwrap_or(dir)
    }

    /// Streamers that want a recording slot: enabled ones recording now, or live and past any intro delay.
    pub(super) fn wanting(&self) -> HashSet<StreamerId> {
        let now = now_secs();
        let wants = |s: &&Streamer| {
            let st = self.statuses.get(&s.id).copied().unwrap_or_default();
            s.enabled && (st.recording || (st.live && decision::decide(s, self.live.span_start(s.id), now) == Decision::Record))
        };
        self.settings.streamers.iter().filter(wants).map(|s| s.id).collect()
    }

    /// The streamers among `wanting` that the priority order and recording limit allow to record.
    pub(super) fn admitted(&self, wanting: &HashSet<StreamerId>) -> HashSet<StreamerId> {
        let order: Vec<priority::Ranked> = self.settings.streamers.iter().map(|s| (s.id, s.options.always_record)).collect();
        priority::admitted(&order, wanting, self.settings.max_recordings)
    }

    /// Names of the streamers recording now that the priority order no longer lets record, other than `id`.
    pub(super) fn evicted_by(&self, id: StreamerId) -> Vec<String> {
        let wanting = self.wanting();
        let admitted = self.admitted(&wanting);
        let recording = |s: &Streamer| self.statuses.get(&s.id).is_some_and(|st| st.recording);
        let out = |s: &&Streamer| s.id != id && wanting.contains(&s.id) && !admitted.contains(&s.id) && recording(s);
        self.settings.streamers.iter().filter(out).map(|s| s.name.clone()).collect()
    }

    /// The recording decision for a streamer right now.
    pub(super) fn decision_for(&self, streamer: &Streamer) -> Decision {
        let base = decision::decide(streamer, self.live.span_start(streamer.id), now_secs());
        let wanting = self.wanting();
        if base != Decision::Record || !wanting.contains(&streamer.id) || self.admitted(&wanting).contains(&streamer.id) {
            return base;
        }
        Decision::NotRecording(notify::NotRecordingReason::LowerPriority)
    }

    /// Applies the recording decision to a streamer, then to the others it affects: recordings the priority order now stops and streamers waiting for a slot.
    pub(super) fn reconcile(&mut self, id: StreamerId) {
        self.apply_decision(id);
        let affected: Vec<StreamerId> = self
            .settings
            .streamers
            .iter()
            .map(|s| s.id)
            .filter(|o| *o != id && (self.waiting.contains(o) || self.statuses.get(o).is_some_and(|st| st.recording)))
            .collect();
        for other in affected {
            self.apply_decision(other);
        }
    }

    /// Tells the engine to shut down and stops the policy from starting or preparing recordings.
    pub(super) fn begin_shutdown(&mut self) {
        self.shutting_down = true;
        if let Some(mut web) = self.web_server.host.take() {
            web.stop();
        }
        self.engine.send(Command::Shutdown);
    }

    /// Starts a live streamer that should record and stops one that should not.
    pub(super) fn apply_decision(&mut self, id: StreamerId) {
        if self.shutting_down {
            return;
        }
        let Some(streamer) = self.settings.streamers.iter().find(|s| s.id == id).cloned() else { return };
        let status = self.statuses.get(&id).copied().unwrap_or_default();
        let decision = self.decision_for(&streamer);
        let delayed = matches!(decision, Decision::NotRecording(reason) if reason.defers_notice());
        let was_waiting = if status.live && !status.recording && delayed {
            !self.waiting.insert(id)
        } else {
            self.waiting.remove(&id)
        };
        match decision {
            Decision::Record if status.live && !status.recording => {
                if was_waiting && self.notifier.gate.take_deferred(id) {
                    self.notifier.gate.clear_sent(id, Kind::Live);
                    self.notify_event(id, Kind::Live, 0);
                }
                self.prepare_part(id);
                self.engine.send(Command::StartRecording { id });
            }
            Decision::NotRecording(reason) if status.recording && !reason.only_delays_start() => {
                if reason == notify::NotRecordingReason::LowerPriority && self.evictions.first_stop(id) {
                    self.log(format!("Priority: stopped {} (lower priority)", streamer.name));
                }
                self.chips.restarts.stopping(id);
                self.parts.splitter.cancel(id);
                self.engine.send(Command::StopRecording { id });
            }
            _ => {}
        }
    }

    /// Applies the recording decision to every streamer.
    pub(super) fn reconcile_all(&mut self) {
        let ids: Vec<StreamerId> = self.settings.streamers.iter().map(|s| s.id).collect();
        for id in ids {
            self.apply_decision(id);
        }
    }

    /// Re-applies the decision to streamers held back by an intro delay or a full recording limit.
    pub(super) fn release_due_delays(&mut self) {
        let ids: Vec<StreamerId> = self.waiting.iter().copied().collect();
        for id in ids {
            self.reconcile(id);
        }
    }

    /// Applies every schedule start or end that has come due.
    pub(super) fn run_schedules(&mut self) {
        let now = chrono::Local::now().naive_local();
        let mut changed = Vec::new();
        for i in 0..self.settings.streamers.len() {
            let site_id = self.settings.streamers[i].site_id;
            if self.settings.sites.iter().any(|s| s.id == site_id && s.is_disabled()) {
                continue;
            }
            let st = &mut self.settings.streamers[i];
            let Some(due) = schedule::due(&st.options.schedule, &st.schedule_runs, now) else {
                continue;
            };
            if due.stamp_enable {
                st.schedule_runs.last_enable = Some(now);
            }
            if due.stamp_disable {
                st.schedule_runs.last_disable = Some(now);
            }
            let (id, was, name) = (st.id, st.enabled, st.name.clone());
            let want = due.edge == schedule::Edge::Enable;
            if was != want {
                self.apply_enabled(id, want);
                self.log(format!("Schedule: {} {name}", if want { "enabled" } else { "disabled" }));
            }
            changed.push(id);
        }
        if changed.is_empty() {
            return;
        }
        self.save();
        self.emit_settings();
        for id in changed {
            self.reconcile(id);
        }
    }

    /// Enables a streamer whose skipped stream has ended and logs it.
    pub(super) fn resume_skipped(&mut self, id: StreamerId) {
        let name = self.streamer_name(id);
        if self.apply_enabled(id, true) {
            self.log(format!("{name}: skipped stream ended, enabled"));
            self.save();
            self.emit_settings();
        }
    }

    /// Enables each skipping streamer once its end-after countdown has run out and it is offline.
    pub(super) fn skip_tick(&mut self) {
        let now = now_secs();
        let due: Vec<StreamerId> = self
            .live
            .skips()
            .into_iter()
            .filter(|id| self.statuses.get(id).is_some_and(|s| !s.live && !s.recording))
            .filter(|id| {
                let secs = live::lookup(&self.settings, *id).map(|(_, secs)| secs);
                secs.zip(self.live.last_live_at(*id)).is_some_and(|(secs, last)| now.saturating_sub(last) >= secs)
            })
            .collect();
        for id in due {
            self.live.end_span(id);
            self.chips.warnings.end_span(id);
            self.quality.end_span(id);
            self.resume_skipped(id);
            self.reconcile(id);
            self.flush_live();
        }
    }

    /// Enables streamers whose skipped stream ended while the app was closed.
    pub(super) fn resume_stale_skips(&mut self) {
        let stale: Vec<StreamerId> = self.live.skips().into_iter().filter(|id| self.live.span_start(*id).is_none()).collect();
        for id in stale {
            self.resume_skipped(id);
            self.reconcile(id);
        }
    }
}
