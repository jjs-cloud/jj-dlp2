//! Starting and stopping recorders and following their health.

use super::*;

impl Engine {
    /// Clears a streamer's recording problem once a recorder runs healthily; resets session counters while offline.
    pub(super) fn refresh_health(&mut self, streamer_id: StreamerId) {
        let healthy = self
            .tracked
            .lock()
            .unwrap()
            .values()
            .any(|t| t.streamer_id == streamer_id && t.root_exit.is_none() && t.started.elapsed() >= HEALTHY_AFTER);
        if healthy {
            self.mark_healthy(streamer_id);
            return;
        }
        let live = self.states.get(&streamer_id).is_some_and(|s| s.live);
        if !live && !self.recording(streamer_id) {
            if let Some(h) = self.health.get_mut(&streamer_id) {
                h.last_exit = None;
            }
            self.session_notes.retain(|(id, _)| *id != streamer_id);
        }
    }

    pub(super) fn mark_healthy(&mut self, streamer_id: StreamerId) {
        let Some(h) = self.health.get_mut(&streamer_id) else { return };
        h.last_exit = None;
        if h.issue.take().is_some() {
            self.emit(Event::StreamerIssue { id: streamer_id, issue: None });
        }
    }

    /// Classifies a finished recorder: clean ends are healthy, known setup errors raise an issue, others are logged once and retried.
    pub(super) fn on_recorder_exit(&mut self, streamer_id: StreamerId, t: Tracked) {
        if t.stopping {
            return;
        }
        let code = t.root_exit.flatten();
        if code == Some(0) {
            self.mark_healthy(streamer_id);
            return;
        }
        let problem = diagnose::find_problem(&t.errors);
        let key = problem.as_ref().map_or_else(|| diagnose::describe_exit(code), |p| p.line.clone());
        let new_issue = problem.as_ref().filter(|p| p.hint.is_some()).map(Problem::summary);
        let repeat = {
            let h = self.health.entry(streamer_id).or_default();
            let repeat = h.last_exit.as_deref() == Some(key.as_str());
            h.last_exit = Some(key);
            if new_issue.is_some() {
                h.issue = new_issue.clone();
            }
            repeat
        };
        if new_issue.is_some() {
            self.emit(Event::StreamerIssue { id: streamer_id, issue: new_issue });
        }
        if !repeat {
            let detail = problem.map(|p| format!(": {}", p.log_text())).unwrap_or_default();
            self.log(format!(
                "{}: recording stopped unexpectedly ({}, after {}s){detail}",
                t.streamer_name,
                diagnose::describe_exit(code),
                t.started.elapsed().as_secs()
            ));
        }
    }

    pub(super) fn recording(&self, streamer_id: StreamerId) -> bool {
        self.recorders.values().any(|r| r.streamer_id == streamer_id)
    }

    pub(super) fn emit_status(&self, id: StreamerId) {
        if !self.settings.streamers.iter().any(|s| s.id == id) {
            return;
        }
        let st = self.states.get(&id);
        self.emit(Event::StreamerStatus {
            id,
            status: StreamerStatus {
                live: st.is_some_and(|s| s.live),
                recording: self.recording(id),
                last_checked: st.and_then(|s| s.last_checked),
                check_failed: st.is_some_and(|s| s.check_failed),
                quality: st.filter(|s| s.live).and_then(|s| s.entry.as_ref()).and_then(|e| e.quality),
            },
        });
    }

    /// Autonomous engines start or stop a streamer's recorders to match its enabled flag; managed engines do nothing.
    pub(super) fn follow_enabled(&mut self, streamer_id: StreamerId) {
        if self.control != Control::Autonomous {
            return;
        }
        if self.settings.streamers.iter().any(|s| s.id == streamer_id && s.enabled) {
            self.start_recording(streamer_id, false);
        } else {
            self.stop_streamer_recorders(streamer_id);
        }
    }

    /// Starts a recorder; `extra` allows one alongside the streamer's running recorders.
    pub(super) fn start_recording(&mut self, streamer_id: StreamerId, extra: bool) {
        if self.shutting_down || (!extra && self.recording(streamer_id)) {
            return;
        }
        let Some(streamer) = self.settings.streamers.iter().find(|s| s.id == streamer_id).cloned() else { return };
        let Some(entry) = self.states.get(&streamer_id).filter(|s| s.live).and_then(|s| s.entry.clone()) else {
            return;
        };
        let Some(site) = self.settings.sites.iter().find(|s| s.id == streamer.site_id).cloned() else { return };

        let out_dir = [site.recording.output_dir.trim(), self.settings.default_output_dir.trim()]
            .into_iter()
            .find(|d| !d.is_empty())
            .unwrap_or(".")
            .to_string();
        let url = if entry.webpage_url.is_empty() { streamer.url.clone() } else { entry.webpage_url.clone() };
        let template = self.recorder_overrides.get(&streamer_id).map_or_else(|| site.recorder_or_default(), String::as_str);
        let args = exepath::expand_yt_dlp_dir(template::expand(template, "url", &[url]));
        let log_path = |on: bool, kind: &str| on.then(|| logfile::stream_path(&site.name, &streamer.name, kind));
        let exe = exepath::resolve(site.exe_or_default());
        if let Some(note) = exe.note {
            self.log(note);
        }
        let id = self.alloc_recorder_id();
        let spec = RecorderSpec {
            id,
            streamer_id,
            streamer_name: streamer.name.clone(),
            site_name: site.name.clone(),
            exe: exe.exe,
            args,
            cwd: PathBuf::from(out_dir),
            log_stdout: log_path(streamer.options.log_stdout, "stdout"),
            log_stderr: log_path(streamer.options.log_stderr, "stderr"),
            internal: self.internal_tx.clone(),
            matcher: Matcher::of(&site),
            output: self.output.clone(),
        };
        match recorder::spawn_recorder(spec, &self.tracked) {
            Ok(handle) => {
                self.log(format!("recording started for {}", streamer.name));
                let first = !self.recording(streamer_id);
                self.recorders.insert(id, handle);
                self.emit_status(streamer_id);
                if first {
                    self.emit(Event::RecordingStarted { id: streamer_id });
                }
            }
            Err(e) => self.log(format!("could not record {}: {e}", streamer.name)),
        }
    }

    pub(super) fn stop_recorder(&mut self, id: RecorderId) {
        if let Some(h) = self.recorders.get_mut(&id) {
            let (streamer_id, first) = (h.streamer_id, h.stop_tx.is_some());
            recorder::request_stop(h, id, &self.tracked);
            if first {
                self.emit(Event::StopRequested { id: streamer_id, recorder: id });
            }
        }
    }

    pub(super) fn stop_streamer_recorders(&mut self, streamer_id: StreamerId) {
        let ids: Vec<RecorderId> =
            self.recorders.iter().filter(|(_, r)| r.streamer_id == streamer_id).map(|(id, _)| *id).collect();
        for id in ids {
            self.stop_recorder(id);
        }
    }
}
