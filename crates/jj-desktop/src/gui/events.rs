//! Applies what the policy layer reports to the application state.

use super::*;
use crate::filemgr::{owners, scan};
use std::path::Path;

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
                Event::TaskProcesses(tasks) => self.on_tasks(tasks),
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

    /// Tells the engine whether the other processes are on screen, so they are only measured then.
    pub(super) fn sync_watched(&mut self) {
        let watched = self.show_all_procs && self.tab == Tab::Processes && !self.minimized;
        crate::procs::set_watched(watched);
        if !watched {
            self.tasks.clear();
        }
    }

    /// Takes the latest list of other processes, filling in the streamer or account and the site.
    fn on_tasks(&mut self, mut tasks: Vec<TaskProcess>) {
        // A list sent just before the toggle went off is dropped.
        if !crate::procs::watched() {
            return;
        }
        let mut lookup = None;
        for t in &mut tasks {
            let subject = &mut t.task.subject;
            match subject.urls.as_slice() {
                [] => {}
                [url] => {
                    let found = self.settings.streamers.iter().find(|s| s.url == *url);
                    subject.name = found.map(|s| s.name.clone());
                }
                many => subject.name = Some(format!("{} streamers", many.len())),
            }
            let Some(file) = subject.file.clone() else { continue };
            if subject.name.is_some() && subject.site.is_some() {
                continue;
            }
            let key = owners::key(&file);
            let post = self.posts.board.posts.iter().find(|p| p.file.as_deref().is_some_and(|f| owners::key(Path::new(f)) == key));
            let (name, site) = match post {
                Some(p) => (Some(p.account.clone()), self.posts.board.cfg.site(p.site_id).map(|s| s.name.clone())),
                None => {
                    let (stored, known, roots) = lookup.get_or_insert_with(|| {
                        (owners::snapshot(), owners::known_streamers(&self.settings), scan::settings_roots(&self.settings))
                    });
                    let absolute = std::path::absolute(&file).unwrap_or_else(|_| file.clone());
                    let root = roots.iter().find(|r| absolute.starts_with(&r.dir)).map_or(Path::new(""), |r| r.dir.as_path());
                    let who = owners::resolve(&absolute, root, stored, known);
                    (who.streamer, who.site)
                }
            };
            subject.name = subject.name.take().or(name);
            subject.site = subject.site.take().or(site);
        }
        self.tasks = tasks;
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

/// Keeps only the newest process update for each recorder, and the newest list of other processes, in a batch of events.
pub(super) fn coalesce(batch: Vec<PolicyEvent>) -> Vec<PolicyEvent> {
    let mut last: HashMap<RecorderId, usize> = HashMap::new();
    let last_tasks = batch.iter().rposition(|ev| matches!(ev, PolicyEvent::Engine(Event::TaskProcesses(_))));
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
            PolicyEvent::Engine(Event::TaskProcesses(_)) => last_tasks == Some(*i),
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
