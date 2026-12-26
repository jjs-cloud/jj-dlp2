//! Applies what the policy layer reports to the application state.

use super::*;

impl App {
    pub(super) fn on_event(&mut self, ev: PolicyEvent) {
        match ev {
            PolicyEvent::Settings(s) => self.on_settings(s),
            PolicyEvent::Web(status) => {
                self.web_panel.status = status;
                self.web_panel.ip = crate::netinfo::local_ip();
            }
            PolicyEvent::Posts(e) => self.posts_on_event(e),
            PolicyEvent::Log(line) => self.push_log(line),
            PolicyEvent::LogHistory(lines) => {
                self.log.extend(lines.into_iter().rev());
                self.log.truncate(self.log_panel.lines as usize);
            }
            PolicyEvent::Update(ev) => self.on_update_event(ev),
            PolicyEvent::LiveSince(map) => self.live_since = map,
            PolicyEvent::Skipping(set) => self.skipping = set,
            PolicyEvent::LastLive(map) => self.last_live = map,
            PolicyEvent::RecordingFiles(map) => self.recording_files = map,
            PolicyEvent::Resolution(id, size) => match size {
                Some(v) => {
                    self.resolutions.insert(id, v);
                }
                None => {
                    self.resolutions.remove(&id);
                }
            },
            PolicyEvent::Restarts(map) => self.restarts = map,
            PolicyEvent::Stalls(map) => self.stalls = map,
            PolicyEvent::Warnings(map) => self.warnings = map,
            PolicyEvent::Output(batch) => {
                for (id, lines) in batch {
                    let log = self.output.entry(id).or_default();
                    for line in &lines {
                        log.push(line);
                    }
                }
            }
            PolicyEvent::Engine(ev) => match ev {
                Event::StreamerStatus { id, status } => {
                    self.statuses.insert(id, status);
                }
                Event::SiteChecked { id, at, ok, problem } => {
                    self.checks.insert(id, CheckInfo { at, ok, problem });
                }
                Event::StreamerIssue { id, issue } => match issue {
                    Some(text) => {
                        self.issues.insert(id, text);
                    }
                    None => {
                        self.issues.remove(&id);
                    }
                },
                Event::Preflight(notices) => {
                    if notices.iter().any(|n| !self.notices.contains(n)) {
                        self.setup_dismissed = false;
                    }
                    self.notices = notices;
                }
                Event::ProcessUpdate(p) => {
                    self.processes.insert(p.id, p);
                }
                Event::ProcessRemoved(id) => {
                    self.processes.remove(&id);
                    self.recording_files.remove(&id);
                    self.expanded_procs.remove(&id);
                    self.output.remove(&id);
                }
                Event::Output { .. } | Event::LiveProbe { .. } => {}
                Event::Checking(ids) => self.checking = ids.into_iter().collect(),
                Event::Waiting(groups) => self.waiting = groups.into_iter().map(|g| ((g.site_id, g.priority), g.holder)).collect(),
                Event::Log(line) => self.push_log(line),
            },
        }
    }

    pub(super) fn on_update_event(&mut self, ev: UpdateEvent) {
        match ev {
            UpdateEvent::Config(cfg) => self.updates.config = cfg,
            UpdateEvent::Available { version, is_rc } => self.updates.info = Some(UpdateInfo { version, is_rc }),
            UpdateEvent::NoUpdate => {
                if self.updates.stage != UpdateStage::Installing {
                    self.updates.info = None;
                    self.updates.stage = UpdateStage::Idle;
                }
            }
            UpdateEvent::Downloading => self.updates.stage = UpdateStage::Installing,
            UpdateEvent::Failed(e) => {
                self.updates.error = Some(e);
                self.updates.stage = UpdateStage::Idle;
            }
            UpdateEvent::Restarting => {}
        }
    }

    /// Sends the typed web UI settings; a blank password keeps the saved one.
    pub(super) fn send_web_config(&mut self, enabled: bool) {
        let port = self.web_panel.port.trim().parse::<u16>().ok().filter(|p| *p > 0).unwrap_or(self.settings.web.port);
        let password = std::mem::take(&mut self.web_panel.pass);
        self.client.send(PolicyCommand::SetWebConfig {
            enabled,
            port,
            user: self.web_panel.user.trim().to_string(),
            new_password: (!password.is_empty()).then_some(password),
        });
    }

    pub(super) fn on_settings(&mut self, s: Settings) {
        self.disk_panel.dirty = true;
        if self.web_panel.port.is_empty() || self.web_panel.port == self.settings.web.port.to_string() {
            self.web_panel.port = s.web.port.to_string();
        }
        if self.web_panel.user == self.settings.web.user {
            self.web_panel.user = s.web.user.clone();
        }
        if self.global_drafts.out.is_empty() || self.global_drafts.out == self.settings.default_output_dir {
            self.global_drafts.out = s.default_output_dir.clone();
        }
        if self.global_drafts.video_player == self.settings.players.video {
            self.global_drafts.video_player = s.players.video.clone();
        }
        if self.global_drafts.image_player == self.settings.players.image {
            self.global_drafts.image_player = s.players.image.clone();
        }
        if self.global_drafts.ntfy == self.settings.notifications.ntfy_topic {
            self.global_drafts.ntfy = s.notifications.ntfy_topic.clone();
        }
        if !self.global_drafts.ntfy_seeded {
            self.global_drafts.ntfy_seeded = true;
            if s.notifications.ntfy_topic.trim().is_empty() {
                self.global_drafts.ntfy = notify::random_topic();
                let n = GlobalNotify { ntfy_topic: self.global_drafts.ntfy.clone(), ..s.notifications.clone() };
                self.client.send(PolicyCommand::SetGlobalNotify(n));
            }
        }
        self.drafts.retain(|id, _| *id == NEW_SITE_ID || s.sites.iter().any(|x| x.id == *id));
        for site in &s.sites {
            let old = self.settings.sites.iter().find(|o| o.id == site.id);
            let editing = match (self.drafts.get(&site.id), old) {
                (Some(d), Some(old)) => *d != SiteDraft::from_site(old),
                _ => false,
            };
            if !editing {
                self.drafts.insert(site.id, SiteDraft::from_site(site));
            }
        }
        self.streamer_drafts.retain(|id, _| s.streamers.iter().any(|x| x.id == *id));
        for st in &s.streamers {
            let old = self.settings.streamers.iter().find(|o| o.id == st.id);
            let editing = match (self.streamer_drafts.get(&st.id), old) {
                (Some(d), Some(old)) => d.differs_from(old),
                _ => false,
            };
            if !editing {
                self.streamer_drafts.insert(st.id, StreamerDraft::from_streamer(st));
            }
        }
        self.statuses.retain(|id, _| s.streamers.iter().any(|x| x.id == *id));
        self.checking.retain(|id| s.streamers.iter().any(|x| x.id == *id));
        self.waiting.retain(|(site_id, _), _| s.sites.iter().any(|x| x.id == *site_id));
        if self.streamer_settings.is_some_and(|id| !s.streamers.iter().any(|x| x.id == id)) {
            self.streamer_settings = None;
        }
        if self.priority_menu.is_some_and(|id| !s.streamers.iter().any(|x| x.id == id)) {
            self.priority_menu = None;
        }
        self.checks.retain(|id, _| s.sites.iter().any(|x| x.id == *id));
        self.issues.retain(|id, _| s.streamers.iter().any(|x| x.id == *id));
        self.priority_on_settings(&s);
        self.settings = s;
    }
}

/// Keeps only the newest process update for each recorder in a batch of events.
pub(super) fn coalesce(batch: Vec<PolicyEvent>) -> Vec<PolicyEvent> {
    let mut last: HashMap<RecorderId, usize> = HashMap::new();
    for (i, ev) in batch.iter().enumerate() {
        if let PolicyEvent::Engine(Event::ProcessUpdate(p)) = ev {
            last.insert(p.id, i);
        }
    }
    batch
        .into_iter()
        .enumerate()
        .filter(|(i, ev)| match ev {
            PolicyEvent::Engine(Event::ProcessUpdate(p)) => last.get(&p.id) == Some(i),
            _ => true,
        })
        .map(|(_, ev)| ev)
        .collect()
}

pub(super) fn engine_stream() -> impl Stream<Item = Msg> {
    iced::stream::channel(64, async |mut out: iced::futures::channel::mpsc::Sender<Msg>| {
        let rx = EVENTS.lock().unwrap().take();
        if let Some(mut rx) = rx {
            let mut batch = Vec::new();
            while rx.recv_many(&mut batch, 2048).await > 0 {
                // Let events pile up briefly so the window redraws a few times a second, not once per event.
                tokio::time::sleep(Duration::from_millis(100)).await;
                while batch.len() < 4096 {
                    match rx.try_recv() {
                        Ok(ev) => batch.push(ev),
                        Err(_) => break,
                    }
                }
                crate::perf::stream_received();
                let sent = Instant::now();
                if out.send(Msg::PolicyBatch(coalesce(std::mem::take(&mut batch)))).await.is_err() {
                    return;
                }
                crate::perf::stream_sent();
                if crate::perf::enabled() && sent.elapsed() >= Duration::from_millis(200) {
                    crate::perf::note(&format!("engine_stream send blocked {} ms (gui not taking messages)", sent.elapsed().as_millis()));
                }
            }
        }
        std::future::pending::<()>().await;
    })
}
