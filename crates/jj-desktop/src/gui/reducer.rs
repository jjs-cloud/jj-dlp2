//! Applies each `Msg` to the application state.

use super::*;

impl App {
    pub(super) fn update(&mut self, msg: Msg) -> Task<Msg> {
        let label = update_label(&msg);
        let _t = crate::perf::timer(label, 30);
        let _p = crate::perf::update_phase(label);
        crate::perf::count("gui.update");
        self.update_inner(msg)
    }

    /// A one-line summary of what the window shows, for stall reports in perf.log.
    pub(super) fn perf_context(&self) -> String {
        format!(
            "tab={:?}/{:?} posts={} shown={} files_rows={} procs={} log_lines={} streamers={} size={}x{} minimized={}",
            self.tab,
            self.log_panel.tab,
            self.posts.board.posts.len(),
            self.posts.shown,
            self.files.rows.len(),
            self.processes.len(),
            self.log.len(),
            self.settings.streamers.len(),
            self.display_prefs.win_w as u32,
            self.display_prefs.win_h as u32,
            self.minimized
        )
    }

    pub(super) fn update_inner(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::PolicyBatch(events) => {
                for _ in &events {
                    crate::perf::count("gui.policy_events");
                }
                let mut clicked = None;
                for ev in events {
                    if matches!(ev, PolicyEvent::Update(UpdateEvent::Restarting)) {
                        return iced::exit();
                    }
                    if let PolicyEvent::NotificationClicked(page) = ev {
                        clicked = Some(page);
                    }
                    self.on_event(ev);
                }
                // Acted on after the batch, so the page shows what arrived with the click.
                if let Some(page) = clicked {
                    return self.on_notification_click(page);
                }
            }
            Msg::Anim(_) => {
                self.phase = (self.phase + 0.08) % 1.0;
                if let Some(task) = self.try_jump() {
                    return task;
                }
            }
            Msg::Tick(_) => {
                crate::perf::heartbeat();
                crate::engine::rates::tick();
                if crate::perf::enabled() {
                    crate::perf::set_context(self.perf_context());
                }
                self.now = now_secs();
                self.sync_watched();
                if !self.animating() {
                    self.phase = 0.25;
                }
                if let Some(task) = self.try_jump() {
                    return task;
                }
                let posts = self.disks_tick();
                if self.tab == Tab::Files {
                    return Task::batch([posts, self.files_tick()]);
                }
                if self.tab == Tab::Log && self.log_panel.tab == LogTab::Output {
                    return Task::batch([posts, self.logs.tick()]);
                }
                return posts;
            }
            Msg::SetTab(t) => {
                // Collapse all processes when leaving the Processes tab.
                if self.tab == Tab::Processes && t != Tab::Processes {
                    self.expanded_procs.clear();
                    self.expanded_tasks.clear();
                }
                if self.tab == Tab::Posts && t != Tab::Posts {
                    if let Some(command) = self.posts.mark_opened_viewed() {
                        self.client.send(command);
                    }
                    self.posts.reset_filters();
                }
                self.tab = t;
                self.sync_watched();
                self.streamer_form.streamer_settings = None;
                self.streamer_form.priority_menu = None;
                if t == Tab::Livestreams {
                    self.streamer_form.schedule_picker = None;
                    return iced::widget::operation::scroll_to(
                        livestreams_scroll_id(),
                        iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: 0.0 },
                    );
                }
                if t == Tab::Files {
                    self.files.on_enter();
                }
                if t == Tab::Log && self.log_panel.tab == LogTab::Output {
                    return Task::batch([self.logs.tick(), self.logs.restore_scroll()]);
                }
            }
            Msg::Files(m) => return self.files_update(m),
            Msg::Logs(m) => return self.logs_update(m),
            Msg::Posts(m) => return self.posts_update(m),
            Msg::Priority(m) => {
                let reply = self.priority.update(m, &self.settings, self.display_prefs.win_h);
                return self.act(reply);
            }
            Msg::Frequency(m) => return self.frequency_update(m),
            Msg::SetSettingsTab(w) => {
                self.settings_tab = w;
                if w == SettingsTab::WebUi {
                    self.web_panel.ip = crate::netinfo::local_ip();
                }
            }
            Msg::SetNotifyTab(w) => self.notify_tab = w,
            Msg::PickNotifySite(id) => self.notify_site = Some(id),
            Msg::PickNotifyPostSite(id) => self.notify_post_site = Some(id),
            Msg::LogPanel(msg) => self.log_panel.update(msg),
            Msg::SetLogTab(w) => {
                self.log_panel.tab = w;
                if w == LogTab::Output {
                    return Task::batch([self.logs.tick(), self.logs.restore_scroll()]);
                }
            }
            Msg::OpenConfigDir => self.client.send(PolicyCommand::OpenConfigDir),
            Msg::OpenRecording(id) => self.client.send(PolicyCommand::OpenRecording(id)),
            Msg::HoverUrl(id) => self.hovered_url = id,
            Msg::OpenUrl(url) => {
                if url.starts_with("http://") || url.starts_with("https://") {
                    if let Err(e) = open::that_detached(&url) {
                        self.note(format!("could not open {url}: {e}"));
                    }
                }
            }
            Msg::Recheck => self.client.send(PolicyCommand::Recheck),
            Msg::OpenSetup => self.setup_dismissed = false,
            Msg::CloseSetup => self.setup_dismissed = true,
            Msg::ClearWarnings => self.client.send(PolicyCommand::ClearWarnings),
            Msg::DismissWarning(id, chip) => self.client.send(PolicyCommand::DismissWarning(id, chip)),
            Msg::CopyText(text) => return iced::clipboard::write(text),
            Msg::Web(msg) => {
                if let Some(toggled) = self.web_panel.update(msg) {
                    self.send_web_config(toggled.unwrap_or(self.settings.web.enabled));
                }
            }
            Msg::SetSortItem(item) => {
                match item {
                    prefs::SortItem::LiveFirst(_) => self.live_first = !self.live_first,
                    prefs::SortItem::GroupBySite(_) => self.group_by_site = !self.group_by_site,
                    prefs::SortItem::Key(k) => self.sort_key = k,
                    prefs::SortItem::Divider => return Task::none(),
                }
                prefs::save_sort(self.live_first, self.group_by_site, self.sort_key, self.sort_asc);
            }
            Msg::ToggleSortDir => {
                self.sort_asc = !self.sort_asc;
                prefs::save_sort(self.live_first, self.group_by_site, self.sort_key, self.sort_asc);
            }
            Msg::SetCompact(on) => {
                self.compact = on;
                prefs::save_compact(on);
            }
            Msg::SetWrapOutput(on) => {
                self.wrap_output = on;
                prefs::save_wrap_output(on);
            }
            Msg::CopyOutput(id) => {
                if let Some(log) = self.output.get(&id) {
                    return iced::clipboard::write(log.text.clone());
                }
            }
            Msg::ToggleProc(id) => {
                if !self.expanded_procs.remove(&id) {
                    self.expanded_procs.insert(id);
                }
            }
            Msg::ToggleTask(id) => {
                if !self.expanded_tasks.remove(&id) {
                    self.expanded_tasks.insert(id);
                }
            }
            Msg::SetShowAllProcs(on) => {
                self.show_all_procs = on;
                self.sync_watched();
            }
            Msg::Updater(msg) => {
                if let Some(command) = self.updates.update(msg) {
                    self.client.send(command);
                }
            }
            Msg::SetLiveSiteOff(key, off) => self.client.send(PolicyCommand::SetLiveSiteOff { key, off }),
            Msg::SetPostsSiteOff(key, off) => self.client.send(PolicyCommand::SetPostsSiteOff { key, off }),
            Msg::StartFresh => {
                if crate::settings::load_problem().is_some() || crate::posts::load_problem().is_some() {
                    self.client.send(PolicyCommand::DiscardBrokenConfig);
                }
            }
            Msg::Disk(m) => self.disk_panel.update(m),
            Msg::Look(m) => return self.look_update(m),
            Msg::Window(m) => return self.window_update(m),
            Msg::General(m) => {
                let reply = self.global_drafts.update(m, &self.settings, &self.default_out);
                return self.act(reply);
            }
            Msg::Site(m) => {
                // The add-streamer dropdown must not keep pointing at a removed site.
                if let SiteMsg::RemoveSite(id) = m {
                    if self.streamer_form.add_site == Some(SiteTarget::Site(id)) {
                        self.streamer_form.add_site = None;
                    }
                }
                let reply = self.site_form.update(m, &self.settings);
                return self.act(reply);
            }
            Msg::Streamer(m) => {
                let adding = matches!(m, StreamerMsg::AddStreamer);
                let choice = if adding { self.add_choice() } else { None };
                let reply = self.streamer_form.update(m, &self.settings, choice);
                // The setup popup comes back for a streamer added after it was closed.
                if adding && !reply.commands.is_empty() {
                    self.setup_dismissed = false;
                }
                return self.act(reply);
            }
        }
        Task::none()
    }
}

/// Perf label naming the kind of message being handled.
fn update_label(msg: &Msg) -> &'static str {
    match msg {
        Msg::PolicyBatch(_) => "gui.update[policy]",
        Msg::Tick(_) => "gui.update[tick]",
        Msg::Anim(_) => "gui.update[anim]",
        Msg::Files(_) => "gui.update[files]",
        Msg::Logs(_) => "gui.update[logs]",
        Msg::Posts(_) => "gui.update[posts]",
        Msg::Priority(_) => "gui.update[priority]",
        Msg::Frequency(_) => "gui.update[frequency]",
        _ => "gui.update[other]",
    }
}
