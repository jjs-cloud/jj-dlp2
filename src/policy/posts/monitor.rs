//! The Posts monitor: schedules checks and downloads, keeps the library and tells front ends what changed.

use super::gallerydl;
use super::runner::{self, CycleReport, DownloadOutcome, PhotoFile};
use super::store;
use super::{key_for_name, photo_id, photo_title, AccountError, LogTarget, Post, PostSite, PostState, PostsCommand, PostsConfig, PostsEvent, PostsMsg, PostsStatus, Preset, SiteId};
use crate::api::{now_secs, CheckGroup, CheckPriority, GlobalNotify, Players, DEFAULT_NOTIFY_TIMEOUT_SECS};
use crate::filemgr::ops::{self, DeleteMode};
use crate::filemgr::player;
use crate::policy::{notify, uilog, PolicyEvent};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedSender;

/// Time to wait after launch before the first check.
const FIRST_CHECK_DELAY: Duration = Duration::from_secs(3);
/// Time between auto-delete sweeps.
const SWEEP_EVERY: Duration = Duration::from_secs(3600);
const SECS_PER_DAY: u64 = 86_400;
/// Seconds a post's error text is kept before it is cleared.
const ERROR_SHOW_SECS: u64 = 10;
/// Shortest time between saves of the config and library files.
const SAVE_EVERY: Duration = Duration::from_secs(1);

type AccountKey = (SiteId, String);

pub struct PostsMonitor {
    cfg: PostsConfig,
    posts: Vec<Post>,
    events: UnboundedSender<PolicyEvent>,
    tx: UnboundedSender<PostsMsg>,
    global_dir: String,
    global_notify: GlobalNotify,
    global_players: Players,
    /// New accounts start with stdout and stderr logging on.
    log_new: bool,
    /// Sites whose check-all-now round is running.
    checking: HashSet<SiteId>,
    /// When each account is next due; a missing account is due at once.
    next_check: HashMap<AccountKey, Instant>,
    /// Accounts whose scheduled check is waiting for its website's turn or running.
    in_flight: HashSet<AccountKey>,
    /// The group that has the website's turn, for each account whose scheduled check is waiting for it.
    waiting: HashMap<AccountKey, String>,
    /// Accounts whose scheduled check has finished once since they were added; others are not reported as waiting.
    started: HashSet<AccountKey>,
    /// Accounts waiting for a single-account check, per site.
    account_queue: HashMap<SiteId, VecDeque<String>>,
    /// The account whose single-account check is running, per site.
    account_running: HashMap<SiteId, String>,
    /// Accounts whose checker or lister is running right now.
    checking_accounts: HashSet<AccountKey>,
    /// Queued single-account checks started by the user, which run even on a paused site.
    manual: HashSet<AccountKey>,
    errors: HashMap<AccountKey, String>,
    /// Ids of X posts found to have no video; not saved.
    no_video: HashSet<String>,
    /// When each site may start its next download, and that time in unix seconds.
    gates: HashMap<SiteId, (Instant, u64)>,
    /// Handles that stop the running downloads, by post id.
    cancels: HashMap<String, tokio::task::AbortHandle>,
    next_sweep: Instant,
    cfg_dirty: AtomicBool,
    lib_dirty: AtomicBool,
    last_save: Instant,
}

impl PostsMonitor {
    /// Loads the saved config and library; `global_dir` is the global output folder.
    pub(crate) fn new(events: UnboundedSender<PolicyEvent>, tx: UnboundedSender<PostsMsg>, global_dir: String) -> Self {
        let cfg = store::load_config();
        let soon = Instant::now() + FIRST_CHECK_DELAY;
        PostsMonitor {
            next_check: cfg.sites.iter().flat_map(|s| s.accounts.iter().map(move |a| ((s.id, a.name.clone()), soon))).collect(),
            in_flight: HashSet::new(),
            waiting: HashMap::new(),
            started: HashSet::new(),
            account_queue: HashMap::new(),
            account_running: HashMap::new(),
            checking_accounts: HashSet::new(),
            manual: HashSet::new(),
            cfg,
            posts: store::load_library(),
            events,
            tx,
            global_dir,
            global_notify: GlobalNotify::default(),
            global_players: Players::default(),
            log_new: false,
            checking: HashSet::new(),
            errors: HashMap::new(),
            no_video: HashSet::new(),
            gates: HashMap::new(),
            cancels: HashMap::new(),
            next_sweep: soon,
            cfg_dirty: AtomicBool::new(false),
            lib_dirty: AtomicBool::new(false),
            last_save: Instant::now(),
        }
    }

    /// Times each account's first check after launch: a random 1 to 30 seconds, or the startup delay when `delayed`.
    pub fn time_first_checks(&mut self, delayed: bool) {
        let (now, start) = (Instant::now(), crate::delay::Start::at_launch(delayed));
        for s in &self.cfg.sites {
            for a in &s.accounts {
                let wait = start.wait(s.interval_for(a.priority)).unwrap_or(FIRST_CHECK_DELAY);
                self.next_check.insert((s.id, a.name.clone()), now + wait);
            }
        }
    }

    pub fn set_global_dir(&mut self, dir: &str) {
        self.global_dir = dir.to_string();
    }

    pub fn set_global_notify(&mut self, notify: &GlobalNotify) {
        self.global_notify = notify.clone();
    }

    pub fn set_global_players(&mut self, players: &Players) {
        self.global_players = players.clone();
    }

    pub fn set_log_new(&mut self, on: bool) {
        self.log_new = on;
    }

    /// The player command for a post's file or stream: the site's, else the global one.
    fn player_command(&self, post: &Post) -> String {
        let kind = if post.photo { player::Kind::Image } else { player::Kind::Video };
        let (video, image) = self.cfg.site(post.site_id).map_or(("", ""), |s| (s.player_path.as_str(), s.image_player.as_str()));
        player::choose(kind, video, image, &self.global_players)
    }

    /// Sends the config, the whole library and the status.
    pub fn emit_snapshot(&self) {
        self.emit(PostsEvent::Config(self.cfg.clone()));
        self.emit(PostsEvent::Library(self.posts.clone()));
        self.emit_status();
    }

    /// Saves again after the person chose to start fresh over unreadable files.
    pub fn resume_saving(&self) {
        store::resume_saving();
        self.save_cfg();
        self.save_lib();
    }

    fn emit(&self, ev: PostsEvent) {
        let _ = self.events.send(PolicyEvent::Posts(ev));
    }

    fn log(&self, msg: String) {
        uilog::append(&msg);
        let _ = self.events.send(PolicyEvent::Log(msg));
    }

    fn notice(&self, msg: impl Into<String>) {
        self.emit(PostsEvent::Notice(msg.into()));
    }

    /// Marks the config as needing a save; `flush_saves` writes it.
    fn save_cfg(&self) {
        if cfg!(test) {
            store::save_config(self.cfg.clone());
        } else {
            self.cfg_dirty.store(true, Ordering::Relaxed);
        }
    }

    /// Marks the library as needing a save; `flush_saves` writes it.
    fn save_lib(&self) {
        if cfg!(test) {
            store::save_library(self.posts.clone());
        } else {
            self.lib_dirty.store(true, Ordering::Relaxed);
        }
    }

    /// Queues the changed files for the background writer, at most once per `SAVE_EVERY` unless `force` is set.
    pub fn flush_saves(&mut self, force: bool) {
        if !force && self.last_save.elapsed() < SAVE_EVERY {
            return;
        }
        let mut saved = false;
        if self.cfg_dirty.swap(false, Ordering::Relaxed) {
            store::save_config(self.cfg.clone());
            saved = true;
        }
        if self.lib_dirty.swap(false, Ordering::Relaxed) {
            store::save_library(self.posts.clone());
            saved = true;
        }
        if saved {
            self.last_save = Instant::now();
        }
    }

    fn emit_config(&self) {
        self.emit(PostsEvent::Config(self.cfg.clone()));
    }

    /// Sends the posts with these ids as changed.
    fn emit_changed(&self, ids: &[String]) {
        let set: HashSet<&String> = ids.iter().collect();
        let changed: Vec<Post> = self.posts.iter().filter(|p| set.contains(&p.id)).cloned().collect();
        if !changed.is_empty() {
            self.emit(PostsEvent::Changed(changed));
        }
    }

    /// True when a site has accounts to check and is neither paused nor switched off.
    fn active(site: &PostSite) -> bool {
        site.has_enabled_accounts() && !site.paused && !site.is_disabled()
    }

    fn emit_status(&self) {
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
    fn soonest_check(&self, site: &PostSite, now: Instant) -> u64 {
        let mut soonest: Option<Instant> = None;
        for a in site.accounts.iter().filter(|a| a.enabled) {
            let Some(t) = self.next_check.get(&(site.id, a.name.clone())) else { return 0 };
            soonest = Some(soonest.map_or(*t, |s| s.min(*t)));
        }
        soonest.map_or(0, |t| t.saturating_duration_since(now).as_secs())
    }

    /// Schedules the account's next check one interval of its priority from `now`.
    fn reschedule(&mut self, key: &AccountKey, now: Instant) {
        let Some(site) = self.cfg.site(key.0) else { return };
        let Some(acct) = site.accounts.iter().find(|a| a.name == key.1) else { return };
        let secs = site.interval_for(acct.priority);
        self.next_check.insert(key.clone(), now + Duration::from_secs(secs));
    }

    fn post(&self, id: &str) -> Option<&Post> {
        self.posts.iter().find(|p| p.id == id)
    }

    fn post_mut(&mut self, id: &str) -> Option<&mut Post> {
        self.posts.iter_mut().find(|p| p.id == id)
    }

    /// Starts due checks and queued downloads; called regularly.
    pub fn tick(&mut self) {
        self.flush_saves(false);
        runner::take_notes().into_iter().for_each(|n| self.log(n));
        let now = Instant::now();
        self.clear_stale_errors();
        if now >= self.next_sweep {
            self.next_sweep = now + SWEEP_EVERY;
            self.sweep();
        }
        let due: Vec<AccountKey> = self
            .cfg
            .sites
            .iter()
            .filter(|s| Self::active(s) && !self.checking.contains(&s.id))
            .flat_map(|s| s.accounts.iter().filter(|a| a.enabled).map(move |a| (s.id, a.name.clone())))
            .filter(|key| !self.in_flight.contains(key) && !self.checking_accounts.contains(key) && self.next_check.get(key).is_none_or(|t| now >= *t))
            .collect();
        for (site_id, name) in due {
            self.start_scheduled_check(site_id, &name);
        }
        self.start_account_checks();
        self.drop_expired_gates(now);
        while let Some(next) = self.next_queued(now) {
            self.start_download(next);
        }
        self.update_waits();
    }

    /// Drops the wait of each site that has nothing queued once it has expired.
    fn drop_expired_gates(&mut self, now: Instant) {
        let queued: HashSet<SiteId> = self.posts.iter().filter(|p| p.state == PostState::Queued).map(|p| p.site_id).collect();
        for site in &self.cfg.sites {
            if !queued.contains(&site.id) && self.gates.get(&site.id).is_some_and(|(t, _)| *t <= now) {
                self.gates.remove(&site.id);
            }
        }
    }

    /// Shows the countdown on the next card of each site and clears it from every other card.
    fn update_waits(&mut self) {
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
    fn clear_stale_errors(&mut self) {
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

    /// Stops a queued or running download and returns the post to not saved.
    fn cancel_download(&mut self, id: &str) {
        let site = self.post(id).and_then(|p| self.cfg.site(p.site_id)).cloned();
        let Some(post) = self.post_mut(id).filter(|p| matches!(p.state, PostState::Queued | PostState::Downloading)) else { return };
        let was_running = post.state == PostState::Downloading;
        let replacing = post.hq_want && post.file.is_some();
        post.state = if replacing { PostState::Ready } else { PostState::Remote };
        post.hq_want = false;
        post.attempts = 0;
        post.manual = false;
        post.error.clear();
        post.error_at = None;
        if was_running {
            if let Some(h) = self.cancels.remove(id) {
                h.abort();
            }
            if let Some(site) = site.filter(|_| !replacing) {
                tokio::spawn(runner::discard_partials(site.output_folder(&self.global_dir), id.to_string()));
            }
        }
        self.save_lib();
        self.emit_changed(&[id.to_string()]);
    }

    /// Checks every enabled account of the site once, in turn, outside the website's queue.
    fn start_check(&mut self, site: PostSite) {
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
    fn start_scheduled_check(&mut self, site_id: SiteId, name: &str) {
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
    fn queue_account_check(&mut self, site_id: SiteId, name: &str) {
        let queue = self.account_queue.entry(site_id).or_default();
        if !queue.iter().any(|n| n == name) {
            queue.push_back(name.to_string());
        }
    }

    /// Queues a user-requested check of one enabled account, unless it is already being covered.
    fn check_account_now(&mut self, site_id: SiteId, name: &str) {
        let key = (site_id, name.to_string());
        let eligible = self.cfg.site(site_id).is_some_and(|s| !s.is_disabled() && s.accounts.iter().any(|a| a.enabled && a.name == name));
        if !eligible || self.checking.contains(&site_id) || self.checking_accounts.contains(&key) {
            return;
        }
        self.manual.insert(key);
        self.queue_account_check(site_id, name);
    }

    /// Queues the check of a newly added account and schedules its next one a full interval later.
    fn check_new_account(&mut self, site_id: SiteId, name: &str) {
        self.reschedule(&(site_id, name.to_string()), Instant::now());
        self.queue_account_check(site_id, name);
    }

    /// Starts the next queued single-account check on each site that has none running.
    fn start_account_checks(&mut self) {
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
    fn begin_account_check(&mut self, site_id: SiteId, name: &str) -> bool {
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

    /// The id of the queued post to download next: requested ones first, then Snapchat snaps oldest first since they expire, then the newest post's files in order.
    /// A site gives one only when nothing of it downloads and its wait is over.
    fn next_queued(&self, now: Instant) -> Option<String> {
        let busy: HashSet<SiteId> = self.posts.iter().filter(|p| p.state == PostState::Downloading).map(|p| p.site_id).collect();
        let ready = |p: &Post| -> bool {
            if self.cfg.site(p.site_id).is_some_and(PostSite::is_disabled) {
                return false;
            }
            let Some(site) = self.cfg.site(p.site_id) else { return true };
            !busy.contains(&site.id) && self.gates.get(&site.id).is_none_or(|(t, _)| now >= *t)
        };
        self.posts.iter().filter(|p| p.state == PostState::Queued && ready(p)).min_by_key(|p| order_key(p)).map(|p| p.id.clone())
    }

    fn start_download(&mut self, id: String) {
        let site = self.post(&id).and_then(|p| self.cfg.site(p.site_id)).cloned();
        let Some(post) = self.post_mut(&id) else { return };
        let Some(site) = site else {
            post.state = PostState::Failed;
            post.attempts = super::MAX_ATTEMPTS;
            post.error = "Its site was removed".into();
            post.error_at = Some(now_secs());
            self.save_lib();
            self.emit_changed(&[id]);
            return;
        };
        post.state = PostState::Downloading;
        self.gates.remove(&site.id);
        let Some(post) = self.post_mut(&id) else { return };
        let (max_mb, max_secs) = if post.manual { (None, None) } else { (site.auto_download_limit_mb, site.auto_download_secs) };
        let post = post.clone();
        self.emit(PostsEvent::Changed(vec![post.clone()]));
        let (tx, dir) = (self.tx.clone(), self.global_dir.clone());
        let key = id.clone();
        let task = tokio::spawn(async move {
            let outcome = runner::download(site, post, dir, max_mb, max_secs).await;
            let _ = tx.send(PostsMsg::Downloaded(id, outcome));
        });
        self.cancels.insert(key, task.abort_handle());
    }

    /// Handles the result of background work.
    pub(crate) fn on_msg(&mut self, msg: PostsMsg) {
        match msg {
            PostsMsg::Checked(report) => self.on_checked(report),
            PostsMsg::AccountChecking { site_id, name, on } => {
                let key = (site_id, name);
                let changed = if on { self.checking_accounts.insert(key) } else { self.checking_accounts.remove(&key) };
                if changed {
                    self.emit_status();
                }
            }
            PostsMsg::Waiting { site_id, name, holder } => {
                let key = (site_id, name);
                let changed = match holder {
                    Some(h) => self.in_flight.contains(&key) && self.started.contains(&key) && self.waiting.insert(key, h.clone()).as_ref() != Some(&h),
                    None => self.waiting.remove(&key).is_some(),
                };
                if changed {
                    self.emit_status();
                }
            }
            PostsMsg::Downloaded(id, outcome) => self.on_downloaded(&id, outcome),
            PostsMsg::FilesSynced(found) => self.on_files_synced(found),
            PostsMsg::Stream { id, result: Ok(url) } => self.open_stream(&id, &url),
            PostsMsg::Stream { result: Err(e), .. } => {
                self.notice(format!("Could not get the stream link: {e}"));
                self.log(format!("Posts: stream link failed: {e}"));
            }
            PostsMsg::Notified(lines) => lines.into_iter().for_each(|l| self.log(l)),
            PostsMsg::ChannelResolved { site_id, user, profile, result } => self.on_channel_resolved(site_id, &user, &profile, result),
        }
        self.tick();
    }

    /// Merges a finished check into the library and queues what is new.
    fn on_checked(&mut self, report: CycleReport) {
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
            if p.state == PostState::Failed && p.attempts < super::MAX_ATTEMPTS && auto_sites.contains(&p.site_id) {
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
    fn prune_dismissed(&mut self, site_id: SiteId, account: &str, listed: &[String]) {
        let listed: HashSet<&str> = listed.iter().map(String::as_str).collect();
        let keep = super::model::DISMISSED_KEEP_DAYS * SECS_PER_DAY;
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
    fn notify_new(&self, site_id: SiteId, account: &str, added: &[Post]) {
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
        let msg = super::new_posts_message(account, added);
        let folder = site.output_folder(&self.global_dir);
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let _ = tx.send(PostsMsg::Notified(runner::send_notification(msg, targets, folder).await));
        });
    }

    fn on_downloaded(&mut self, id: &str, out: DownloadOutcome) {
        if self.cancels.remove(id).is_none() {
            return;
        }
        let gate = self.post(id).and_then(|p| self.cfg.site(p.site_id)).map(|s| (s.id, s.next_download_wait()));
        if let Some((site_id, wait)) = gate {
            self.gates.insert(site_id, (Instant::now() + wait, now_secs() + wait.as_secs()));
        }
        let mut log = None;
        let mut notice = None;
        let mut replaced: Option<String> = None;
        if let Some(p) = self.post_mut(id) {
            p.has_thumb = out.has_thumb;
            p.manual = false;
            let replacing = p.hq_want && p.file.is_some();
            p.hq_want = false;
            if p.state != PostState::Removed {
                match out.file {
                    Err(e) if replacing => {
                        p.state = PostState::Ready;
                        p.error.clear();
                        p.error_at = None;
                        log = Some(format!("Posts: high-quality download of {} failed: {e}", p.id));
                        notice = Some(format!("High-quality download failed: {e}"));
                    }
                    Err(e) if out.skipped => {
                        p.state = PostState::Remote;
                        log = Some(format!("Posts: {} skipped: {e}", p.id));
                        p.error = e;
                        p.error_at = Some(now_secs());
                    }
                    Ok(path) => {
                        p.posted_at = p.posted_at.or(out.posted_at);
                        p.duration = p.duration.or(out.duration);
                        p.state = PostState::Ready;
                        if out.hq {
                            replaced = p.file.take().filter(|old| *old != path);
                        }
                        p.file = Some(path);
                        p.hq = out.hq;
                        p.error.clear();
                        p.error_at = None;
                    }
                    Err(e) => {
                        p.state = PostState::Failed;
                        p.attempts = p.attempts.saturating_add(1);
                        log = Some(format!("Posts: download of {} failed: {e}", p.id));
                        p.error = e;
                        p.error_at = Some(now_secs());
                    }
                }
            }
        }
        if let Some(old) = replaced {
            let _ = ops::delete(Path::new(&old), DeleteMode::Permanent);
        }
        let mut changed = vec![id.to_string()];
        changed.extend(self.split_photos(id, &out.photos));
        self.save_lib();
        self.emit_changed(&changed);
        if let Some(l) = log {
            self.log(l);
        }
        if let Some(n) = notice {
            self.notice(n);
        }
    }

    /// Makes one card per photo of a downloaded photo post; returns the ids of the new cards.
    fn split_photos(&mut self, id: &str, photos: &[PhotoFile]) -> Vec<String> {
        let Some(base) = self.post(id).filter(|p| p.state == PostState::Ready && !photos.is_empty()).cloned() else { return Vec::new() };
        let total = photos.len();
        if let Some(p) = self.post_mut(id) {
            p.photo = true;
            p.duration = None;
            p.title = photo_title(&base.title, 1, total);
        }
        let mut added = Vec::new();
        for (i, photo) in photos.iter().enumerate().skip(1) {
            let card_id = photo_id(id, i + 1);
            if self.posts.iter().any(|p| p.id == card_id) {
                continue;
            }
            self.posts.push(Post {
                id: card_id.clone(),
                title: photo_title(&base.title, i + 1, total),
                file: Some(photo.file.clone()),
                has_thumb: photo.has_thumb,
                duration: None,
                photo: true,
                image_urls: Vec::new(),
                video_url: None,
                error: String::new(),
                error_at: None,
                attempts: 0,
                manual: false,
                viewed: false,
                viewed_at: None,
                opened_at: None,
                starred: false,
                ..base.clone()
            });
            added.push(card_id);
        }
        added
    }

    /// True when the post has no usable file on disk and may be re-linked to one.
    fn needs_file(p: &Post) -> bool {
        match p.state {
            PostState::Remote | PostState::Failed => true,
            PostState::Ready => !p.file.as_deref().is_some_and(|f| Path::new(f).is_file()),
            _ => false,
        }
    }

    /// Scans the download folders in the background for files whose names hold the ids of posts that are not saved.
    fn sync_files(&self) {
        let mut roots: Vec<std::path::PathBuf> = self.cfg.sites.iter().map(|s| s.output_folder(&self.global_dir)).collect();
        roots.sort();
        roots.dedup();
        let posts: Vec<(String, bool, bool)> = self.posts.iter().map(|p| (p.id.clone(), p.photo, Self::needs_file(p))).collect();
        self.notice("Syncing posts with the files on disk…");
        let tx = self.tx.clone();
        tokio::task::spawn_blocking(move || {
            let _ = tx.send(PostsMsg::FilesSynced(runner::find_files_by_id(&roots, &posts)));
        });
    }

    /// Marks the posts that are still unsaved as saved at the files the scan found.
    fn on_files_synced(&mut self, found: Vec<(String, String)>) {
        let mut changed = Vec::new();
        for (id, path) in found {
            let Some(p) = self.post_mut(&id).filter(|p| Self::needs_file(&**p)) else { continue };
            p.file = Some(path);
            p.state = PostState::Ready;
            p.error.clear();
            p.error_at = None;
            p.attempts = 0;
            changed.push(id);
        }
        if !changed.is_empty() {
            self.save_lib();
            self.emit_changed(&changed);
        }
        self.notice(match changed.len() {
            0 => "Sync finished: no posts were re-linked".to_string(),
            1 => "Sync finished: 1 post was re-linked to its file".to_string(),
            n => format!("Sync finished: {n} posts were re-linked to their files"),
        });
    }

    /// Applies a command from a front end.
    pub fn handle(&mut self, cmd: PostsCommand) {
        match cmd {
            PostsCommand::CheckNow => {
                let sites: Vec<PostSite> = self.cfg.sites.iter().filter(|s| Self::active(s) && !self.checking.contains(&s.id)).cloned().collect();
                for site in sites {
                    self.start_check(site);
                }
                self.emit_status();
            }
            PostsCommand::SetAccountSettings { site_id, name, priority, tikwm } => self.set_account_settings(site_id, &name, priority, tikwm),
            PostsCommand::SetAccountPriorities(changes) => self.set_account_priorities(changes),
            PostsCommand::SetPaused(paused) => {
                for site in &mut self.cfg.sites {
                    site.paused = paused;
                }
                self.save_cfg();
                self.emit_config();
                self.emit_status();
            }
            PostsCommand::Play(id) => self.play(&id),
            PostsCommand::OpenPage(id) => {
                if let Some(url) = self.post(&id).map(|p| p.url.clone()) {
                    ops::open_detached(url);
                }
            }
            PostsCommand::OpenProfile(id) => {
                let url = self.post(&id).and_then(|p| {
                    let site = self.cfg.sites.iter().find(|s| s.id == p.site_id)?;
                    let acct = site.accounts.iter().find(|a| a.name == p.account)?;
                    Some(super::gallerydl::profile_url(&acct.url))
                });
                if let Some(url) = url {
                    ops::open_detached(url);
                }
            }
            PostsCommand::Reveal(id) => {
                let file = self.post(&id).and_then(|p| p.file.clone());
                if let Some(Err(e)) = file.map(|f| ops::reveal(Path::new(&f))) {
                    self.notice(format!("Could not open the folder: {e}"));
                }
            }
            PostsCommand::Delete(id) => match self.trash(&id) {
                Ok(note) => {
                    // A deleted video counts as viewed, also if it is restored later.
                    if let Some(p) = self.post_mut(&id).filter(|p| !p.photo) {
                        p.viewed = true;
                        p.viewed_at = Some(now_secs());
                        p.opened_at = None;
                    }
                    self.save_lib();
                    self.emit_changed(&[id]);
                    self.notice(note);
                }
                Err(e) => self.notice(format!("Could not delete: {e}")),
            },
            PostsCommand::Dismiss(id) => {
                if let Some(p) = self.post_mut(&id).filter(|p| matches!(p.state, PostState::Remote | PostState::Failed)) {
                    p.dismiss(now_secs());
                }
                self.save_lib();
                self.emit_changed(&[id]);
            }
            PostsCommand::RestoreStarred(id) => {
                if let Some(p) = self.post_mut(&id).filter(|p| p.state == PostState::Removed && p.can_restore()) {
                    p.restore_starred();
                }
                self.save_lib();
                self.emit_changed(&[id]);
            }
            PostsCommand::Download(id) => {
                if let Some(p) = self.post_mut(&id).filter(|p| matches!(p.state, PostState::Remote | PostState::Failed)) {
                    p.state = PostState::Queued;
                    p.attempts = 0;
                    p.manual = true;
                    p.error.clear();
                    p.error_at = None;
                }
                self.save_lib();
                self.emit_changed(&[id]);
            }
            PostsCommand::DownloadHq(id) => {
                let wanted = |p: &Post| !p.photo && !p.hq && super::tiktokphoto::is_tiktok_url(&p.url) && matches!(p.state, PostState::Remote | PostState::Failed | PostState::Ready | PostState::Queued);
                if let Some(p) = self.post_mut(&id).filter(|p| wanted(&**p)) {
                    if p.state != PostState::Queued {
                        p.state = PostState::Queued;
                        p.attempts = 0;
                        p.error.clear();
                        p.error_at = None;
                    }
                    p.manual = true;
                    p.hq_want = true;
                }
                self.save_lib();
                self.emit_changed(&[id]);
            }
            PostsCommand::CancelDownload(id) => self.cancel_download(&id),
            PostsCommand::SetViewed { ids, viewed } => {
                for p in self.posts.iter_mut().filter(|p| ids.contains(&p.id)) {
                    p.viewed = viewed;
                    p.viewed_at = viewed.then(now_secs);
                    p.opened_at = None;
                }
                self.save_lib();
                self.emit_changed(&ids);
            }
            PostsCommand::SetOpened(ids) => {
                let cfg = &self.cfg;
                let mut changed = Vec::new();
                for p in self.posts.iter_mut().filter(|p| ids.contains(&p.id) && !p.viewed && p.opened_at.is_none()) {
                    if cfg.site(p.site_id).is_none_or(|s| s.mark_on_open) {
                        p.opened_at = Some(now_secs());
                        changed.push(p.id.clone());
                    }
                }
                if !changed.is_empty() {
                    self.save_lib();
                    self.emit_changed(&changed);
                }
            }
            PostsCommand::SetStarred { id, starred } => {
                if let Some(p) = self.post_mut(&id) {
                    p.starred = starred;
                }
                self.save_lib();
                self.emit_changed(&[id]);
            }
            PostsCommand::AddSite(site) => self.add_site(site),
            PostsCommand::UpdateSite(site) => self.update_site(site),
            PostsCommand::RemoveSite(id) => self.remove_site(id),
            PostsCommand::AddAccount { site_id, input } => self.add_account(site_id, &input),
            PostsCommand::AddAccountToPreset { preset, input } => self.add_account_to_preset(preset, &input),
            PostsCommand::RemoveAccount { site_id, name } => self.remove_account(site_id, &name),
            PostsCommand::CheckAccount { site_id, name } => self.check_account_now(site_id, &name),
            PostsCommand::SetLog { site_id, target, stderr, on } => self.set_log(site_id, &target, stderr, on),
            PostsCommand::SyncFiles => self.sync_files(),
            PostsCommand::OpenOutputDir(id) => {
                if let Some(site) = self.cfg.site(id) {
                    let dir = site.output_folder(&self.global_dir);
                    let _ = std::fs::create_dir_all(&dir);
                    ops::open_detached(dir);
                }
            }
        }
        self.tick();
    }

    fn add_site(&mut self, mut site: PostSite) {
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

    fn update_site(&mut self, site: PostSite) {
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

    fn remove_site(&mut self, site_id: SiteId) {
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

    fn set_log(&mut self, site_id: SiteId, target: &LogTarget, stderr: bool, on: bool) {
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

    fn add_account(&mut self, site_id: SiteId, input: &str) {
        if let Some((user, profile)) = super::model::tiktok_video_owner(input) {
            let Some((exe, ua, device)) = self.cfg.site(site_id).map(|s| (s.exe_or_default().to_string(), super::model::checker_user_agent(s), s.device_id.clone())) else { return };
            self.notice(format!("Resolving @{user}…"));
            let (tx, video) = (self.tx.clone(), input.trim().to_string());
            tokio::spawn(async move {
                let result = runner::resolve_channel_id(exe, ua, device, video).await;
                let _ = tx.send(PostsMsg::ChannelResolved { site_id, user, profile, result });
            });
            return;
        }
        let Some(mut account) = self.cfg.site(site_id).and_then(|s| s.account_from_input(input)) else {
            let msg = self.cfg.site(site_id).map_or(super::model::INVALID_ACCOUNT_INPUT, |s| s.input_error(input));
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
    fn on_channel_resolved(&mut self, site_id: SiteId, user: &str, profile: &str, result: Result<String, String>) {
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
    fn add_account_to_preset(&mut self, preset: Preset, input: &str) {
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
    fn set_account_settings(&mut self, site_id: SiteId, name: &str, priority: CheckPriority, tikwm: Option<bool>) {
        let Some(acct) = self.cfg.site_mut(site_id).and_then(|s| s.accounts.iter_mut().find(|a| a.name == name)) else { return };
        if acct.priority == priority && acct.tikwm == tikwm {
            return;
        }
        let priority_changed = acct.priority != priority;
        acct.priority = priority;
        acct.tikwm = tikwm;
        if priority_changed {
            self.pull_in_check(site_id, name, priority);
        }
        self.save_cfg();
        self.emit_config();
        self.emit_status();
    }

    /// Sets several accounts' priorities, saving and reporting once.
    fn set_account_priorities(&mut self, changes: Vec<(SiteId, String, CheckPriority)>) {
        let mut changed = false;
        for (site_id, name, priority) in changes {
            let Some(acct) = self.cfg.site_mut(site_id).and_then(|s| s.accounts.iter_mut().find(|a| a.name == name)) else { continue };
            if acct.priority != priority {
                acct.priority = priority;
                self.pull_in_check(site_id, &name, priority);
                changed = true;
            }
        }
        if changed {
            self.save_cfg();
            self.emit_config();
            self.emit_status();
        }
    }

    /// Brings an account's next check forward when its new interval is shorter than the wait left.
    fn pull_in_check(&mut self, site_id: SiteId, name: &str, priority: CheckPriority) {
        let latest = self.cfg.site(site_id).map(|s| Instant::now() + Duration::from_secs(s.interval_for(priority)));
        if let (Some(latest), Some(t)) = (latest, self.next_check.get_mut(&(site_id, name.to_string()))) {
            *t = (*t).min(latest);
        }
    }

    fn remove_account(&mut self, site_id: SiteId, name: &str) {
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

    /// Removes the matching posts and their thumbnails; returns their ids.
    fn take_posts(&mut self, matches: impl Fn(&Post) -> bool) -> Vec<String> {
        for p in self.posts.iter().filter(|p| matches(p)) {
            let _ = std::fs::remove_file(p.thumb_path());
        }
        let ids = self.posts.iter().filter(|p| matches(p)).map(|p| p.id.clone()).collect();
        self.posts.retain(|p| !matches(p));
        ids
    }

    /// Opens the downloaded file, else the stream or the post page, and marks it viewed.
    fn play(&mut self, id: &str) {
        let Some(post) = self.post(id).cloned() else { return };
        let file = post.file.as_deref().filter(|f| post.state == PostState::Ready && Path::new(f).is_file());
        if file.is_none() {
            if let Some(site) = self.cfg.site(post.site_id).filter(|s| s.open_m3u8).cloned() {
                self.notice("Getting the stream link…");
                let (tx, url, id) = (self.tx.clone(), post.url.clone(), id.to_string());
                tokio::spawn(async move {
                    let _ = tx.send(PostsMsg::Stream { id, result: runner::resolve_m3u8(site, url).await });
                });
                return;
            }
        }
        match file {
            Some(f) => player::open_file(Path::new(f), &self.player_command(&post)),
            None => ops::open_detached(post.url.clone()),
        }
        self.after_open(id, post.site_id, Ok(()));
    }

    /// Plays a resolved stream URL in the site's player.
    fn open_stream(&mut self, id: &str, url: &str) {
        let Some(post) = self.post(id).cloned() else { return };
        let (site_id, player) = (post.site_id, self.player_command(&post));
        let result = runner::play_stream(&player, url, id).map_err(|e| format!("Could not play the stream: {e}"));
        self.after_open(id, site_id, result);
    }

    /// Dims the post after a successful open, or reports the failure.
    fn after_open(&mut self, id: &str, site_id: SiteId, result: Result<(), String>) {
        match result {
            Ok(()) if self.cfg.site(site_id).is_none_or(|s| s.mark_on_open) => {
                if let Some(p) = self.post_mut(id).filter(|p| !p.viewed) {
                    p.opened_at = Some(now_secs());
                    self.save_lib();
                    self.emit_changed(&[id.to_string()]);
                }
            }
            Ok(()) => {}
            Err(e) => self.notice(e),
        }
    }

    /// Recycles the post's file and empty folder, then resets the post to not saved; returns a status message.
    fn trash(&mut self, id: &str) -> Result<String, String> {
        let Some(post) = self.post(id).cloned() else { return Ok(String::new()) };
        let root = self.cfg.site(post.site_id).map(|s| s.output_folder(&self.global_dir));
        let abs = |p: &Path| std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
        let found = post.file.as_deref().map(|f| abs(Path::new(f))).filter(|p| p.is_file()).or_else(|| {
            post.file.as_ref()?;
            let dir = root.as_deref()?;
            runner::find_by_id(dir, &post.id, 3)
        });
        let note = match (&post.file, found) {
            (_, Some(path)) => {
                ops::delete(&path, DeleteMode::Trash)?;
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let folder = match (&root, path.parent()) {
                    (Some(root), Some(dir)) => ops::remove_empty_folder(dir, root, DeleteMode::Permanent),
                    _ => String::new(),
                };
                format!("Moved {name} to the recycle bin{folder}")
            }
            (Some(f), None) => format!("File not found at {f}; marked the post as not saved"),
            (None, None) => "No file to delete".to_string(),
        };
        if let Some(p) = self.post_mut(id) {
            p.file = None;
            p.state = PostState::Remote;
            p.error.clear();
            p.error_at = None;
            p.dismiss(now_secs());
            p.attempts = 0;
        }
        Ok(note)
    }

    /// Dismisses unstarred posts older than their site's auto-delete age, deleting the files of the saved ones.
    /// Queued and downloading posts are left until they finish.
    fn sweep(&mut self) {
        let now = now_secs();
        let limits: HashMap<SiteId, u64> =
            self.cfg.sites.iter().filter_map(|s| s.auto_delete_days.map(|d| (s.id, d.saturating_mul(SECS_PER_DAY)))).collect();
        let old: Vec<(String, String, bool)> = self
            .posts
            .iter()
            .filter(|p| !p.starred && matches!(p.state, PostState::Ready | PostState::Remote | PostState::Failed))
            .filter(|p| limits.get(&p.site_id).is_some_and(|max| now.saturating_sub(p.found_at) >= *max))
            .map(|p| (p.id.clone(), p.log_label(), p.state == PostState::Ready))
            .collect();
        let mut ids = Vec::new();
        let mut messages = Vec::new();
        for (id, name, saved) in old {
            // A file that could not be deleted keeps its post, to be tried again at the next sweep.
            if saved && self.trash(&id).is_err() {
                continue;
            }
            if let Some(p) = self.post_mut(&id) {
                p.dismiss(now);
            }
            let action = if saved { "auto-deleted" } else { "auto-dismissed" };
            messages.push(format!("Posts: {action} {name} (unstarred post)"));
            ids.push(id);
        }
        if !ids.is_empty() {
            self.save_lib();
            self.emit_changed(&ids);
            for message in messages {
                self.log(message);
            }
        }
    }
}

/// Download order of a queued post; the smallest goes first.
fn order_key(p: &Post) -> (u8, u64, u64) {
    if p.manual {
        (0, p.found_at, u64::from(p.num))
    } else if p.num > 0 && gallerydl::is_snap_story_url(&p.url) {
        (1, p.sort_time(), u64::from(p.num))
    } else {
        (2, u64::MAX - p.sort_time(), u64::from(p.num))
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::testutil::Sandbox;
    use tokio::sync::mpsc::{self, UnboundedReceiver};

    fn monitor() -> (PostsMonitor, UnboundedReceiver<PolicyEvent>) {
        let (ev_tx, ev_rx) = mpsc::unbounded_channel();
        let (tx, _rx) = mpsc::unbounded_channel();
        (PostsMonitor::new(ev_tx, tx, "out".into()), ev_rx)
    }

    fn drain(rx: &mut UnboundedReceiver<PolicyEvent>) -> Vec<PostsEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = rx.try_recv() {
            if let PolicyEvent::Posts(e) = ev {
                out.push(e);
            }
        }
        out
    }

    fn paused_site(name: &str) -> PostSite {
        PostSite { name: name.into(), url_template: "https://x.test/@{username}".into(), paused: true, ..Default::default() }
    }

    #[test]
    fn queuing_an_account_check_skips_duplicates_and_removal_drops_it() {
        let _sb = Sandbox::new("posts-acct-queue");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let _guard = rt.enter();
        let (mut m, _rx) = monitor();
        m.handle(PostsCommand::AddSite(paused_site("Test")));
        let site_id = m.cfg.sites[0].id;
        m.handle(PostsCommand::AddAccount { site_id, input: "alice".into() });
        m.queue_account_check(site_id, "alice");
        m.queue_account_check(site_id, "alice");
        assert_eq!(m.account_queue.get(&site_id).map(|q| q.len()), Some(1));
        m.handle(PostsCommand::RemoveAccount { site_id, name: "alice".into() });
        assert!(m.account_queue.get(&site_id).is_none_or(|q| q.is_empty()));
    }

    #[test]
    fn a_checked_report_stores_the_latest_post_id_and_keeps_it_when_absent() {
        let _sb = Sandbox::new("posts-latest-id");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let _guard = rt.enter();
        let (mut m, _rx) = monitor();
        m.handle(PostsCommand::AddSite(paused_site("Test")));
        let site_id = m.cfg.sites[0].id;
        m.handle(PostsCommand::AddAccount { site_id, input: "alice".into() });
        let report = |latest: Option<&str>| CycleReport {
            site_ids: vec![site_id],
            accounts: vec![runner::AccountReport {
                site_id,
                name: "alice".into(),
                new_posts: Vec::new(),
                no_video: Vec::new(),
                error: None,
                channel_id: None,
                lookups: Vec::new(),
                latest_id: latest.map(String::from),
                backlog: 0,
                listed: None,
            }],
        };
        m.on_checked(report(Some("7")));
        assert_eq!(m.cfg.sites[0].accounts[0].latest_id.as_deref(), Some("7"));
        m.on_checked(report(None));
        assert_eq!(m.cfg.sites[0].accounts[0].latest_id.as_deref(), Some("7"));
    }

    #[test]
    fn an_account_stays_unbaselined_until_its_backlog_is_added() {
        let _sb = Sandbox::new("posts-backlog");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let _guard = rt.enter();
        let (mut m, _rx) = monitor();
        m.handle(PostsCommand::AddSite(paused_site("Test")));
        let site_id = m.cfg.sites[0].id;
        m.handle(PostsCommand::AddAccount { site_id, input: "alice".into() });
        let report = |backlog: usize| CycleReport {
            site_ids: vec![site_id],
            accounts: vec![runner::AccountReport {
                site_id,
                name: "alice".into(),
                new_posts: Vec::new(),
                no_video: Vec::new(),
                error: None,
                channel_id: None,
                lookups: Vec::new(),
                latest_id: None,
                backlog,
                listed: None,
            }],
        };
        m.on_checked(report(7));
        assert!(!m.cfg.sites[0].accounts[0].baselined);
        m.on_checked(report(0));
        assert!(m.cfg.sites[0].accounts[0].baselined);
        m.on_checked(report(3));
        assert!(m.cfg.sites[0].accounts[0].baselined);
    }

    #[test]
    fn queued_snaps_download_oldest_first_before_other_posts() {
        let _sb = Sandbox::new("posts-queue-order");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let _guard = rt.enter();
        let (mut m, _rx) = monitor();
        let post = |id: &str, at: u64, num: u32| Post {
            id: id.into(),
            posted_at: Some(at),
            num,
            url: if num > 0 { "https://www.snapchat.com/@a/xyz".into() } else { String::new() },
            state: PostState::Queued,
            ..Default::default()
        };
        m.posts = vec![post("new", 900, 0), post("snap_b", 500, 2), post("snap_a", 500, 1), post("snap_old", 100, 3)];
        let now = Instant::now();
        assert_eq!(m.next_queued(now).as_deref(), Some("snap_old"));
        m.post_mut("snap_old").unwrap().state = PostState::Ready;
        assert_eq!(m.next_queued(now).as_deref(), Some("snap_a"));
        m.post_mut("snap_a").unwrap().state = PostState::Ready;
        m.post_mut("snap_b").unwrap().state = PostState::Ready;
        assert_eq!(m.next_queued(now).as_deref(), Some("new"));
    }

    fn instagram_site() -> PostSite {
        PostSite { name: "Insta".into(), ..PostSite::from_preset(Preset::Instagram) }
    }

    fn file_card(site_id: SiteId, id: &str, at: u64, num: u32) -> Post {
        Post { id: id.into(), site_id, account: "a".into(), posted_at: Some(at), num, url: "https://www.instagram.com/p/x/".into(), state: PostState::Queued, ..Default::default() }
    }

    #[test]
    fn files_of_a_site_download_one_at_a_time_newest_post_first_in_file_order() {
        let _sb = Sandbox::new("posts-paced-order");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let _guard = rt.enter();
        let (mut m, _rx) = monitor();
        m.handle(PostsCommand::AddSite(instagram_site()));
        let id = m.cfg.sites[0].id;
        m.posts = vec![file_card(id, "old", 100, 1), file_card(id, "new_2", 900, 2), file_card(id, "new", 900, 1)];
        let now = Instant::now();
        assert_eq!(m.next_queued(now).as_deref(), Some("new"));
        m.post_mut("new").unwrap().state = PostState::Downloading;
        assert_eq!(m.next_queued(now), None);
        m.post_mut("new").unwrap().state = PostState::Ready;
        assert_eq!(m.next_queued(now).as_deref(), Some("new_2"));
    }

    #[test]
    fn an_idle_site_starts_at_once_and_the_wait_after_a_download_shows_on_the_next_card_only() {
        let _sb = Sandbox::new("posts-paced-wait");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let _guard = rt.enter();
        let (mut m, _rx) = monitor();
        m.handle(PostsCommand::AddSite(instagram_site()));
        let id = m.cfg.sites[0].id;
        m.posts = vec![file_card(id, "p", 900, 1), file_card(id, "p_2", 900, 2)];
        let now = Instant::now();
        m.drop_expired_gates(now);
        assert!(m.gates.is_empty());
        assert_eq!(m.next_queued(now).as_deref(), Some("p"));
        let unix = now_secs() + 45;
        m.gates.insert(id, (now + Duration::from_secs(45), unix));
        assert_eq!(m.next_queued(now), None);
        m.update_waits();
        assert_eq!(m.post("p").unwrap().wait_until, Some(unix));
        assert_eq!(m.post("p_2").unwrap().wait_until, None);
        let later = now + Duration::from_secs(200);
        assert_eq!(m.next_queued(later).as_deref(), Some("p"));
    }

    #[test]
    fn a_site_downloads_while_another_site_is_downloading() {
        let _sb = Sandbox::new("posts-per-site-cap");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let _guard = rt.enter();
        let (mut m, _rx) = monitor();
        m.handle(PostsCommand::AddSite(instagram_site()));
        m.handle(PostsCommand::AddSite(PostSite { name: "Insta 2".into(), ..instagram_site() }));
        let (a, b) = (m.cfg.sites[0].id, m.cfg.sites[1].id);
        let mut busy = file_card(a, "a1", 900, 1);
        busy.state = PostState::Downloading;
        m.posts = vec![busy, file_card(a, "a2", 900, 2), file_card(b, "b1", 900, 1)];
        assert_eq!(m.next_queued(Instant::now()).as_deref(), Some("b1"));
    }

    #[test]
    fn an_unused_wait_is_dropped_once_the_queue_is_empty() {
        let _sb = Sandbox::new("posts-paced-drop");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let _guard = rt.enter();
        let (mut m, _rx) = monitor();
        m.handle(PostsCommand::AddSite(instagram_site()));
        let id = m.cfg.sites[0].id;
        let now = Instant::now();
        m.gates.insert(id, (now, now_secs()));
        m.drop_expired_gates(now + Duration::from_secs(1));
        assert!(m.gates.is_empty());
    }

    #[test]
    fn a_site_without_gallery_dl_waits_between_downloads_too() {
        let _sb = Sandbox::new("posts-plain-wait");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let _guard = rt.enter();
        let (mut m, _rx) = monitor();
        m.handle(PostsCommand::AddSite(PostSite { name: "Plain".into(), download_wait_secs: 20, download_jitter_secs: 0, ..Default::default() }));
        let id = m.cfg.sites[0].id;
        let mut card = file_card(id, "p", 900, 0);
        card.state = PostState::Downloading;
        m.posts = vec![card, file_card(id, "q", 800, 0)];
        m.cancels.insert("p".into(), tokio::spawn(async {}).abort_handle());
        m.on_downloaded("p", DownloadOutcome { file: Ok("f.mp4".into()), has_thumb: false, skipped: false, posted_at: None, duration: None, photos: Vec::new(), hq: false });
        let now = Instant::now();
        assert!(m.gates.contains_key(&id));
        assert_eq!(m.next_queued(now), None);
        assert_eq!(m.next_queued(now + Duration::from_secs(21)).as_deref(), Some("q"));
    }

    fn tiktok_card(site_id: SiteId, id: &str, file: &Path) -> Post {
        Post {
            id: id.into(),
            site_id,
            account: "alice".into(),
            url: format!("https://www.tiktok.com/@alice/video/{id}"),
            state: PostState::Downloading,
            file: Some(file.to_string_lossy().into_owned()),
            hq_want: true,
            manual: true,
            ..Default::default()
        }
    }

    fn hq_outcome(file: Result<String, String>, hq: bool) -> DownloadOutcome {
        DownloadOutcome { file, has_thumb: false, skipped: false, posted_at: None, duration: None, photos: Vec::new(), hq }
    }

    #[test]
    fn a_high_quality_request_keeps_the_saved_file_and_marks_the_post() {
        let _sb = Sandbox::new("posts-hq-request");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let _guard = rt.enter();
        let (mut m, _rx, site_id) = monitor_with_account();
        let mut card = tiktok_card(site_id, "7", Path::new("old.mp4"));
        (card.state, card.hq_want, card.manual) = (PostState::Ready, false, false);
        m.posts = vec![card];
        m.handle(PostsCommand::DownloadHq("7".into()));
        let p = m.post("7").unwrap();
        assert!(p.hq_want && p.manual);
        assert_eq!(p.file.as_deref(), Some("old.mp4"));
        assert!(matches!(p.state, PostState::Queued | PostState::Downloading));
    }

    #[test]
    fn a_high_quality_request_is_ignored_for_hq_photo_and_other_site_posts() {
        let _sb = Sandbox::new("posts-hq-ignored");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let _guard = rt.enter();
        let (mut m, _rx, site_id) = monitor_with_account();
        let base = |id: &str| Post { state: PostState::Ready, hq_want: false, manual: false, ..tiktok_card(site_id, id, Path::new("a.mp4")) };
        let mut hq = base("1");
        hq.hq = true;
        let mut photo = base("2");
        photo.photo = true;
        let mut other = base("3");
        other.url = "https://www.instagram.com/p/3/".into();
        m.posts = vec![hq, photo, other];
        for id in ["1", "2", "3"] {
            m.handle(PostsCommand::DownloadHq(id.into()));
            let p = m.post(id).unwrap();
            assert!(!p.hq_want && p.state == PostState::Ready, "post {id}");
        }
    }

    #[test]
    fn a_high_quality_file_replaces_the_saved_one() {
        let _sb = Sandbox::new("posts-hq-replace");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let _guard = rt.enter();
        let (mut m, _rx, site_id) = monitor_with_account();
        let dir = std::env::temp_dir().join(format!("jjdlp-hq-replace-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (old, new) = (dir.join("old_720.mp4"), dir.join("new.mp4"));
        std::fs::write(&old, b"sd").unwrap();
        std::fs::write(&new, b"hq").unwrap();
        m.posts = vec![tiktok_card(site_id, "7", &old)];
        m.cancels.insert("7".into(), tokio::spawn(async {}).abort_handle());
        m.on_downloaded("7", hq_outcome(Ok(new.to_string_lossy().into_owned()), true));
        let p = m.post("7").unwrap();
        assert!(p.hq && !p.hq_want && p.state == PostState::Ready);
        assert_eq!(p.file.as_deref(), new.to_str());
        assert!(!old.exists() && new.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_high_quality_download_keeps_the_saved_file() {
        let _sb = Sandbox::new("posts-hq-failed");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let _guard = rt.enter();
        let (mut m, _rx, site_id) = monitor_with_account();
        m.posts = vec![tiktok_card(site_id, "7", Path::new("old.mp4"))];
        m.cancels.insert("7".into(), tokio::spawn(async {}).abort_handle());
        m.on_downloaded("7", hq_outcome(Err("tikwm could not make the video".into()), false));
        let p = m.post("7").unwrap();
        assert!(!p.hq && !p.hq_want && p.state == PostState::Ready);
        assert_eq!(p.file.as_deref(), Some("old.mp4"));
        assert!(p.error.is_empty());
    }

    #[test]
    fn a_failed_high_quality_download_of_an_unsaved_post_fails_it() {
        let _sb = Sandbox::new("posts-hq-failed-new");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let _guard = rt.enter();
        let (mut m, _rx, site_id) = monitor_with_account();
        let mut card = tiktok_card(site_id, "7", Path::new("x.mp4"));
        card.file = None;
        m.posts = vec![card];
        m.cancels.insert("7".into(), tokio::spawn(async {}).abort_handle());
        m.on_downloaded("7", hq_outcome(Err("tikwm did not finish within 60s".into()), false));
        let p = m.post("7").unwrap();
        assert!(!p.hq && !p.hq_want && p.state == PostState::Failed);
        assert_eq!(p.error, "tikwm did not finish within 60s");
    }

    #[test]
    fn cancelling_a_high_quality_replacement_restores_the_saved_post() {
        let _sb = Sandbox::new("posts-hq-cancel");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let _guard = rt.enter();
        let (mut m, _rx, site_id) = monitor_with_account();
        let mut card = tiktok_card(site_id, "7", Path::new("old.mp4"));
        card.state = PostState::Queued;
        m.posts = vec![card];
        m.cancel_download("7");
        let p = m.post("7").unwrap();
        assert!(p.state == PostState::Ready && !p.hq_want && !p.manual);
        assert_eq!(p.file.as_deref(), Some("old.mp4"));
    }

    #[test]
    fn account_settings_save_the_priority_and_the_tikwm_choice() {
        let _sb = Sandbox::new("posts-account-settings");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let _guard = rt.enter();
        let (mut m, _rx, site_id) = monitor_with_account();
        m.handle(PostsCommand::SetAccountSettings { site_id, name: "alice".into(), priority: CheckPriority::Normal, tikwm: Some(true) });
        let acct = &m.cfg.site(site_id).unwrap().accounts[0];
        assert_eq!((acct.priority, acct.tikwm), (CheckPriority::Normal, Some(true)));
        m.handle(PostsCommand::SetAccountSettings { site_id, name: "alice".into(), priority: CheckPriority::Normal, tikwm: None });
        assert_eq!(m.cfg.site(site_id).unwrap().accounts[0].tikwm, None);
    }

    #[test]
    fn adding_a_site_reports_it_and_rejects_duplicates() {
        let _sb = Sandbox::new("posts-add");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let _guard = rt.enter();
        let (mut m, mut rx) = monitor();
        drain(&mut rx);
        m.handle(PostsCommand::AddSite(paused_site("Test")));
        let evs = drain(&mut rx);
        assert!(evs.iter().any(|e| matches!(e, PostsEvent::SiteAdded { name, .. } if name == "Test")));
        assert!(evs.iter().any(|e| matches!(e, PostsEvent::Config(c) if c.name_taken("test"))));
        m.handle(PostsCommand::AddSite(paused_site("test")));
        assert!(drain(&mut rx).iter().any(|e| matches!(e, PostsEvent::Notice(n) if n.contains("already exists"))));
    }

    #[test]
    fn a_photo_post_becomes_one_card_per_photo() {
        let _sb = Sandbox::new("posts-photos");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let _guard = rt.enter();
        let (mut m, _rx) = monitor();
        let base = Post { id: "7".into(), account: "someone".into(), title: "hi".into(), duration: Some(9), state: PostState::Ready, ..Default::default() };
        m.posts.push(base);
        let photos: Vec<PhotoFile> = (1..=3).map(|n| PhotoFile { file: format!("p{n}.jpg"), has_thumb: true }).collect();
        assert_eq!(m.split_photos("7", &photos), ["7_2", "7_3"]);
        let titles: Vec<&str> = m.posts.iter().map(|p| p.title.as_str()).collect();
        assert_eq!(titles, ["hi (1/3)", "hi (2/3)", "hi (3/3)"]);
        assert!(m.posts.iter().all(|p| p.photo && p.duration.is_none() && p.state == PostState::Ready));
        assert_eq!(m.posts[2].file.as_deref(), Some("p3.jpg"));
    }

    #[test]
    fn viewed_marks_and_account_removal_are_reported() {
        let _sb = Sandbox::new("posts-viewed");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let _guard = rt.enter();
        let (mut m, mut rx) = monitor();
        m.handle(PostsCommand::AddSite(paused_site("Test")));
        let site_id = m.cfg.sites.last().unwrap().id;
        m.handle(PostsCommand::AddAccount { site_id, input: "someone".into() });
        m.posts.push(Post { id: "p1".into(), site_id, account: "someone".into(), ..Default::default() });
        drain(&mut rx);
        m.handle(PostsCommand::SetViewed { ids: vec!["p1".into()], viewed: true });
        let evs = drain(&mut rx);
        assert!(evs.iter().any(|e| matches!(e, PostsEvent::Changed(p) if p[0].viewed && p[0].viewed_at.is_some())));
        m.handle(PostsCommand::RemoveAccount { site_id, name: "someone".into() });
        let evs = drain(&mut rx);
        assert!(evs.iter().any(|e| matches!(e, PostsEvent::Removed(ids) if ids == &["p1".to_string()])));
        assert!(m.posts.is_empty());
    }

    #[test]
    fn set_opened_dims_without_marking_viewed() {
        let _sb = Sandbox::new("posts-opened");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let _guard = rt.enter();
        let (mut m, mut rx) = monitor();
        m.handle(PostsCommand::AddSite(paused_site("Test")));
        let site_id = m.cfg.sites.last().unwrap().id;
        m.posts.push(Post { id: "p1".into(), site_id, account: "someone".into(), ..Default::default() });
        drain(&mut rx);
        m.handle(PostsCommand::SetOpened(vec!["p1".into()]));
        let evs = drain(&mut rx);
        assert!(evs.iter().any(|e| matches!(e, PostsEvent::Changed(p) if !p[0].viewed && p[0].opened_at.is_some())));
    }

    #[test]
    fn updating_a_site_keeps_its_accounts() {
        let _sb = Sandbox::new("posts-update");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let _guard = rt.enter();
        let (mut m, mut rx) = monitor();
        m.handle(PostsCommand::AddSite(paused_site("Test")));
        let site_id = m.cfg.sites.last().unwrap().id;
        m.handle(PostsCommand::AddAccount { site_id, input: "someone".into() });
        drain(&mut rx);
        let edited = PostSite { id: site_id, name: "Renamed".into(), paused: true, ..Default::default() };
        m.handle(PostsCommand::UpdateSite(edited));
        let site = m.cfg.site(site_id).unwrap();
        assert_eq!((site.name.as_str(), site.accounts.len()), ("Renamed", 1));
    }

    #[test]
    fn site_key_is_set_from_the_name_and_survives_a_rename() {
        let _sb = Sandbox::new("posts-key");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let _guard = rt.enter();
        let (mut m, _rx) = monitor();
        m.handle(PostsCommand::AddSite(paused_site("TikTok")));
        let site_id = m.cfg.sites.last().unwrap().id;
        assert_eq!(m.cfg.site(site_id).unwrap().site_key, "tiktok");
        m.handle(PostsCommand::UpdateSite(PostSite { id: site_id, name: "Renamed".into(), paused: true, ..Default::default() }));
        assert_eq!(m.cfg.site(site_id).unwrap().site_key, "tiktok");
    }

    #[test]
    fn log_switches_are_set_per_target_and_survive_site_edits() {
        let _sb = Sandbox::new("posts-logs");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let _guard = rt.enter();
        let (mut m, mut rx) = monitor();
        m.handle(PostsCommand::AddSite(paused_site("Test")));
        let site_id = m.cfg.sites.last().unwrap().id;
        m.handle(PostsCommand::AddAccount { site_id, input: "someone".into() });
        drain(&mut rx);
        m.handle(PostsCommand::SetLog { site_id, target: LogTarget::Checker("someone".into()), stderr: true, on: true });
        m.handle(PostsCommand::SetLog { site_id, target: LogTarget::Downloader, stderr: false, on: true });
        let site = m.cfg.site(site_id).unwrap();
        assert_eq!((site.accounts[0].log_stdout, site.accounts[0].log_stderr), (false, true));
        assert_eq!((site.log_download_stdout, site.log_download_stderr), (true, false));
        let edited = PostSite { id: site_id, name: "Test".into(), paused: true, ..Default::default() };
        m.handle(PostsCommand::UpdateSite(edited));
        assert!(m.cfg.site(site_id).unwrap().log_download_stdout);
    }

    #[test]
    fn new_accounts_start_with_logging_when_asked() {
        let _sb = Sandbox::new("posts-log-new");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let _guard = rt.enter();
        let (mut m, mut rx) = monitor();
        m.handle(PostsCommand::AddSite(paused_site("Test")));
        let site_id = m.cfg.sites.last().unwrap().id;
        m.handle(PostsCommand::AddAccount { site_id, input: "off".into() });
        m.set_log_new(true);
        m.handle(PostsCommand::AddAccount { site_id, input: "on".into() });
        drain(&mut rx);
        let accounts = &m.cfg.site(site_id).unwrap().accounts;
        assert_eq!((accounts[0].log_stdout, accounts[0].log_stderr), (false, false));
        assert_eq!((accounts[1].log_stdout, accounts[1].log_stderr), (true, true));
    }

    fn monitor_with_account() -> (PostsMonitor, UnboundedReceiver<PolicyEvent>, SiteId) {
        let (mut m, rx) = monitor();
        m.handle(PostsCommand::AddSite(PostSite { new_priority: CheckPriority::Normal, ..paused_site("Test") }));
        let site_id = m.cfg.sites[0].id;
        m.handle(PostsCommand::AddAccount { site_id, input: "alice".into() });
        (m, rx, site_id)
    }

    #[test]
    fn changing_an_accounts_priority_pulls_in_its_next_check() {
        let _sb = Sandbox::new("posts-priority-change");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let _guard = rt.enter();
        let (mut m, _rx, site_id) = monitor_with_account();
        let key = (site_id, "alice".to_string());
        m.next_check.insert(key.clone(), Instant::now() + Duration::from_secs(100_000));
        m.handle(PostsCommand::SetAccountSettings { site_id, name: "alice".into(), priority: CheckPriority::Highest, tikwm: None });
        assert_eq!(m.cfg.site(site_id).unwrap().accounts[0].priority, CheckPriority::Highest);
        assert!(m.next_check[&key] <= Instant::now() + Duration::from_secs(60));
    }

    #[test]
    fn an_accounts_next_check_follows_the_interval_of_its_priority() {
        let _sb = Sandbox::new("posts-reschedule");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let _guard = rt.enter();
        let (mut m, _rx, site_id) = monitor_with_account();
        let key = (site_id, "alice".to_string());
        let now = Instant::now();
        m.reschedule(&key, now);
        assert_eq!(m.next_check[&key], now + Duration::from_secs(900));
        m.cfg.site_mut(site_id).unwrap().accounts[0].priority = CheckPriority::Lowest;
        m.reschedule(&key, now);
        assert_eq!(m.next_check[&key], now + Duration::from_secs(21600));
    }

    #[test]
    fn a_scheduled_report_clears_in_flight_and_reschedules_without_touching_a_manual_check() {
        let _sb = Sandbox::new("posts-scheduled-report");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let _guard = rt.enter();
        let (mut m, _rx, site_id) = monitor_with_account();
        let key = (site_id, "alice".to_string());
        let site = m.cfg.site(site_id).unwrap().clone();
        let acct = site.accounts[0].clone();
        m.in_flight.insert(key.clone());
        m.account_running.insert(site_id, "bob".into());
        m.next_check.insert(key.clone(), Instant::now());
        let report = CycleReport { site_ids: Vec::new(), accounts: vec![runner::AccountReport::blank(&site, &acct)] };
        m.on_checked(report);
        assert!(!m.in_flight.contains(&key));
        assert!(m.next_check[&key] > Instant::now() + Duration::from_secs(800));
        assert_eq!(m.account_running.get(&site_id).map(String::as_str), Some("bob"));
    }

    #[test]
    fn a_manual_account_check_runs_even_on_a_paused_site() {
        let _sb = Sandbox::new("posts-manual-check");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let _guard = rt.enter();
        let (mut m, _rx, site_id) = monitor_with_account();
        assert!(m.account_running.is_empty());
        m.handle(PostsCommand::CheckAccount { site_id, name: "alice".into() });
        assert_eq!(m.account_running.get(&site_id).map(String::as_str), Some("alice"));
        assert!(m.manual.is_empty());
    }

    #[test]
    fn a_manual_account_check_is_ignored_while_its_site_is_checking_or_the_account_is_off() {
        let _sb = Sandbox::new("posts-manual-ignored");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let _guard = rt.enter();
        let (mut m, _rx, site_id) = monitor_with_account();
        m.checking.insert(site_id);
        m.handle(PostsCommand::CheckAccount { site_id, name: "alice".into() });
        assert!(m.account_running.is_empty() && m.account_queue.is_empty() && m.manual.is_empty());
        m.checking.clear();
        m.cfg.site_mut(site_id).unwrap().accounts[0].enabled = false;
        m.handle(PostsCommand::CheckAccount { site_id, name: "alice".into() });
        assert!(m.account_running.is_empty() && m.account_queue.is_empty() && m.manual.is_empty());
    }

    #[test]
    fn account_progress_messages_set_and_clear_the_checking_status() {
        let _sb = Sandbox::new("posts-account-progress");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let _guard = rt.enter();
        let (mut m, mut rx, site_id) = monitor_with_account();
        let last_status = |rx: &mut UnboundedReceiver<PolicyEvent>| {
            drain(rx).into_iter().rev().find_map(|e| if let PostsEvent::Status(st) = e { Some(st) } else { None })
        };
        let _ = drain(&mut rx);
        m.on_msg(PostsMsg::AccountChecking { site_id, name: "alice".into(), on: true });
        assert_eq!(last_status(&mut rx).unwrap().checking_accounts, vec![(site_id, "alice".to_string())]);
        m.on_msg(PostsMsg::AccountChecking { site_id, name: "alice".into(), on: false });
        assert!(last_status(&mut rx).unwrap().checking_accounts.is_empty());
    }

    #[test]
    fn waiting_messages_set_and_clear_the_waiting_status_of_a_started_scheduled_account() {
        let _sb = Sandbox::new("posts-account-waiting");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let _guard = rt.enter();
        let (mut m, mut rx, site_id) = monitor_with_account();
        let last_status = |rx: &mut UnboundedReceiver<PolicyEvent>| {
            drain(rx).into_iter().rev().find_map(|e| if let PostsEvent::Status(st) = e { Some(st) } else { None })
        };
        let key = (site_id, "alice".to_string());
        let _ = drain(&mut rx);
        m.on_msg(PostsMsg::Waiting { site_id, name: "alice".into(), holder: Some("Twitch \u{2013} Highest".into()) });
        assert!(m.waiting.is_empty());
        m.in_flight.insert(key.clone());
        m.on_msg(PostsMsg::Waiting { site_id, name: "alice".into(), holder: Some("Twitch \u{2013} Highest".into()) });
        assert!(m.waiting.is_empty());
        m.started.insert(key.clone());
        m.on_msg(PostsMsg::Waiting { site_id, name: "alice".into(), holder: Some("Twitch \u{2013} Highest".into()) });
        let waiting = last_status(&mut rx).unwrap().waiting;
        assert_eq!(waiting, vec![(site_id, "alice".to_string(), "Twitch \u{2013} Highest".to_string())]);
        m.on_msg(PostsMsg::Waiting { site_id, name: "alice".into(), holder: None });
        assert!(last_status(&mut rx).unwrap().waiting.is_empty());
    }
}
