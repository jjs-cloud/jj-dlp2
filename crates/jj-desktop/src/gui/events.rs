//! Applies what the policy layer reports to the application state.

use super::*;

impl App {
    pub(super) fn on_event(&mut self, ev: PolicyEvent) {
        // The board takes the live state; what follows is what only this window does with an event.
        self.board.apply(&ev);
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
            PolicyEvent::RecordingFiles(map) => self.recording_files = map,
            PolicyEvent::Engine(ev) => match ev {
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
                Event::Log(line) => self.push_log(line),
                Event::Output(tail) => {
                    for (id, lines) in tail.take() {
                        let log = self.output.entry(id).or_default();
                        for line in &lines {
                            log.push(line);
                        }
                    }
                }
                Event::StreamerStatus { .. }
                | Event::RecordingStarted { .. }
                | Event::StopRequested { .. }
                | Event::RecordingEnded { .. }
                | Event::SiteChecked { .. }
                | Event::StreamerIssue { .. }
                | Event::Checking(_)
                | Event::Waiting(_)
                | Event::Matched { .. }
                | Event::LiveProbe { .. } => {}
            },
            PolicyEvent::LiveSince(_)
            | PolicyEvent::Skipping(_)
            | PolicyEvent::LastLive(_)
            | PolicyEvent::Resolution(..)
            | PolicyEvent::Restarts(_)
            | PolicyEvent::Stalls(_)
            | PolicyEvent::Warnings(_)
            // Returns a task, so `update` handles it.
            | PolicyEvent::NotificationClicked(_) => {}
        }
    }

    /// Brings the window to the front, on the page the clicked notification is about.
    pub(super) fn on_notification_click(&mut self, page: Option<NotificationPage>) -> Task<Msg> {
        let tab = page.map(|page| match page {
            NotificationPage::Livestreams => Tab::Livestreams,
            NotificationPage::Posts => Tab::Posts,
        });
        // Going through `SetTab` does the usual cleanup; the tab already shown is left as it is.
        let switch = match tab {
            Some(tab) if tab != self.tab => self.update_inner(Msg::SetTab(tab)),
            _ => Task::none(),
        };
        // Restored first, as a minimized window cannot take focus.
        let show = window::latest().and_then(|id| window::minimize(id, false).chain(window::gain_focus(id)));
        Task::batch([switch, show])
    }

    pub(super) fn on_update_event(&mut self, ev: UpdateEvent) {
        self.updates.on_event(ev);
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
        if let Some(command) = self.global_drafts.sync(&self.settings, &s) {
            self.client.send(command);
        }
        self.site_form.sync(&self.settings, &s);
        self.streamer_form.sync(&self.settings, &s);
        self.priority.sync(&self.settings, &s);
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

/// The policy event receiver, handed to the one subscription that reads it.
#[derive(Clone)]
pub(super) struct EventSource(Arc<Mutex<Option<UnboundedReceiver<PolicyEvent>>>>);

impl EventSource {
    pub(super) fn new(events: UnboundedReceiver<PolicyEvent>) -> Self {
        EventSource(Arc::new(Mutex::new(Some(events))))
    }
}

/// Tells the subscription apart by the receiver it reads.
impl std::hash::Hash for EventSource {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        Arc::as_ptr(&self.0).hash(state);
    }
}

pub(super) fn engine_stream(source: &EventSource) -> impl Stream<Item = Msg> + use<> {
    let source = source.clone();
    iced::stream::channel(64, async move |mut out: iced::futures::channel::mpsc::Sender<Msg>| {
        let rx = source.0.lock().unwrap().take();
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
