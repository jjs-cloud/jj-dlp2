//! Live history, the history backfill and update messages.

use super::*;

impl Policy {
    pub(super) fn emit_files(&mut self) {
        self.stall.chips.sync(&self.files.stalled_streamers(), Instant::now());
        let snap = self.files.snapshot();
        if snap != self.recorders.last_files {
            self.recorders.last_files = snap.clone();
            self.emit(PolicyEvent::RecordingFiles(snap));
        }
    }

    /// Writes live.json and notifies front ends when the tracker changed.
    pub(super) fn flush_live(&mut self) {
        if self.live.take_dirty() {
            if let Err(e) = self.live.save() {
                self.log(format!("failed to save live.json: {e}"));
            }
        }
        if self.live.take_span_changed() {
            self.emit_live();
        }
        if self.live.take_last_live_changed() {
            self.emit_last_live();
        }
        if self.live.take_skips_changed() {
            self.emit_skips();
        }
    }

    pub(super) fn emit_live(&self) {
        self.emit(PolicyEvent::LiveSince(self.live.live_since()));
    }

    pub(super) fn emit_skips(&self) {
        self.emit(PolicyEvent::Skipping(self.live.skips()));
    }

    pub(super) fn emit_last_live(&self) {
        self.emit(PolicyEvent::LastLive(self.live.last_live()));
    }

    /// Starts the Twitch GQL lookup of missing last-live times, at most once per 24 hours.
    pub(super) fn start_backfill(&mut self) {
        if cfg!(test) {
            return;
        }
        let now = now_secs();
        if self.live.gql_checked_at().is_some_and(|at| now.saturating_sub(at) < gql::BACKFILL_EVERY_SECS) {
            return;
        }
        let targets: Vec<(StreamerId, String)> = self
            .settings
            .streamers
            .iter()
            .filter(|s| !self.live.has_last_live(s.id))
            .filter_map(|s| gql::login_from_url(&s.url).map(|login| (s.id, login)))
            .collect();
        if targets.is_empty() {
            return;
        }
        self.live.set_gql_checked_at(now);
        self.flush_live();
        let mut logins: Vec<String> = targets.iter().map(|(_, login)| login.clone()).collect();
        logins.sort();
        logins.dedup();
        let tx = self.jobs.gql.clone();
        tokio::task::spawn_blocking(move || {
            let _ = tx.send(GqlJob { targets, lookup: gql::fetch_last_broadcasts(&logins) });
        });
    }

    /// Stores the looked-up last-live times for streamers that still exist and have none.
    pub(super) fn on_gql_job(&mut self, job: GqlJob) {
        if let Some(e) = &job.lookup.error {
            self.log(e.clone());
        }
        let found: HashMap<StreamerId, u64> = job
            .targets
            .iter()
            .filter(|(id, _)| live::lookup(&self.settings, *id).is_some())
            .filter_map(|(id, login)| job.lookup.found.get(login).map(|at| (*id, *at)))
            .collect();
        let added = self.live.backfill(found);
        if added > 0 {
            self.log(format!("backfilled last-live time via Twitch GQL for {added} streamer(s)"));
        }
        self.flush_live();
    }

    /// Drops live records of streamers that no longer exist.
    pub(super) fn prune_live(&mut self) {
        let settings = &self.settings;
        self.live.retain(|id| live::lookup(settings, id).is_some());
        self.restarts.retain(|id| live::lookup(settings, id).is_some());
        self.stall.chips.retain(|id| live::lookup(settings, id).is_some());
        self.stall.restarts.retain(|id| live::lookup(settings, id).is_some());
        self.quick.retain(|id| live::lookup(settings, id).is_some());
        self.warnings.retain(|id| live::lookup(settings, id).is_some(), |id| settings.sites.iter().any(|s| s.id == id));
        self.gate.retain(|id| live::lookup(settings, id).is_some());
        self.statuses.retain(|id, _| live::lookup(settings, *id).is_some());
        self.waiting.retain(|id| live::lookup(settings, *id).is_some());
        self.evictions.stopping.retain(|id| live::lookup(settings, *id).is_some());
        self.evictions.notes.retain(|id, _| live::lookup(settings, *id).is_some());
        self.parts.splitter.retain(|id| live::lookup(settings, id).is_some());
        self.flush_live();
        self.flush_restarts();
        self.flush_warnings();
        self.flush_stalls();
    }

    pub(super) fn on_update_msg(&mut self, msg: UpdateMsg) {
        match msg {
            UpdateMsg::Checked { result: Err(e), .. } => self.log(e),
            UpdateMsg::Checked { result: Ok(Some(a)), .. } => {
                self.emit(PolicyEvent::Update(UpdateEvent::Available { version: a.version.clone(), is_rc: a.is_rc }));
                self.updater.available = Some(a);
            }
            UpdateMsg::Checked { manual, result: Ok(None) } => {
                if manual {
                    self.log(format!("jj-dlp v{} is up to date", update::CURRENT));
                }
                self.updater.available = None;
                self.emit(PolicyEvent::Update(UpdateEvent::NoUpdate));
            }
            UpdateMsg::Staged(Ok(staged)) => {
                self.log(format!("update v{} ready; restarting", staged.version));
                update::set_pending(staged);
                self.emit(PolicyEvent::Update(UpdateEvent::Restarting));
                self.begin_shutdown();
            }
            UpdateMsg::Staged(Err(e)) => {
                self.updater.installing = false;
                self.log(format!("update failed: {e}"));
                self.emit(PolicyEvent::Update(UpdateEvent::Failed(e)));
            }
        }
    }
}
