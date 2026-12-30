//! Scheduling and running account checks, and taking in what they find.

use super::*;

impl PostsMonitor {
    /// True when a site has accounts to check and is neither paused nor switched off.
    pub(super) fn active(site: &PostSite) -> bool {
        site.has_enabled_accounts() && !site.paused && !site.is_disabled()
    }

    pub(super) fn emit_status(&self) {
        let now = Instant::now();
        let next_checks: Vec<(SiteId, u64)> = self
            .cfg
            .sites
            .iter()
            .filter(|s| Self::active(s))
            .map(|s| (s.id, now_secs() + self.soonest_check(s, now)))
            .collect();
        let mut errors: Vec<AccountError> =
            self.errors.iter().map(|((site_id, name), message)| AccountError { site_id: *site_id, name: name.clone(), message: message.clone() }).collect();
        errors.sort_by(|a, b| (a.site_id, &a.name).cmp(&(b.site_id, &b.name)));
        let mut checking: Vec<SiteId> = self.checking.iter().copied().chain(self.checking_accounts.iter().map(|(sid, _)| *sid)).collect();
        checking.sort();
        checking.dedup();
        let mut checking_accounts: Vec<AccountKey> = self.checking_accounts.iter().cloned().collect();
        checking_accounts.sort();
        let mut waiting: Vec<(SiteId, String, String)> = self.waiting.iter().map(|((sid, n), holder)| (*sid, n.clone(), holder.clone())).collect();
        waiting.sort();
        self.emit(PostsEvent::Status(PostsStatus { checking, checking_accounts, waiting, next_checks, errors }));
    }

    /// Seconds until the first enabled account of the site is due; 0 when one is due now.
    pub(super) fn soonest_check(&self, site: &PostSite, now: Instant) -> u64 {
        let mut soonest: Option<Instant> = None;
        for a in site.accounts.iter().filter(|a| a.enabled) {
            let Some(t) = self.next_check.get(&(site.id, a.name.clone())) else { return 0 };
            soonest = Some(soonest.map_or(*t, |s| s.min(*t)));
        }
        soonest.map_or(0, |t| t.saturating_duration_since(now).as_secs())
    }

    /// Schedules the account's next check one interval of its priority from `now`.
    pub(super) fn reschedule(&mut self, key: &AccountKey, now: Instant) {
        let Some(site) = self.cfg.site(key.0) else { return };
        let Some(acct) = site.accounts.iter().find(|a| a.name == key.1) else { return };
        let secs = site.interval_for(acct.priority);
        self.next_check.insert(key.clone(), now + Duration::from_secs(secs));
    }

    /// Drops the wait of each site that has nothing queued once it has expired.
    pub(super) fn drop_expired_gates(&mut self, now: Instant) {
        let queued: HashSet<SiteId> = self.posts.iter().filter(|p| p.state == PostState::Queued).map(|p| p.site_id).collect();
        for site in &self.cfg.sites {
            if !queued.contains(&site.id) && self.gates.get(&site.id).is_some_and(|(t, _)| *t <= now) {
                self.gates.remove(&site.id);
            }
        }
    }

    /// Shows the countdown on the next card of each site and clears it from every other card.
    pub(super) fn update_waits(&mut self) {
        let mut head: HashMap<SiteId, ((u8, u64, u64), String)> = HashMap::new();
        for p in self.posts.iter().filter(|p| p.state == PostState::Queued) {
            let key = order_key(p);
            if head.get(&p.site_id).is_none_or(|(best, _)| key < *best) {
                head.insert(p.site_id, (key, p.id.clone()));
            }
        }
        let mut changed = Vec::new();
        for p in &mut self.posts {
            let want = head.get(&p.site_id).filter(|(_, id)| *id == p.id).and_then(|_| self.gates.get(&p.site_id)).map(|(_, unix)| *unix);
            if p.wait_until != want {
                p.wait_until = want;
                changed.push(p.id.clone());
            }
        }
        self.emit_changed(&changed);
    }

    /// Clears post error text once it is older than `ERROR_SHOW_SECS`.
    pub(super) fn clear_stale_errors(&mut self) {
        let now = now_secs();
        let ids: Vec<String> = self
            .posts
            .iter()
            .filter(|p| p.error_at.is_some_and(|t| now >= t + ERROR_SHOW_SECS))
            .map(|p| p.id.clone())
            .collect();
        if ids.is_empty() {
            return;
        }
        for p in self.posts.iter_mut().filter(|p| ids.contains(&p.id)) {
            p.error.clear();
            p.error_at = None;
        }
        self.save_lib();
        self.emit_changed(&ids);
    }

    /// Checks every enabled account of the site once, in turn, outside the website's queue.
    pub(super) fn start_check(&mut self, site: PostSite) {
        self.checking.insert(site.id);
        let known: HashSet<String> = self.posts.iter().map(|p| p.id.clone()).collect();
        let (no_video, tx) = (self.no_video.clone(), self.tx.clone());
        tokio::spawn(async move {
            let report = runner::check_cycle(vec![site], known, no_video, &tx).await;
            let _ = tx.send(PostsMsg::Checked(report));
        });
        self.emit_status();
    }

    /// Starts the account's scheduled check, which waits for its website's turn before it runs.
    pub(super) fn start_scheduled_check(&mut self, site_id: SiteId, name: &str) {
        let Some(mut site) = self.cfg.site(site_id).cloned() else { return };
        let Some(priority) = site.accounts.iter().find(|a| a.enabled && a.name == name).map(|a| a.priority) else { return };
        site.accounts.retain(|a| a.enabled && a.name == name);
        let (interval, queue_key) = (site.interval_for(priority), site.queue_key());
        let group = CheckGroup::account(&site.name, priority, name).to_string();
        let (notice_tx, notice_name) = (self.tx.clone(), name.to_string());
        let on_wait = move |holder| {
            let _ = notice_tx.send(PostsMsg::Waiting { site_id, name: notice_name.clone(), holder });
        };
        self.in_flight.insert((site_id, name.to_string()));
        let known: HashSet<String> = self.posts.iter().map(|p| p.id.clone()).collect();
        let (no_video, tx) = (self.no_video.clone(), self.tx.clone());
        tokio::spawn(async move {
            let turn = crate::checkqueue::acquire(&queue_key, priority, interval, group, on_wait).await;
            let mut report = runner::check_cycle(vec![site], known, no_video, &tx).await;
            report.site_ids.clear();
            let _ = tx.send(PostsMsg::Checked(report));
            drop(turn);
        });
    }

    /// Queues a check of one account; it runs on its own and leaves the account's schedule alone.
    pub(super) fn queue_account_check(&mut self, site_id: SiteId, name: &str) {
        let queue = self.account_queue.entry(site_id).or_default();
        if !queue.iter().any(|n| n == name) {
            queue.push_back(name.to_string());
        }
    }

    /// Queues a user-requested check of one enabled account, unless it is already being covered.
    pub(super) fn check_account_now(&mut self, site_id: SiteId, name: &str) {
        let key = (site_id, name.to_string());
        let eligible = self.cfg.site(site_id).is_some_and(|s| !s.is_disabled() && s.accounts.iter().any(|a| a.enabled && a.name == name));
        if !eligible || self.checking.contains(&site_id) || self.checking_accounts.contains(&key) {
            return;
        }
        self.manual.insert(key);
        self.queue_account_check(site_id, name);
    }

    /// Queues the check of a newly added account and schedules its next one a full interval later.
    pub(super) fn check_new_account(&mut self, site_id: SiteId, name: &str) {
        self.reschedule(&(site_id, name.to_string()), Instant::now());
        self.queue_account_check(site_id, name);
    }

    /// Starts the next queued single-account check on each site that has none running.
    pub(super) fn start_account_checks(&mut self) {
        let sites: Vec<SiteId> = self.account_queue.keys().copied().filter(|id| !self.account_running.contains_key(id)).collect();
        for site_id in sites {
            while let Some(name) = self.account_queue.get_mut(&site_id).and_then(|q| q.pop_front()) {
                if self.begin_account_check(site_id, &name) {
                    break;
                }
            }
        }
        self.account_queue.retain(|_, q| !q.is_empty());
    }

    /// Runs a check of one enabled account on an active site; false when there is nothing to check.
    pub(super) fn begin_account_check(&mut self, site_id: SiteId, name: &str) -> bool {
        let manual = self.manual.remove(&(site_id, name.to_string()));
        let Some(mut site) = self.cfg.site(site_id).filter(|s| !s.is_disabled() && (manual || Self::active(s))).cloned() else { return false };
        site.accounts.retain(|a| a.enabled && a.name == name);
        if site.accounts.is_empty() {
            return false;
        }
        self.account_running.insert(site_id, name.to_string());
        let known: HashSet<String> = self.posts.iter().map(|p| p.id.clone()).collect();
        let (no_video, tx) = (self.no_video.clone(), self.tx.clone());
        tokio::spawn(async move {
            let mut report = runner::check_cycle(vec![site], known, no_video, &tx).await;
            report.site_ids.clear();
            let _ = tx.send(PostsMsg::Checked(report));
        });
        true
    }

    /// Merges a finished check into the library and queues what is new.
    pub(super) fn on_checked(&mut self, report: CycleReport) {
        let now = Instant::now();
        let mut changed: Vec<String> = Vec::new();
        self.checking_accounts.retain(|(sid, n)| !report.accounts.iter().any(|a| a.site_id == *sid && a.name == *n));
        let round = !report.site_ids.is_empty();
        for sid in &report.site_ids {
            self.checking.remove(sid);
        }
        for a in &report.accounts {
            let key = (a.site_id, a.name.clone());
            self.waiting.remove(&key);
            let scheduled = self.in_flight.remove(&key);
            if scheduled {
                self.started.insert(key.clone());
            }
            if scheduled || round {
                self.reschedule(&key, now);
            }
            if !round && self.account_running.get(&a.site_id) == Some(&a.name) {
                self.account_running.remove(&a.site_id);
            }
        }
        for ar in report.accounts {
            ar.lookups.iter().for_each(|l| self.log(l.clone()));
            for &(plugin, seen) in &ar.plugins {
                let Some(line) = self.plugin_states.note(plugin, seen) else { continue };
                let site_name = self.cfg.sites.iter().find(|s| s.id == ar.site_id).map_or("", |s| s.name.as_str());
                self.log(format!("Posts: {site_name}: {line}"));
            }
            self.no_video.extend(ar.no_video.iter().cloned());
            let key = (ar.site_id, ar.name.clone());
            let Some(site) = self.cfg.site_mut(ar.site_id) else { continue };
            let Some(acct) = site.accounts.iter_mut().find(|a| a.name == ar.name) else { continue };
            let (site_name, backfill, auto) = (site.name.clone(), site.backfill, site.auto_download);
            if let Some(e) = &ar.error {
                if self.errors.insert(key, e.clone()).as_ref() != Some(e) {
                    self.log(format!("Posts: {site_name} @{}: {e}", ar.name));
                }
                continue;
            }
            self.errors.remove(&key);
            if ar.channel_id.is_some() {
                acct.channel_id = ar.channel_id.clone();
            }
            if ar.latest_id.is_some() {
                acct.latest_id = ar.latest_id.clone();
            }
            let first = !acct.baselined;
            acct.baselined = acct.baselined || ar.backlog == 0;
            if let Some(listed) = &ar.listed {
                self.prune_dismissed(ar.site_id, &ar.name, listed);
            }
            let mut added = Vec::new();
            for mut post in ar.new_posts {
                if self.posts.iter().any(|p| p.id == post.id) {
                    continue;
                }
                if auto && (!first || backfill) {
                    post.state = PostState::Queued;
                }
                added.push(post);
            }
            if added.is_empty() {
                continue;
            }
            self.log(format!("Posts: {} new from @{} on {site_name}", added.len(), ar.name));
            if !first {
                self.notify_new(ar.site_id, &ar.name, &added);
            }
            changed.extend(added.iter().map(|p| p.id.clone()));
            self.posts.extend(added);
        }
        let auto_sites: HashSet<SiteId> = self.cfg.sites.iter().filter(|s| s.auto_download).map(|s| s.id).collect();
        for p in &mut self.posts {
            if p.state == PostState::Failed && p.attempts < crate::posts::MAX_ATTEMPTS && auto_sites.contains(&p.site_id) {
                p.state = PostState::Queued;
                changed.push(p.id.clone());
            }
        }
        self.save_cfg();
        if !changed.is_empty() {
            self.save_lib();
        }
        self.emit_config();
        self.emit_changed(&changed);
        self.emit_status();
    }

    /// Removes the account's posts dismissed long enough ago that a full listing no longer holds.
    pub(super) fn prune_dismissed(&mut self, site_id: SiteId, account: &str, listed: &[String]) {
        let listed: HashSet<&str> = listed.iter().map(String::as_str).collect();
        let keep = crate::posts::model::DISMISSED_KEEP_DAYS * SECS_PER_DAY;
        let now = now_secs();
        let removed = self.take_posts(|p| {
            p.site_id == site_id
                && p.account.eq_ignore_ascii_case(account)
                && p.state == PostState::Removed
                && now.saturating_sub(p.dismissed_since()) >= keep
                && !p.listed_in(&listed)
        });
        if !removed.is_empty() {
            self.log(format!("Posts: removed {} old dismissed posts of @{account}", removed.len()));
            self.save_lib();
            self.emit(PostsEvent::Removed(removed));
        }
    }

    /// Sends the desktop and ntfy notifications the site asks for.
    pub(super) fn notify_new(&self, site_id: SiteId, account: &str, added: &[Post]) {
        if self.global_notify.disable_notifications {
            return;
        }
        let Some(site) = self.cfg.site(site_id).filter(|s| s.notify) else { return };
        let targets = notify::Targets {
            desktop_timeout_secs: site.notify_desktop.then_some(DEFAULT_NOTIFY_TIMEOUT_SECS),
            ntfy_topic: if site.notify_ntfy { notify::effective_topic(&site.ntfy_topic, &self.global_notify.ntfy_topic) } else { None },
        };
        if targets.is_empty() {
            return;
        }
        let msg = crate::posts::new_posts_message(account, added);
        let folder = site.output_folder(&self.global_dir);
        let tx = self.tx.clone();
        let clicks = self.tx.clone();
        let on_click = move || {
            let _ = clicks.send(PostsMsg::NotificationClicked);
        };
        tokio::spawn(async move {
            let _ = tx.send(PostsMsg::Notified(runner::send_notification(msg, targets, folder, on_click).await));
        });
    }
}
