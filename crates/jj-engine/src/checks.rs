//! The checker workers and what their results mean for each streamer.

use super::*;

impl Engine {
    /// Marks streamers with paused checking that are not recording as offline, so a stale live state cannot start a recording.
    pub(super) fn clear_paused_states(&mut self) {
        let paused: Vec<StreamerId> = self.settings.streamers.iter().filter(|s| s.options.pause_checking).map(|s| s.id).collect();
        for id in paused {
            let recording = self.recording(id);
            let Some(st) = self.states.get_mut(&id).filter(|st| st.live && !recording) else { continue };
            st.live = false;
            st.entry = None;
            self.emit_status(id);
        }
    }

    /// Creates, updates and removes the per-site, per-priority workers to match the settings.
    pub(super) fn sync_workers(&mut self) {
        let wanted: HashSet<(SiteId, CheckPriority)> = self
            .settings
            .sites
            .iter()
            .flat_map(|site| CheckPriority::ALL.into_iter().map(move |p| (site.id, p)))
            .filter(|(site_id, p)| self.settings.streamers.iter().any(|s| s.site_id == *site_id && s.options.priority == *p))
            .collect();
        let before = self.checking.len();
        self.checking.retain(|(site_id, _), _| self.settings.sites.iter().any(|s| s.id == *site_id));
        if self.checking.len() != before {
            self.emit_checking();
        }
        self.started.retain(|key| wanted.contains(key));
        let before = self.waiting.len();
        self.waiting.retain(|key, _| wanted.contains(key));
        if self.waiting.len() != before {
            self.emit_waiting();
        }
        let stale: Vec<(SiteId, CheckPriority)> = self.workers.keys().copied().filter(|k| !wanted.contains(k)).collect();
        for key in stale {
            if let Some(w) = self.workers.remove(&key) {
                w.handle.abort();
            }
            self.clear_checking(key.0, Slot::Group(key.1));
        }
        for (site_id, priority) in wanted {
            let Some(site) = self.settings.sites.iter().find(|x| x.id == site_id) else { continue };
            let snap = self.snapshot_for(site, Slot::Group(priority));
            Self::sync_worker(&mut self.workers, (site_id, priority), snap, &self.checks, &self.internal_tx, self.first_start);
        }
        self.sync_live_workers();
    }

    /// Creates, updates and removes the live-lane workers of the sites that have a live check interval.
    pub(super) fn sync_live_workers(&mut self) {
        let wanted: HashSet<SiteId> = self
            .settings
            .sites
            .iter()
            .filter(|site| site.live_interval().is_some() && self.settings.streamers.iter().any(|s| s.site_id == site.id))
            .map(|site| site.id)
            .collect();
        let stale: Vec<SiteId> = self.live_workers.keys().copied().filter(|id| !wanted.contains(id)).collect();
        for id in stale {
            if let Some(w) = self.live_workers.remove(&id) {
                w.handle.abort();
            }
            self.clear_checking(id, Slot::Live);
        }
        for site_id in wanted {
            let Some(site) = self.settings.sites.iter().find(|x| x.id == site_id) else { continue };
            let snap = self.snapshot_for(site, Slot::Live);
            Self::sync_worker(&mut self.live_workers, site_id, snap, &self.checks, &self.internal_tx, self.first_start);
        }
    }

    /// Moves streamers between their priority worker and the live lane after their live state changed.
    pub(super) fn sync_live_lanes(&mut self) {
        if self.settings.sites.iter().any(|s| s.live_interval().is_some()) || !self.live_workers.is_empty() {
            self.sync_workers();
        }
    }

    /// Records the streamer a check is on now and tells the UI when the set of checked streamers changes.
    pub(super) fn on_check_progress(&mut self, site_id: SiteId, slot: Slot, url: Option<String>) {
        let id = url.and_then(|u| self.settings.streamers.iter().find(|s| s.site_id == site_id && s.url == u).map(|s| s.id));
        let changed = match id {
            Some(id) => self.checking.insert((site_id, slot), id) != Some(id),
            None => self.checking.remove(&(site_id, slot)).is_some(),
        };
        if changed {
            self.emit_checking();
        }
    }

    /// Forgets the streamer a finished check was on.
    pub(super) fn clear_checking(&mut self, site_id: SiteId, slot: Slot) {
        if self.checking.remove(&(site_id, slot)).is_some() {
            self.emit_checking();
        }
    }

    pub(super) fn emit_checking(&self) {
        let mut ids: Vec<StreamerId> = self.checking.values().copied().collect();
        ids.sort_unstable();
        ids.dedup();
        self.emit(Event::Checking(ids));
    }

    /// Records which group a priority check group is waiting on and tells the UI when the waiting groups change.
    pub(super) fn on_waiting(&mut self, site_id: SiteId, slot: Slot, holder: Option<String>) {
        let Slot::Group(priority) = slot else { return };
        let key = (site_id, priority);
        let changed = match holder {
            Some(h) => self.started.contains(&key) && self.workers.contains_key(&key) && self.waiting.insert(key, h.clone()).as_ref() != Some(&h),
            None => self.waiting.remove(&key).is_some(),
        };
        if changed {
            self.emit_waiting();
        }
    }

    pub(super) fn emit_waiting(&self) {
        let mut groups: Vec<GroupWait> =
            self.waiting.iter().map(|((site_id, priority), holder)| GroupWait { site_id: *site_id, priority: *priority, holder: holder.clone() }).collect();
        groups.sort_by_key(|g| (g.site_id, g.priority.rank()));
        self.emit(Event::Waiting(groups));
    }

    /// Pushes the snapshot to the worker stored under `key`, waking it only for site or priority changes, and spawns it when missing.
    pub(super) fn sync_worker<K: std::hash::Hash + Eq>(
        workers: &mut HashMap<K, SiteWorker>,
        key: K,
        snap: SiteSnapshot,
        checks: &checker::Checks,
        internal: &UnboundedSender<Internal>,
        start: crate::delay::Start,
    ) {
        match workers.get(&key) {
            Some(w) => {
                w.tx.send_if_modified(|cur| {
                    if *cur == snap {
                        return false;
                    }
                    let wake = needs_wake(cur, &snap);
                    *cur = snap;
                    wake
                });
            }
            None => {
                let w = checker::spawn_worker(snap, checks.clone(), internal.clone(), start);
                workers.insert(key, w);
            }
        }
    }

    /// A snapshot of the site's unpaused streamers in `slot`, checked together in one call.
    pub(super) fn snapshot_for(&self, site: &Site, slot: Slot) -> SiteSnapshot {
        let urls = self.group_streamers(site.id, slot).into_iter().map(|s| s.url).collect();
        let (priority, live) = match slot {
            Slot::Group(p) => (p, false),
            _ => (CheckPriority::High, true),
        };
        let mut site = site.clone();
        if let Some(args) = self.checker_overrides.get(&site.id) {
            site.tools.checker_args = args.clone();
        }
        SiteSnapshot { site, urls, priority, live }
    }

    /// The unpaused streamers a worker slot checks: one priority's offline streamers, or the live lane's live ones.
    pub(super) fn group_streamers(&self, site_id: SiteId, slot: Slot) -> Vec<Streamer> {
        let Some(site) = self.settings.sites.iter().find(|s| s.id == site_id) else { return Vec::new() };
        let lane = site.live_interval().is_some();
        let is_live = |s: &Streamer| lane && self.states.get(&s.id).is_some_and(|st| st.live);
        let streamers = self.settings.streamers.iter().filter(|s| s.site_id == site_id && !s.options.pause_checking);
        match slot {
            Slot::Group(priority) => streamers.filter(|s| s.options.priority == priority && !is_live(*s)).cloned().collect(),
            Slot::Live => streamers.filter(|s| is_live(*s)).cloned().collect(),
            Slot::Quick => Vec::new(),
        }
    }

    /// Applies a batched check of the streamers at `urls` and reports the site's checker problem.
    pub(super) fn on_check_result(&mut self, site_id: SiteId, urls: &[String], started: u64, at: u64, result: Result<CheckReport, String>) {
        let streamers: Vec<Streamer> = self
            .settings
            .streamers
            .iter()
            .filter(|s| s.site_id == site_id && !s.options.pause_checking && urls.contains(&s.url))
            .cloned()
            .collect();
        let report = match result {
            Ok(r) => r,
            Err(message) => {
                self.report_check(site_id, at, Some((message.clone(), message)));
                return;
            }
        };
        let problem = report.problem.as_ref().map(|p| (p.log_text(), p.summary()));
        self.report_check(site_id, at, problem);
        self.on_plugin_seen(site_id, report.plugin);
        let skipped = |s: &Streamer| report.stall.as_ref().is_some_and(|st| st.unchecked.contains(&s.url));
        if let Some(stall) = &report.stall {
            let name = self.site_name(site_id);
            let on = streamers.iter().find(|s| s.url == stall.url).map_or_else(|| stall.url.clone(), |s| s.name.clone());
            let missed = streamers.iter().filter(|s| skipped(s)).count();
            self.log(format!(
                "[{name}] checker stalled on {on} (no output for {}s): {missed} of {} streamers were not checked",
                checker::STALL_TIMEOUT.as_secs(),
                streamers.len()
            ));
        }
        let failed = failed_checks(&report, &streamers);
        let single = streamers.len() == 1;
        let stale: HashSet<StreamerId> = streamers
            .iter()
            .filter(|s| self.states.get(&s.id).and_then(|st| st.checked_start).is_some_and(|t| t > started))
            .map(|s| s.id)
            .collect();
        let mut matched = vec![false; report.entries.len()];
        for s in &streamers {
            let found = report.entries.iter().position(|e| e.matches(&s.url));
            if let Some(i) = found {
                matched[i] = true;
            }
            if stale.contains(&s.id) || skipped(s) {
                continue;
            }
            let state = self.states.entry(s.id).or_default();
            let was_live = state.live;
            state.live = found.is_some();
            state.entry = found.map(|i| report.entries[i].clone());
            state.last_checked = Some(at);
            state.checked_start = Some(started);
            state.check_failed = failed.contains(&s.id);
            if state.live && !was_live {
                self.log(format!("{} is live", s.name));
            }
        }
        // A lone streamer on a site can't be ambiguous, so accept any live entry for it.
        if single && !matched.is_empty() && !matched.iter().any(|m| *m) {
            let s = &streamers[0];
            if stale.contains(&s.id) || skipped(s) {
                return;
            }
            let state = self.states.entry(s.id).or_default();
            state.live = true;
            state.entry = Some(report.entries[0].clone());
        } else {
            for (i, m) in matched.iter().enumerate() {
                if !m {
                    self.log(format!("unmatched live entry: {}", report.entries[i].webpage_url));
                }
            }
        }
        for s in streamers.iter().filter(|s| !stale.contains(&s.id) && !skipped(s)) {
            self.refresh_health(s.id);
            self.follow_enabled(s.id);
            self.emit_status(s.id);
        }
    }

    /// Queues a one-streamer check; a streamer waits in its site's queue at most once.
    pub(super) fn queue_quick_check(&mut self, streamer_id: StreamerId) {
        let Some(site_id) = self.settings.streamers.iter().find(|s| s.id == streamer_id).map(|s| s.site_id) else { return };
        let queue = self.quick_queue.entry(site_id).or_default();
        if !queue.contains(&streamer_id) {
            queue.push_back(streamer_id);
        }
        self.pump_quick_checks(site_id);
    }

    /// Starts the next queued quick check for the site unless one is already running.
    pub(super) fn pump_quick_checks(&mut self, site_id: SiteId) {
        if self.shutting_down || self.quick_running.contains(&site_id) {
            return;
        }
        while let Some(id) = self.quick_queue.get_mut(&site_id).and_then(VecDeque::pop_front) {
            let Some(streamer) = self.settings.streamers.iter().find(|s| s.id == id).cloned() else { continue };
            let Some(site) = self.settings.sites.iter().find(|s| s.id == site_id) else { continue };
            let probe = self.probe_wanted.remove(&id);
            if site.checking.paused || streamer.options.pause_checking || (self.recording(id) && !probe) {
                if probe {
                    self.emit(Event::LiveProbe { id, live: Err("checking is paused".to_string()) });
                }
                continue;
            }
            let mut snap = self.snapshot_for(site, Slot::Group(streamer.options.priority));
            snap.urls = vec![streamer.url];
            if probe {
                self.probe_running.insert(id);
            }
            self.quick_running.insert(site_id);
            checker::spawn_quick_check(snap, self.checks.clone(), id, self.internal_tx.clone());
            return;
        }
    }

    /// Applies a one-streamer check to that streamer's state only; `label` names the check in the log.
    pub(super) fn on_streamer_check_result(&mut self, streamer_id: StreamerId, started: u64, at: u64, result: Result<CheckReport, String>, label: &str) {
        let Some(s) = self.settings.streamers.iter().find(|s| s.id == streamer_id).cloned() else { return };
        let report = match result {
            Ok(r) => r,
            Err(message) => {
                self.log(format!("{}: {label} failed: {message}", s.name));
                return;
            }
        };
        if report.stall.is_some() {
            self.log(format!("{}: {label} stalled (no output for {}s): streamer was not checked", s.name, checker::STALL_TIMEOUT.as_secs()));
            return;
        }
        let state = self.states.entry(s.id).or_default();
        if state.checked_start.is_some_and(|t| t > started) {
            return;
        }
        let failed = failed_checks(&report, std::slice::from_ref(&s)).contains(&s.id);
        let found = report.entries.iter().find(|e| e.matches(&s.url)).or(report.entries.first()).cloned();
        let was_live = state.live;
        state.live = found.is_some();
        state.entry = found;
        state.last_checked = Some(at);
        state.checked_start = Some(started);
        state.check_failed = failed;
        if state.live && !was_live {
            self.log(format!("{} is live", s.name));
        }
        self.refresh_health(s.id);
        self.follow_enabled(s.id);
        self.emit_status(s.id);
    }

    /// Applies a finished live probe to the streamer's state and reports whether it is live.
    pub(super) fn on_probe_result(&mut self, streamer_id: StreamerId, started: u64, at: u64, result: Result<CheckReport, String>) {
        let Some(s) = self.settings.streamers.iter().find(|s| s.id == streamer_id).cloned() else { return };
        let live = match &result {
            Err(message) => Err(message.clone()),
            Ok(r) if r.stall.is_some() => Err("the check stalled".to_string()),
            Ok(r) if failed_checks(r, std::slice::from_ref(&s)).contains(&s.id) => Err("the check failed".to_string()),
            Ok(r) => Ok(!r.entries.is_empty()),
        };
        if live.is_ok() {
            self.on_streamer_check_result(streamer_id, started, at, result, "live probe");
        }
        self.emit(Event::LiveProbe { id: streamer_id, live });
    }

    /// Marks a streamer offline and stops the recorder whose output said the stream is over.
    pub(super) fn on_post_live(&mut self, streamer_id: StreamerId, recorder: RecorderId) {
        if !self.recorders.contains_key(&recorder) {
            return;
        }
        let name = self.settings.streamers.iter().find(|s| s.id == streamer_id).map(|s| s.name.clone()).unwrap_or_default();
        self.log(format!("{name}: stream has ended (post-live), stopping recording"));
        if let Some(state) = self.states.get_mut(&streamer_id) {
            state.live = false;
            state.entry = None;
        }
        self.stop_recorder(recorder);
        self.emit_status(streamer_id);
    }

    /// Reports a check result, logging its problem only when it appears, changes or clears.
    pub(super) fn report_check(&mut self, site_id: SiteId, at: u64, problem: Option<(String, String)>) {
        let name = self.site_name(site_id);
        let key = problem.as_ref().map(|(log, _)| log.clone());
        if self.site_problems.get(&site_id) != key.as_ref() {
            match &key {
                Some(log) => self.log(format!("[{name}] checker problem: {log}")),
                None => self.log(format!("[{name}] checker problem cleared")),
            }
            match key {
                Some(k) => {
                    self.site_problems.insert(site_id, k);
                }
                None => {
                    self.site_problems.remove(&site_id);
                }
            }
        }
        self.emit(Event::SiteChecked { id: site_id, at, ok: problem.is_none(), problem: problem.map(|(_, summary)| summary) });
    }
}
