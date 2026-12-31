//! Adding, changing and removing Posts sites and accounts.

use super::*;

impl PostsMonitor {
    pub(super) fn add_site(&mut self, mut site: PostSite) {
        site.accounts.clear();
        let name = site.name.clone();
        match self.cfg.add_site(site) {
            Some(id) => {
                self.save_cfg();
                self.emit_config();
                self.emit(PostsEvent::SiteAdded { id, name });
                self.emit_status();
            }
            None => self.notice(format!("A site named {name} already exists")),
        }
    }

    pub(super) fn update_site(&mut self, site: PostSite) {
        let taken = self.cfg.sites.iter().any(|s| s.id != site.id && s.name.trim().eq_ignore_ascii_case(site.name.trim()));
        if taken {
            self.notice(format!("A site named {} already exists", site.name));
            return;
        }
        let Some(slot) = self.cfg.site_mut(site.id) else { return };
        let old_template = slot.url_template.clone();
        let accounts = std::mem::take(&mut slot.accounts);
        let (log_download_stdout, log_download_stderr) = (slot.log_download_stdout, slot.log_download_stderr);
        let site_key = if slot.site_key.is_empty() { key_for_name(&site.name) } else { slot.site_key.clone() };
        *slot = PostSite { accounts, log_download_stdout, log_download_stderr, site_key, ..site };
        slot.retarget_accounts(&old_template);
        self.next_sweep = Instant::now();
        self.save_cfg();
        self.emit_config();
        self.emit_status();
        self.notice("Changes saved");
    }

    pub(super) fn remove_site(&mut self, site_id: SiteId) {
        if !self.cfg.site(site_id).is_some_and(|s| s.key().is_none()) {
            return;
        }
        self.cfg.sites.retain(|s| s.id != site_id);
        self.next_check.retain(|(sid, _), _| *sid != site_id);
        self.in_flight.retain(|(sid, _)| *sid != site_id);
        self.waiting.retain(|(sid, _), _| *sid != site_id);
        self.started.retain(|(sid, _)| *sid != site_id);
        self.account_queue.remove(&site_id);
        self.account_running.remove(&site_id);
        self.checking_accounts.retain(|(sid, _)| *sid != site_id);
        self.manual.retain(|(sid, _)| *sid != site_id);
        self.errors.retain(|(sid, _), _| *sid != site_id);
        let running: Vec<String> = self.posts.iter().filter(|p| p.site_id == site_id && p.state == PostState::Downloading).map(|p| p.id.clone()).collect();
        for id in running {
            if let Some(h) = self.cancels.remove(&id) {
                h.abort();
            }
        }
        let removed = self.take_posts(|p| p.site_id == site_id);
        self.save_cfg();
        self.save_lib();
        self.emit_config();
        self.emit(PostsEvent::Removed(removed));
        self.emit_status();
    }

    pub(super) fn set_log(&mut self, site_id: SiteId, target: &LogTarget, stderr: bool, on: bool) {
        let Some(site) = self.cfg.site_mut(site_id) else { return };
        let flag = match target {
            LogTarget::Checker(name) => {
                let Some(acct) = site.accounts.iter_mut().find(|a| a.name == *name) else { return };
                if stderr { &mut acct.log_stderr } else { &mut acct.log_stdout }
            }
            LogTarget::Downloader => {
                if stderr { &mut site.log_download_stderr } else { &mut site.log_download_stdout }
            }
        };
        *flag = on;
        self.save_cfg();
        self.emit_config();
    }

    pub(super) fn add_account(&mut self, site_id: SiteId, input: &str) {
        if let Some((user, profile)) = crate::posts::model::tiktok_video_owner(input) {
            let Some((exe, ua, device, site_name)) = self.cfg.site(site_id).map(|s| (s.exe_or_default().to_string(), crate::posts::model::checker_user_agent(s), s.device_id.clone(), s.name.clone())) else { return };
            self.notice(format!("Resolving @{user}…"));
            let (tx, video) = (self.tx.clone(), input.trim().to_string());
            let account = user.clone();
            tokio::spawn(async move {
                let result = runner::resolve_channel_id(exe, ua, device, video, site_name, account).await;
                let _ = tx.send(PostsMsg::ChannelResolved { site_id, user, profile, result });
            });
            return;
        }
        let Some(mut account) = self.cfg.site(site_id).and_then(|s| s.account_from_input(input)) else {
            let msg = self.cfg.site(site_id).map_or(crate::posts::model::INVALID_ACCOUNT_INPUT, |s| s.input_error(input));
            self.notice(msg);
            return;
        };
        (account.log_stdout, account.log_stderr) = (self.log_new, self.log_new);
        let name = account.name.clone();
        if let Some(site) = self.cfg.site_mut(site_id) {
            site.accounts.push(account);
        }
        self.check_new_account(site_id, &name);
        self.save_cfg();
        self.emit_config();
        self.emit_status();
        self.log(format!("Added account @{name}"));
        self.notice(format!("Added @{name}"));
    }

    /// Adds the account a video URL belongs to, or stores the channel ID on the existing one.
    pub(super) fn on_channel_resolved(&mut self, site_id: SiteId, user: &str, profile: &str, result: Result<String, String>) {
        let id = match result {
            Ok(id) => id,
            Err(e) => {
                self.log(format!("Posts: could not resolve @{user}: {e}"));
                self.notice("Account ID resolution failed. Check that the video URL is public and try again.");
                return;
            }
        };
        let log_new = self.log_new;
        let Some(site) = self.cfg.site_mut(site_id) else { return };
        if let Some(acct) = site.accounts.iter_mut().find(|a| a.name.eq_ignore_ascii_case(user)) {
            acct.channel_id = Some(id);
            acct.enabled = true;
            let name = acct.name.clone();
            self.errors.remove(&(site_id, name.clone()));
            self.check_new_account(site_id, &name);
            self.save_cfg();
            self.emit_config();
            self.emit_status();
            self.notice(format!("Updated @{name}"));
            return;
        }
        let Some(mut account) = site.account_from_input(profile) else {
            let msg = site.input_error(profile);
            self.notice(msg);
            return;
        };
        account.channel_id = Some(id);
        (account.log_stdout, account.log_stderr) = (log_new, log_new);
        let name = account.name.clone();
        site.accounts.push(account);
        self.check_new_account(site_id, &name);
        self.save_cfg();
        self.emit_config();
        self.emit_status();
        self.log(format!("Added account @{name}"));
        self.notice(format!("Added @{name}"));
    }

    /// Adds an account to the preset's site, creating the site first when it is missing.
    pub(super) fn add_account_to_preset(&mut self, preset: Preset, input: &str) {
        if preset.is_disabled() {
            return;
        }
        let template = PostSite::from_preset(preset);
        let existing = self.cfg.sites.iter().find(|s| !template.site_key.is_empty() && s.site_key == template.site_key).map(|s| s.id);
        let id = match existing {
            Some(id) => id,
            None => {
                if template.account_from_input(input).is_none() {
                    self.notice(template.input_error(input));
                    return;
                }
                match self.cfg.add_site(template) {
                    Some(id) => id,
                    None => return,
                }
            }
        };
        self.add_account(id, input);
    }

    /// Sets an account's priority; its next check is pulled in when the new interval is shorter.
    pub(super) fn set_account_settings(&mut self, site_id: SiteId, name: &str, priority: CheckPriority, tikwm: Option<bool>) {
        let Some(acct) = self.cfg.site_mut(site_id).and_then(|s| s.accounts.iter_mut().find(|a| a.name == name)) else { return };
        if acct.priority == priority && acct.tikwm == tikwm {
            return;
        }
        let priority_changed = acct.priority != priority;
        acct.priority = priority;
        acct.tikwm = tikwm;
        if priority_changed {
            let latest = self.cfg.site(site_id).map(|s| Instant::now() + Duration::from_secs(s.interval_for(priority)));
            if let (Some(latest), Some(t)) = (latest, self.next_check.get_mut(&(site_id, name.to_string()))) {
                *t = (*t).min(latest);
            }
        }
        self.save_cfg();
        self.emit_config();
        self.emit_status();
    }

    pub(super) fn remove_account(&mut self, site_id: SiteId, name: &str) {
        let existed = self.cfg.site(site_id).is_some_and(|s| s.accounts.iter().any(|a| a.name == name));
        if let Some(site) = self.cfg.site_mut(site_id) {
            site.accounts.retain(|a| a.name != name);
        }
        if existed {
            self.log(format!("Removed account @{name}"));
        }
        self.errors.remove(&(site_id, name.to_string()));
        self.checking_accounts.remove(&(site_id, name.to_string()));
        self.next_check.remove(&(site_id, name.to_string()));
        self.in_flight.remove(&(site_id, name.to_string()));
        self.waiting.remove(&(site_id, name.to_string()));
        self.started.remove(&(site_id, name.to_string()));
        self.manual.remove(&(site_id, name.to_string()));
        if let Some(queue) = self.account_queue.get_mut(&site_id) {
            queue.retain(|n| n != name);
        }
        let removed = self.take_posts(|p| p.site_id == site_id && p.account.eq_ignore_ascii_case(name));
        self.save_cfg();
        self.save_lib();
        self.emit_config();
        self.emit(PostsEvent::Removed(removed));
        self.emit_status();
    }
}
