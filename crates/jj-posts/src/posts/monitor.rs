//! The Posts monitor: schedules checks and downloads, keeps the library and tells front ends what changed.

use super::gallerydl;
use super::runner::{self, CycleReport, DownloadOutcome, PhotoFile};
use super::store;
use super::{key_for_name, photo_id, photo_title, AccountError, AccountKey, LogTarget, Post, PostSite, PostState, PostsCommand, PostsConfig, PostsEvent, PostsMsg, PostsOutput, PostsSink, PostsStatus, Preset, SiteId};
use crate::api::{now_secs, CheckGroup, CheckPriority, GlobalNotify, Players, DEFAULT_NOTIFY_TIMEOUT_SECS};
use crate::filemgr::ops::{self, DeleteMode};
use crate::filemgr::player;
use crate::{notify, uilog};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedSender;
mod checks;
mod downloads;
mod accounts;
mod library;

/// Time to wait after launch before the first check.
const FIRST_CHECK_DELAY: Duration = Duration::from_secs(3);
/// Time between auto-delete sweeps.
const SWEEP_EVERY: Duration = Duration::from_secs(3600);
const SECS_PER_DAY: u64 = 86_400;
/// Seconds a post's error text is kept before it is cleared.
const ERROR_SHOW_SECS: u64 = 10;
/// Shortest time between saves of the config and library files.
const SAVE_EVERY: Duration = Duration::from_secs(1);

pub struct PostsMonitor {
    cfg: PostsConfig,
    posts: Vec<Post>,
    out: PostsSink,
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
    /// Plugin states already logged.
    plugin_states: crate::engine::plugins::Reported,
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
    pub fn new(out: PostsSink, tx: UnboundedSender<PostsMsg>, global_dir: String) -> Self {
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
            out,
            tx,
            global_dir,
            global_notify: GlobalNotify::default(),
            global_players: Players::default(),
            log_new: false,
            checking: HashSet::new(),
            errors: HashMap::new(),
            no_video: HashSet::new(),
            plugin_states: Default::default(),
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
        (self.out)(PostsOutput::Event(ev));
    }

    fn log(&self, msg: String) {
        uilog::append(&msg);
        (self.out)(PostsOutput::Log(msg));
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

    pub fn sites(&self) -> &[PostSite] {
        &self.cfg.sites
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

    /// Handles the result of background work.
    pub fn on_msg(&mut self, msg: PostsMsg) {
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
mod tests;
