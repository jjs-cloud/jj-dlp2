//! Handles the commands front ends send, and saves what they change.

use super::*;

impl Policy {
    /// Re-reads update.json (so hand edits apply) and checks for a release.
    pub(super) fn check_now(&mut self) {
        let cfg = update::load_config();
        if cfg != self.updater.config {
            self.updater.config = cfg;
            self.emit_update_config();
        }
        self.run_check(false);
    }

    /// Starts a background release check; `manual` checks run even when automatic ones are off.
    pub(super) fn run_check(&mut self, manual: bool) {
        if self.updater.installing || cfg!(test) {
            return;
        }
        if !self.updater.config.enabled && !manual {
            if self.updater.available.take().is_some() {
                self.emit(PolicyEvent::Update(UpdateEvent::NoUpdate));
            }
            return;
        }
        let include_rc = self.updater.config.include_rc;
        let tx = self.updater.tx.clone();
        tokio::task::spawn_blocking(move || {
            let _ = tx.send(UpdateMsg::Checked { manual, result: update::check(include_rc) });
        });
    }

    /// Starts downloading the available update in the background.
    pub(super) fn install_update(&mut self) {
        let Some(a) = self.updater.available.clone() else {
            return;
        };
        if self.updater.installing {
            return;
        }
        self.updater.installing = true;
        self.emit(PolicyEvent::Update(UpdateEvent::Downloading));
        self.log(format!("downloading update v{}", a.version));
        let tx = self.updater.tx.clone();
        tokio::task::spawn_blocking(move || {
            let _ = tx.send(UpdateMsg::Staged(update::download(&a)));
        });
    }

    /// Writes an enabled/disabled marker to a streamer's log files for each toggled stream with a running recorder.
    pub(super) fn mark_log_toggles(&self, id: StreamerId, old: &StreamerOptions, new: &StreamerOptions) {
        let Some(streamer) = self.settings.streamers.iter().find(|s| s.id == id) else { return };
        let Some(site) = self.settings.sites.iter().find(|s| s.id == streamer.site_id) else { return };
        let pids: Vec<u32> = self.recorders.pids.values().filter(|(sid, _)| *sid == id).map(|(_, pid)| *pid).collect();
        let streams = [("stdout", old.log_stdout, new.log_stdout), ("stderr", old.log_stderr, new.log_stderr)];
        for (kind, _, now) in streams.into_iter().filter(|(_, was, now)| was != now) {
            let path = logfile::stream_path(&site.name, &streamer.name, kind);
            for pid in &pids {
                let text = if now { format!("logging enabled (pid {pid})") } else { "logging disabled".to_string() };
                logfile::line(&path, &text);
            }
        }
    }

    pub(super) fn alloc_id(&mut self) -> u64 {
        let id = self.settings.next_id;
        self.settings.next_id += 1;
        id
    }

    /// Writes the config files; returns false (and logs) if the write failed.
    pub(super) fn save(&self) -> bool {
        match settings::save(&self.settings) {
            Ok(()) => true,
            Err(e) => {
                self.log(format!("failed to save settings: {e}"));
                false
            }
        }
    }

    /// Switches a streamer on or off in memory, releasing its recording state when switched off; false if it is unknown.
    pub(super) fn apply_enabled(&mut self, id: StreamerId, enabled: bool) -> bool {
        let Some(s) = self.settings.streamers.iter_mut().find(|s| s.id == id) else {
            return false;
        };
        s.enabled = enabled;
        if !enabled {
            self.restarts.stopping(id);
            self.gate.take_held(id);
        } else if self.live.unskip(id) {
            self.flush_live();
        }
        true
    }

    /// Saves the config files, tells the engine to reload them, pushes a snapshot and re-applies recording decisions.
    pub(super) fn commit(&mut self) {
        if self.save() {
            self.engine.send(Command::Reload);
            self.sync_overrides();
        }
        self.emit_settings();
        self.reconcile_all();
    }

    /// Adds a streamer to a site and commits; false when nothing was added.
    pub(super) fn add_streamer(&mut self, site_id: SiteId, name: String, username: String) -> bool {
        let username = username.to_lowercase();
        let Some(site) = self.settings.sites.iter().find(|s| s.id == site_id) else {
            return false;
        };
        if username.trim().trim_start_matches('@').is_empty() {
            return false;
        }
        if site.url_template.trim().is_empty() {
            self.log(format!("Set a URL template for {} before adding streamers", site.name));
            return false;
        }
        let url = build_url(&site.url_template, &username);
        // Read before `alloc_id` borrows `self` mutably.
        let priority = site.new_priority;
        if self.settings.streamers.iter().any(|s| s.site_id == site_id && s.url == url) {
            self.log(format!("{url} is already monitored"));
            return false;
        }
        let name = if name.trim().is_empty() { derive_name(&url) } else { name.trim().to_string() };
        let id = self.alloc_id();
        self.log(format!("Added streamer {name}"));
        self.settings.streamers.push(Streamer {
            id,
            site_id,
            name,
            url,
            enabled: true,
            options: StreamerOptions { priority, log_stdout: self.settings.log_new, log_stderr: self.settings.log_new, ..StreamerOptions::default() },
            schedule_runs: Default::default(),
        });
        self.commit();
        true
    }

    pub(super) fn handle(&mut self, cmd: PolicyCommand) {
        match cmd {
            PolicyCommand::RequestSnapshot => {
                self.posts.emit_snapshot();
                self.emit_settings();
                self.emit_update_config();
                self.emit_live();
                self.emit_skips();
                self.emit_last_live();
                self.emit_restarts();
                self.emit_warnings();
                self.emit_stalls();
                self.emit(PolicyEvent::Web(self.web_server.status.clone()));
                if let Some(a) = &self.updater.available {
                    self.emit(PolicyEvent::Update(UpdateEvent::Available { version: a.version.clone(), is_rc: a.is_rc }));
                }
            }
            PolicyCommand::AddSite(n) => {
                let id = self.alloc_id();
                let mut site = n.into_site(id);
                site.site_key = key_for_name(&site.name);
                self.settings.sites.push(site);
                self.commit();
            }
            PolicyCommand::UpdateSite(site) => {
                if let Some(slot) = self.settings.sites.iter_mut().find(|s| s.id == site.id) {
                    let site_key = if slot.site_key.is_empty() { key_for_name(&site.name) } else { slot.site_key.clone() };
                    let old_template = slot.url_template.clone();
                    *slot = Site { site_key, ..site };
                    retarget_streamers(&mut self.settings.streamers, slot, &old_template);
                    self.commit();
                }
            }
            PolicyCommand::RemoveSite(id) => {
                if self.settings.sites.iter().any(|s| s.id == id && s.key().is_none()) {
                    self.settings.streamers.retain(|s| s.site_id != id);
                    self.settings.sites.retain(|s| s.id != id);
                    self.commit();
                    self.prune_live();
                }
            }
            PolicyCommand::SwapSites(a, b) => {
                let sites = &mut self.settings.sites;
                if let (Some(i), Some(j)) = (sites.iter().position(|s| s.id == a), sites.iter().position(|s| s.id == b)) {
                    sites.swap(i, j);
                    self.commit();
                }
            }
            PolicyCommand::AddStreamer { site_id, name, username } => {
                self.add_streamer(site_id, name, username);
            }
            PolicyCommand::AddStreamerToPreset { preset, name, username } => {
                if preset.is_disabled() || username.trim().trim_start_matches('@').is_empty() {
                    return;
                }
                let template = new_site(preset);
                let key = preset.site_key().map(|k| k.slug()).unwrap_or_default();
                let existing = self.settings.sites.iter().find(|s| !key.is_empty() && s.site_key == key).map(|s| s.id);
                let (site_id, created) = match existing {
                    Some(id) => (id, false),
                    None => {
                        let id = self.alloc_id();
                        self.settings.sites.push(Site { site_key: key.to_string(), ..template.into_site(id) });
                        (id, true)
                    }
                };
                if !self.add_streamer(site_id, name, username) && created {
                    self.commit();
                }
            }
            PolicyCommand::RemoveStreamer(id) => {
                if self.settings.streamers.iter().any(|s| s.id == id) {
                    let name = self.streamer_name(id);
                    self.log(format!("Removed streamer {name}"));
                }
                self.settings.streamers.retain(|s| s.id != id);
                self.commit();
                self.prune_live();
            }
            PolicyCommand::SetStreamerEnabled { id, enabled } => {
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
            PolicyCommand::SkipStream(id) => {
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
            PolicyCommand::SetStreamerOptions { id, options } => {
                if let Some(s) = self.settings.streamers.iter_mut().find(|s| s.id == id) {
                    let options = StreamerOptions { always_record: s.options.always_record, ..options };
                    let old = std::mem::replace(&mut s.options, options.clone());
                    self.mark_log_toggles(id, &old, &options);
                    self.commit();
                    self.run_schedules();
                }
            }
            PolicyCommand::SetStreamerName { id, name } => {
                if let Some(s) = self.settings.streamers.iter_mut().find(|s| s.id == id) {
                    let name = name.trim();
                    s.name = if name.is_empty() { derive_name(&s.url) } else { name.to_string() };
                    self.commit();
                }
            }
            PolicyCommand::SetPriority { order, always, max } => {
                let rank = |id: StreamerId| order.iter().position(|o| *o == id).unwrap_or(usize::MAX);
                self.settings.streamers.sort_by_key(|s| rank(s.id));
                for s in &mut self.settings.streamers {
                    s.options.always_record = always.contains(&s.id);
                }
                self.settings.max_recordings = max.filter(|m| *m > 0);
                self.commit();
            }
            PolicyCommand::SetGlobalOutputDir(dir) => {
                let dir = dir.trim();
                self.settings.default_output_dir = if dir.is_empty() { settings::default_output_dir() } else { dir.to_string() };
                self.posts.set_global_dir(&self.settings.default_output_dir);
                self.commit();
            }
            PolicyCommand::SetGlobalNotify(n) => {
                self.settings.notifications = GlobalNotify { ntfy_topic: n.ntfy_topic.trim().to_string(), ..n };
                self.posts.set_global_notify(&self.settings.notifications);
                self.commit();
            }
            PolicyCommand::SetStartupDelay(d) => {
                self.settings.startup_delay = d;
                self.commit();
            }
            PolicyCommand::SetGlobalPlayers(p) => {
                self.settings.players = Players { video: p.video.trim().to_string(), image: p.image.trim().to_string() };
                self.posts.set_global_players(&self.settings.players);
                self.commit();
            }
            PolicyCommand::SetLogNew(on) => {
                self.settings.log_new = on;
                self.posts.set_log_new(on);
                self.commit();
            }
            PolicyCommand::SetLiveSiteOff { key, off } => {
                let name = new_site(Preset::from_key(key)).name;
                if let Err(e) = crate::disabled::set_live(key, off) {
                    self.log(format!("Cannot save disabled_sites.json: {e}"));
                }
                self.log(format!("Livestreams site {name} switched {}", if off { "off" } else { "on" }));
                self.commit();
            }
            PolicyCommand::SetPostsSiteOff { key, off } => {
                let name = posts::Preset::from_key(key).label();
                if let Err(e) = crate::disabled::set_posts(key, off) {
                    self.log(format!("Cannot save disabled_sites.json: {e}"));
                }
                self.log(format!("Posts site {name} switched {}", if off { "off" } else { "on" }));
                self.posts.emit_snapshot();
                self.engine.send(Command::ToolNeedsChanged(posts::tool_needs(self.posts.sites())));
            }
            PolicyCommand::OpenConfigDir => {
                let dir = settings::config_dir();
                let _ = std::fs::create_dir_all(&dir);
                if let Err(e) = open::that_detached(&dir) {
                    self.log(format!("could not open {}: {e}", dir.display()));
                }
            }
            PolicyCommand::OpenRecording(id) => self.open_recording(id),
            PolicyCommand::TestNotification { site_name, targets, folder } => {
                let msg = Message {
                    title: "jj-dlp test notification".to_string(),
                    body: format!("{site_name}: notifications are working"),
                    click: None,
                };
                self.log(format!("sending test notification for {site_name}"));
                self.dispatch_notification(msg, targets, true, Some(folder));
            }
            PolicyCommand::Recheck => self.engine.send(Command::Recheck),
            PolicyCommand::ClearWarnings => {
                self.restarts.clear();
                self.flush_restarts();
                self.warnings.clear();
                self.flush_warnings();
                self.stall.chips.clear();
                self.flush_stalls();
            }
            PolicyCommand::DismissWarning(id, chip) => match chip {
                WarningChip::Restarted => {
                    self.restarts.clear_one(id);
                    self.flush_restarts();
                }
                WarningChip::Interrupt | WarningChip::Error => {
                    let kind = if chip == WarningChip::Interrupt { warnings::WarnKind::Interrupt } else { warnings::WarnKind::Error };
                    self.warnings.clear_kind(id, kind);
                    self.flush_warnings();
                }
                WarningChip::Stalled => {
                    self.stall.chips.clear_one(id);
                    self.flush_stalls();
                }
            },
            PolicyCommand::CheckForUpdate => self.run_check(true),
            PolicyCommand::InstallUpdate => self.install_update(),
            PolicyCommand::DiscardBrokenConfig => {
                settings::resume_saving();
                self.posts.resume_saving();
                self.log("replacing the broken config; the old files are kept as .bad copies".to_string());
                self.commit();
            }
            PolicyCommand::SetUpdateConfig(cfg) => {
                if let Err(e) = update::save_config(&cfg) {
                    self.log(format!("failed to save update.json: {e}"));
                }
                self.updater.config = cfg;
                self.emit_update_config();
                self.run_check(false);
            }
            PolicyCommand::Posts(cmd) => {
                let setup = matches!(
                    cmd,
                    posts::PostsCommand::AddSite(_)
                        | posts::PostsCommand::UpdateSite(_)
                        | posts::PostsCommand::RemoveSite(_)
                        | posts::PostsCommand::AddAccount { .. }
                        | posts::PostsCommand::AddAccountToPreset { .. }
                        | posts::PostsCommand::RemoveAccount { .. }
                );
                self.posts.handle(cmd);
                if setup {
                    self.engine.send(Command::ToolNeedsChanged(posts::tool_needs(self.posts.sites())));
                }
            }
            PolicyCommand::SetWebConfig { enabled, port, user, new_password } => {
                self.set_web_config(enabled, port, user, new_password);
            }
            PolicyCommand::WebLog(line) => self.log(line),
            PolicyCommand::Shutdown => self.begin_shutdown(),
        }
    }

    /// Saves new web UI settings and restarts the server to match.
    pub(super) fn set_web_config(&mut self, enabled: bool, port: u16, user: String, new_password: Option<String>) {
        let mut cfg = WebConfig {
            enabled,
            port: port.max(1),
            user: user.trim().to_string(),
            pass_hash: self.settings.web.pass_hash.clone(),
        };
        if let Some(pw) = new_password.filter(|p| !p.is_empty()) {
            match password::hash_password(&pw) {
                Some(hash) => cfg.pass_hash = hash,
                None => {
                    self.log("Web UI: could not set the password (no random source)");
                    return;
                }
            }
        }
        if cfg != self.settings.web {
            self.settings.web = cfg;
            self.save();
            self.emit_settings();
        }
        self.web_apply();
    }

    /// Starts, stops or restarts the web server to match the saved settings, and reports the result.
    pub(super) fn web_apply(&mut self) {
        let Some(web) = self.web_server.host.as_mut() else { return };
        let status = web.apply(&self.settings.web, &self.settings);
        if status == self.web_server.status {
            return;
        }
        match &status {
            WebStatus::Running { port } => {
                let host = netinfo::local_ip().unwrap_or_else(|| "localhost".into());
                self.log(format!("Web UI running at http://{host}:{port}"));
            }
            WebStatus::Failed(e) => self.log(format!("Web UI could not start: {e}")),
            WebStatus::NoLogin => self.log("Web UI is on but needs a username and a password"),
            WebStatus::Off => {
                if matches!(self.web_server.status, WebStatus::Running { .. }) {
                    self.log("Web UI stopped");
                }
            }
        }
        self.web_server.status = status.clone();
        self.emit(PolicyEvent::Web(status));
    }
}
