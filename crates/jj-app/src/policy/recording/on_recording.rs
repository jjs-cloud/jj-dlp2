//! Decides which streamers record: priority, delays, schedules, skips, quick checks and quality upgrades.

use super::admission::{Action, Admission};
use super::*;

impl Recording {
    /// Looks up the file-check timing of the site a streamer belongs to.
    pub(in crate::policy) fn thresholds_for(&self, streamer_id: StreamerId) -> Option<Thresholds> {
        let streamer = self.settings.streamers.iter().find(|s| s.id == streamer_id)?;
        let site = self.settings.sites.iter().find(|s| s.id == streamer.site_id)?;
        Some(Thresholds::from_site(site))
    }

    /// Schedules the quick check for a streamer whose confirmed recording just ended, when quick check is on for it.
    pub(in crate::policy) fn schedule_quick_check(&mut self, id: StreamerId) {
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
    pub(in crate::policy) fn quick_check_tick(&mut self) {
        for id in self.quick.take_due(Instant::now()) {
            let Some(streamer) = self.settings.streamers.iter().find(|s| s.id == id) else { continue };
            let Some(site) = self.site_of(id) else { continue };
            let status = self.statuses.get(&id);
            let skip = !streamer.enabled
                || site.checking.paused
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
    pub(in crate::policy) fn upgrade_on(&self, id: StreamerId) -> bool {
        let Some(streamer) = self.settings.streamers.iter().find(|s| s.id == id) else { return false };
        self.site_of(id).is_some_and(|site| streamer.options.effective_upgrade_quality(site))
    }

    /// Restarts a recording once per live span when the stream now offers a higher quality than is being recorded.
    pub(in crate::policy) fn maybe_upgrade(&mut self, id: StreamerId) {
        let Some(streamer) = self.settings.streamers.iter().find(|s| s.id == id).cloned() else { return };
        let on = self.upgrade_on(id);
        let recording = self.statuses.get(&id).is_some_and(|s| s.recording);
        if !on || !recording || self.live.upgraded(id) || self.decision_for(&streamer) != Decision::Record {
            return;
        }
        let Some(up) = self.quality.upgrade(id) else { return };
        self.live.mark_upgraded(id);
        self.log(format!("{}: upgrading quality {} -> {}; restarting the recording", streamer.name, up.from, up.to));
        self.parts.splitter.cancel(id);
        self.engine.send(Command::StopRecording { id });
        self.flush_live();
    }

    /// Logs once for each streamer whose quality check is still unarmed after its window.
    pub(in crate::policy) fn quality_tick(&mut self) {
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
    pub(in crate::policy) fn recording_dir(&self, streamer_id: StreamerId) -> PathBuf {
        let site_id = self.settings.streamers.iter().find(|s| s.id == streamer_id).map(|s| s.site_id);
        let dir = site_id.map_or_else(|| layout::base_dir("", &self.settings.default_output_dir), |id| output_dir(&self.settings, id));
        let dir = PathBuf::from(dir);
        std::path::absolute(&dir).unwrap_or(dir)
    }

    /// The recording rules applied to the state as it is now.
    fn admission(&self) -> Admission<'_, impl Fn(StreamerId) -> Option<u64> + '_> {
        Admission {
            settings: &self.settings,
            statuses: &self.statuses,
            live_since: |id| self.live.span_start(id),
            now: now_secs(),
        }
    }

    /// Names of the streamers recording now that the priority order no longer lets record, other than `id`.
    pub(in crate::policy) fn evicted_by(&self, id: StreamerId) -> Vec<String> {
        self.admission().evicted_by(id)
    }

    /// The recording decision for a streamer right now.
    pub(in crate::policy) fn decision_for(&self, streamer: &Streamer) -> Decision {
        self.admission().decision_for(streamer)
    }

    /// Applies the recording decision to a streamer, then to the others it affects: recordings the priority order now stops and streamers waiting for a slot.
    pub(in crate::policy) fn reconcile(&mut self, id: StreamerId) {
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

    /// Tells the engine to shut down and stops the policy layer from starting or preparing recordings.
    pub(in crate::policy) fn begin_shutdown(&mut self) {
        self.shutting_down = true;
        self.engine.send(Command::Shutdown);
    }

    /// Starts a live streamer that should record and stops one that should not.
    pub(in crate::policy) fn apply_decision(&mut self, id: StreamerId) {
        if self.shutting_down {
            return;
        }
        let Some(streamer) = self.settings.streamers.iter().find(|s| s.id == id).cloned() else { return };
        let status = self.statuses.get(&id).copied().unwrap_or_default();
        let decision = self.decision_for(&streamer);
        let was_waiting = if admission::holds_back(decision, status) {
            !self.waiting.insert(id)
        } else {
            self.waiting.remove(&id)
        };
        match admission::action(decision, status) {
            Action::Start => {
                if was_waiting && self.notifier.gate.take_deferred(id) {
                    self.notifier.gate.clear_sent(id, Kind::Live);
                    self.notify_event(id, Kind::Live, 0);
                }
                self.prepare_part(id);
                self.engine.send(Command::StartRecording { id });
            }
            Action::Stop(reason) => {
                if reason == notify::NotRecordingReason::LowerPriority && self.evictions.first_stop(id) {
                    self.log(format!("Priority: stopped {} (lower priority)", streamer.name));
                }
                self.parts.splitter.cancel(id);
                self.engine.send(Command::StopRecording { id });
            }
            Action::Leave => {}
        }
    }

    /// Applies the recording decision to every streamer.
    pub(in crate::policy) fn reconcile_all(&mut self) {
        let ids: Vec<StreamerId> = self.settings.streamers.iter().map(|s| s.id).collect();
        for id in ids {
            self.apply_decision(id);
        }
    }

    /// Re-applies the decision to streamers held back by an intro delay or a full recording limit.
    pub(in crate::policy) fn release_due_delays(&mut self) {
        let ids: Vec<StreamerId> = self.waiting.iter().copied().collect();
        for id in ids {
            self.reconcile(id);
        }
    }

    /// Applies every schedule start or end that has come due.
    pub(in crate::policy) fn run_schedules(&mut self) {
        let now = chrono::Local::now().naive_local();
        let fired = schedule::take_due(&mut self.settings, now, |site| site.is_disabled());
        if fired.is_empty() {
            return;
        }
        for f in &fired {
            if f.changes {
                self.apply_enabled(f.id, f.enable);
                self.log(format!("Schedule: {} {}", if f.enable { "enabled" } else { "disabled" }, f.name));
            }
        }
        self.save();
        self.emit_settings();
        for f in fired {
            self.reconcile(f.id);
        }
    }

    /// Enables a streamer whose skipped stream has ended and logs it.
    pub(in crate::policy) fn resume_skipped(&mut self, id: StreamerId) {
        let name = self.streamer_name(id);
        if self.apply_enabled(id, true) {
            self.log(format!("{name}: skipped stream ended, enabled"));
            self.save();
            self.emit_settings();
        }
    }

    /// Enables each skipping streamer once its end-after countdown has run out and it is offline.
    pub(in crate::policy) fn skip_tick(&mut self) {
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
    pub(in crate::policy) fn resume_stale_skips(&mut self) {
        let stale: Vec<StreamerId> = self.live.skips().into_iter().filter(|id| self.live.span_start(*id).is_none()).collect();
        for id in stale {
            self.resume_skipped(id);
            self.reconcile(id);
        }
    }

    /// One second of the timers: delays, splits, quality checks, quick checks and skips.
    pub(in crate::policy) fn tick(&mut self) {
        self.release_due_delays();
        self.split_tick();
        self.quality_tick();
        self.quick_check_tick();
        self.skip_tick();
    }

    /// Switches a streamer on or off, saves, and checks it at once when it was just switched on.
    pub(in crate::policy) fn set_enabled(&mut self, id: StreamerId, enabled: bool) {
        let was = self.settings.streamers.iter().find(|s| s.id == id).is_some_and(|s| s.enabled);
        if self.apply_enabled(id, enabled) {
            self.save();
            self.emit_settings();
            self.reconcile(id);
            if enabled && !was {
                self.engine.send(Command::QuickCheck { id });
            }
        }
    }

    /// Pauses a live streamer until its current live span ends.
    pub(in crate::policy) fn skip_stream(&mut self, id: StreamerId) {
        if self.statuses.get(&id).is_some_and(|s| s.live) && !self.live.skipping(id) {
            let name = self.streamer_name(id);
            self.apply_enabled(id, false);
            self.live.skip(id);
            self.log(format!("{name}: skipping the current stream"));
            self.save();
            self.emit_settings();
            self.reconcile(id);
            self.flush_live();
        }
    }
}
