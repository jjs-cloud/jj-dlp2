//! Handles the commands front ends send, and what the updater asks for.

use super::*;

impl Policy {
    /// Re-reads update.json (so hand edits apply) and checks for a release.
    pub(super) fn check_now(&mut self) {
        if self.updater.set_config(update::load_config()) {
            self.emit_update_config();
        }
        self.run_check(false);
    }

    /// Starts a release check; `manual` checks run even when automatic ones are off.
    pub(super) fn run_check(&mut self, manual: bool) {
        if let Some(event) = self.updater.check(manual) {
            self.emit(PolicyEvent::Update(event));
        }
    }

    pub(super) fn install_update(&mut self) {
        if let Some(outcome) = self.updater.install() {
            self.apply_update(outcome);
        }
    }

    /// Adds a streamer to a site and commits; false when nothing was added.
    pub(super) fn add_streamer(&mut self, site_id: SiteId, name: String, username: String) -> bool {
        match catalog::add_streamer(&mut self.rec.settings, site_id, &name, &username) {
            Ok(name) => {
                self.log(format!("Added streamer {name}"));
                self.rec.commit();
                true
            }
            Err(why) => {
                let line = why.to_string();
                if !line.is_empty() {
                    self.log(line);
                }
                false
            }
        }
    }

    pub(super) fn handle(&mut self, cmd: PolicyCommand) {
        match cmd {
            PolicyCommand::RequestSnapshot => {
                self.posts.emit_snapshot();
                self.rec.emit_settings();
                self.emit_update_config();
                self.rec.emit_live();
                self.rec.emit_skips();
                self.rec.emit_last_live();
                self.rec.emit_chips();
                self.emit(PolicyEvent::Web(self.web_server.status.clone()));
                if let Some(event) = self.updater.available_event() {
                    self.emit(PolicyEvent::Update(event));
                }
            }
            PolicyCommand::AddSite(site) => {
                catalog::add_site(&mut self.rec.settings, site);
                self.rec.commit();
            }
            PolicyCommand::UpdateSite(site) => {
                if catalog::update_site(&mut self.rec.settings, site) {
                    self.rec.commit();
                }
            }
            PolicyCommand::RemoveSite(id) => {
                if catalog::remove_site(&mut self.rec.settings, id) {
                    self.rec.commit();
                    self.rec.prune_live();
                }
            }
            PolicyCommand::SwapSites(a, b) => {
                if catalog::swap_sites(&mut self.rec.settings, a, b) {
                    self.rec.commit();
                }
            }
            PolicyCommand::AddStreamer { site_id, name, username } => {
                self.add_streamer(site_id, name, username);
            }
            PolicyCommand::AddStreamerToPreset { preset, name, username } => {
                if preset.is_disabled() || username.trim().trim_start_matches('@').is_empty() {
                    return;
                }
                let (site_id, created) = catalog::preset_site(&mut self.rec.settings, preset);
                if !self.add_streamer(site_id, name, username) && created {
                    self.rec.commit();
                }
            }
            PolicyCommand::RemoveStreamer(id) => {
                if let Some(name) = catalog::remove_streamer(&mut self.rec.settings, id) {
                    self.log(format!("Removed streamer {name}"));
                }
                self.rec.commit();
                self.rec.prune_live();
            }
            PolicyCommand::SetStreamerEnabled { id, enabled } => self.rec.set_enabled(id, enabled),
            PolicyCommand::SkipStream(id) => self.rec.skip_stream(id),
            PolicyCommand::SetStreamerOptions { id, options } => {
                if let Some((old, new)) = catalog::set_options(&mut self.rec.settings, id, options) {
                    self.rec.mark_log_toggles(id, &old, &new);
                    self.rec.commit();
                    self.rec.run_schedules();
                }
            }
            PolicyCommand::SetStreamerName { id, name } => {
                if catalog::set_name(&mut self.rec.settings, id, &name) {
                    self.rec.commit();
                }
            }
            PolicyCommand::SetPriority { order, always, max } => {
                catalog::set_priority(&mut self.rec.settings, &order, &always, max);
                self.rec.commit();
            }
            PolicyCommand::SetGlobalOutputDir(dir) => {
                let dir = dir.trim();
                self.rec.settings.default_output_dir = if dir.is_empty() { settings::default_output_dir() } else { dir.to_string() };
                self.posts.set_global_dir(&self.rec.settings.default_output_dir);
                self.rec.commit();
            }
            PolicyCommand::SetGlobalNotify(n) => {
                self.rec.settings.notifications = GlobalNotify { ntfy_topic: n.ntfy_topic.trim().to_string(), ..n };
                self.posts.set_global_notify(&self.rec.settings.notifications);
                self.rec.commit();
            }
            PolicyCommand::SetStartupDelay(d) => {
                self.rec.settings.startup_delay = d;
                self.rec.commit();
            }
            PolicyCommand::SetGlobalPlayers(p) => {
                self.rec.settings.players = Players { video: p.video.trim().to_string(), image: p.image.trim().to_string() };
                self.posts.set_global_players(&self.rec.settings.players);
                self.rec.commit();
            }
            PolicyCommand::SetLogNew(on) => {
                self.rec.settings.log_new = on;
                self.posts.set_log_new(on);
                self.rec.commit();
            }
            PolicyCommand::SetLiveSiteOff { key, off } => {
                let name = new_site(Preset::from_key(key)).name;
                if let Err(e) = crate::disabled::set_live(key, off) {
                    self.log(format!("Cannot save disabled_sites.json: {e}"));
                }
                self.log(format!("Livestreams site {name} switched {}", if off { "off" } else { "on" }));
                self.rec.commit();
            }
            PolicyCommand::SetPostsSiteOff { key, off } => {
                let name = posts::Preset::from_key(key).label();
                if let Err(e) = crate::disabled::set_posts(key, off) {
                    self.log(format!("Cannot save disabled_sites.json: {e}"));
                }
                self.log(format!("Posts site {name} switched {}", if off { "off" } else { "on" }));
                self.posts.emit_snapshot();
                self.rec.engine.send(Command::ToolNeedsChanged(posts::tool_needs(self.posts.sites())));
            }
            PolicyCommand::OpenConfigDir => {
                let dir = settings::config_dir();
                let _ = std::fs::create_dir_all(&dir);
                if let Err(e) = open::that_detached(&dir) {
                    self.log(format!("could not open {}: {e}", dir.display()));
                }
            }
            PolicyCommand::OpenRecording(id) => self.rec.open_recording(id),
            PolicyCommand::TestNotification { site_name, targets, folder } => {
                let msg = Message {
                    title: "jj-dlp test notification".to_string(),
                    body: format!("{site_name}: notifications are working"),
                    click: None,
                };
                self.log(format!("sending test notification for {site_name}"));
                self.rec.dispatch_notification(msg, targets, true, Some(folder), None);
            }
            PolicyCommand::Recheck => self.rec.engine.send(Command::Recheck),
            PolicyCommand::ClearWarnings => {
                self.rec.chips.clear();
                self.rec.flush_chips();
            }
            PolicyCommand::DismissWarning(id, chip) => {
                self.rec.chips.dismiss(id, chip);
                self.rec.flush_chips();
            }
            PolicyCommand::CheckForUpdate => self.run_check(true),
            PolicyCommand::InstallUpdate => self.install_update(),
            PolicyCommand::DiscardBrokenConfig => {
                settings::resume_saving();
                self.posts.resume_saving();
                self.log("replacing the broken config; the old files are kept as .bad copies".to_string());
                self.rec.commit();
            }
            PolicyCommand::SetUpdateConfig(cfg) => {
                if let Err(e) = update::save_config(&cfg) {
                    self.log(format!("failed to save update.json: {e}"));
                }
                self.updater.set_config(cfg);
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
                    self.rec.engine.send(Command::ToolNeedsChanged(posts::tool_needs(self.posts.sites())));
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
            pass_hash: self.rec.settings.web.pass_hash.clone(),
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
        if cfg != self.rec.settings.web {
            self.rec.settings.web = cfg;
            self.rec.save();
            self.rec.emit_settings();
        }
        self.web_apply();
    }

    /// Starts, stops or restarts the web server to match the saved settings, and reports the result.
    pub(super) fn web_apply(&mut self) {
        let Some(web) = self.web_server.host.as_mut() else { return };
        let status = web.apply(&self.rec.settings.web, &self.rec.settings);
        if status == self.web_server.status {
            return;
        }
        let line = self.web_server.change_line(&status, || netinfo::local_ip().unwrap_or_else(|| "localhost".into()));
        if let Some(line) = line {
            self.log(line);
        }
        self.web_server.status = status.clone();
        self.emit(PolicyEvent::Web(status));
    }

    /// Stops the web server, then has the engine shut down.
    pub(super) fn begin_shutdown(&mut self) {
        if let Some(mut web) = self.web_server.host.take() {
            web.stop();
        }
        self.rec.begin_shutdown();
    }

    pub(super) fn on_update_msg(&mut self, msg: UpdateMsg) {
        let outcome = self.updater.on_msg(msg);
        self.apply_update(outcome);
    }

    /// Reports what the updater asks for.
    pub(super) fn apply_update(&mut self, outcome: updater::Outcome) {
        if let Some(line) = outcome.log {
            self.log(line);
        }
        if let Some(event) = outcome.event {
            self.emit(PolicyEvent::Update(event));
        }
        if outcome.shut_down {
            self.begin_shutdown();
        }
    }
}
