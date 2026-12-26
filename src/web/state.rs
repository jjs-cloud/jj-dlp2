//! The live view of settings, statuses, posts and log lines that the web endpoints read.

use crate::api::{CheckPriority, Event, Quality, Settings, SiteId, StreamerId, StreamerOptions, StreamerStatus};
use crate::filemgr::scan::Root;
use crate::posts::{Post, PostsConfig, PostsEvent, SiteId as PostSiteId};
use crate::policy::{PolicyEvent, Warnings};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Mutex, MutexGuard};

/// Most log lines kept for the web UIs.
pub const LOG_LINES: usize = 100;
/// Most recent Posts notices kept for the Svelte Web UI.
const MAX_NOTICES: usize = 20;

pub struct SiteInfo {
    pub id: SiteId,
    pub name: String,
    pub url_template: String,
    pub paused: bool,
    pub color: Option<String>,
    pub logging: bool,
    /// Check interval in seconds for each priority, Highest first.
    pub intervals: [u64; 5],
    pub restart_threshold: u32,
    pub end_after_minutes: u64,
    pub warnings_enabled: bool,
    pub warn_stalled: bool,
    pub warn_restarts: bool,
    pub warn_interrupts: bool,
    pub warn_errors: bool,
}

pub struct StreamerInfo {
    pub id: StreamerId,
    pub site_id: SiteId,
    pub name: String,
    pub url: String,
    pub enabled: bool,
    pub options: StreamerOptions,
}

/// The latest check of a site.
pub struct SiteCheck {
    pub at: u64,
    pub ok: bool,
    pub problem: Option<String>,
}

#[derive(Default)]
pub struct Snapshot {
    pub sites: Vec<SiteInfo>,
    pub streamers: Vec<StreamerInfo>,
    pub statuses: HashMap<StreamerId, StreamerStatus>,
    pub live_since: HashMap<StreamerId, u64>,
    pub last_live: HashMap<StreamerId, u64>,
    pub skipping: HashSet<StreamerId>,
    pub resolutions: HashMap<StreamerId, Quality>,
    pub restarts: HashMap<StreamerId, u32>,
    pub stalls: HashMap<StreamerId, u32>,
    pub warnings: HashMap<StreamerId, Warnings>,
    pub checks: HashMap<SiteId, SiteCheck>,
    pub issues: HashMap<StreamerId, String>,
    pub checking: HashSet<StreamerId>,
    pub waiting: HashMap<(SiteId, CheckPriority), String>,
    pub disable_warnings: bool,
    pub files_roots: Vec<Root>,
    pub files_known: Vec<(String, String)>,
    pub log: VecDeque<String>,
    pub posts_hidden: HashSet<PostSiteId>,
    pub posts_cfg: PostsConfig,
    pub posts: Vec<Post>,
    pub posts_checking: HashSet<PostSiteId>,
    pub posts_checking_accounts: HashSet<(PostSiteId, String)>,
    pub posts_waiting: HashMap<(PostSiteId, String), String>,
    pub posts_next_checks: HashMap<PostSiteId, u64>,
    pub posts_errors: HashMap<(PostSiteId, String), String>,
    pub posts_notices: VecDeque<String>,
}

impl Snapshot {
    fn set_settings(&mut self, s: &Settings) {
        self.sites = s
            .sites
            .iter()
            .map(|x| SiteInfo {
                id: x.id,
                name: x.name.clone(),
                url_template: x.url_template.clone(),
                paused: x.paused,
                color: x.color.clone(),
                logging: x.log_checker_stdout || x.log_checker_stderr,
                intervals: CheckPriority::ALL.map(|p| x.interval_for(p)),
                restart_threshold: x.restart_threshold_or_default(),
                end_after_minutes: x.end_after_or_default(),
                warnings_enabled: x.warnings.warnings_enabled,
                warn_stalled: x.warnings.warn_stalled,
                warn_restarts: x.warnings.warn_restarts,
                warn_interrupts: x.warnings.warn_interrupts,
                warn_errors: x.warnings.warn_errors,
            })
            .collect();
        self.streamers = s
            .streamers
            .iter()
            .map(|x| StreamerInfo {
                id: x.id,
                site_id: x.site_id,
                name: x.name.clone(),
                url: x.url.clone(),
                enabled: x.enabled,
                options: x.options.clone(),
            })
            .collect();
        self.disable_warnings = s.notifications.disable_warnings;
        self.files_roots = crate::filemgr::scan::settings_roots(s);
        self.files_known = crate::filemgr::owners::known_streamers(s);
    }

    /// Appends a log line; `stamp` prefixes the current time (history lines already carry one).
    fn push_log(&mut self, line: &str, stamp: bool) {
        if stamp {
            self.log.push_back(format!("{}  {line}", crate::engine::logfile::stamp()));
        } else {
            self.log.push_back(line.to_string());
        }
        while self.log.len() > LOG_LINES {
            self.log.pop_front();
        }
    }

    fn push_notice(&mut self, msg: String) {
        if self.posts_notices.back().is_some_and(|last| last == &msg) {
            return;
        }
        self.posts_notices.push_back(msg);
        while self.posts_notices.len() > MAX_NOTICES {
            self.posts_notices.pop_front();
        }
    }

    fn apply_posts_event(&mut self, ev: &PostsEvent) {
        match ev {
            PostsEvent::Config(cfg) => {
                let mut visible = cfg.clone();
                self.posts_hidden = visible.sites.iter().filter(|s| s.is_disabled()).map(|s| s.id).collect();
                visible.sites.retain(|s| !s.is_disabled());
                let hidden = &self.posts_hidden;
                self.posts.retain(|p| !hidden.contains(&p.site_id));
                self.posts_cfg = visible;
            }
            PostsEvent::Library(posts) => {
                self.posts = posts.iter().filter(|p| !self.posts_hidden.contains(&p.site_id)).cloned().collect();
            }
            PostsEvent::Changed(changed) => {
                for post in changed.iter().filter(|p| !self.posts_hidden.contains(&p.site_id)) {
                    match self.posts.iter_mut().find(|p| p.id == post.id) {
                        Some(slot) => *slot = post.clone(),
                        None => self.posts.push(post.clone()),
                    }
                }
            }
            PostsEvent::Removed(ids) => {
                self.posts.retain(|p| !ids.contains(&p.id));
            }
            PostsEvent::Status(st) => {
                self.posts_checking = st.checking.iter().copied().collect();
                self.posts_checking_accounts = st.checking_accounts.iter().cloned().collect();
                self.posts_waiting = st.waiting.iter().map(|(sid, name, holder)| ((*sid, name.clone()), holder.clone())).collect();
                self.posts_next_checks = st.next_checks.iter().copied().collect();
                self.posts_errors = st
                    .errors
                    .iter()
                    .filter(|e| !self.posts_hidden.contains(&e.site_id))
                    .map(|e| ((e.site_id, e.name.clone()), e.message.clone()))
                    .collect();
            }
            PostsEvent::Notice(msg) => self.push_notice(msg.clone()),
            PostsEvent::SiteAdded { .. } => {}
        }
    }
}

/// The snapshot behind a lock, shared by the policy thread and the web threads.
#[derive(Default)]
pub struct Shared(Mutex<Snapshot>);

impl Shared {
    pub fn lock(&self) -> MutexGuard<'_, Snapshot> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Replaces the sites and streamers.
    pub fn set_settings(&self, s: &Settings) {
        self.lock().set_settings(s);
    }

    /// Applies one policy event to the snapshot.
    pub fn observe(&self, ev: &PolicyEvent) {
        match ev {
            PolicyEvent::Settings(s) => self.lock().set_settings(s),
            PolicyEvent::Engine(Event::StreamerStatus { id, status }) => {
                self.lock().statuses.insert(*id, *status);
            }
            PolicyEvent::Engine(Event::Log(line)) | PolicyEvent::Log(line) => self.lock().push_log(line, true),
            PolicyEvent::LogHistory(lines) => {
                let mut g = self.lock();
                for line in lines {
                    g.push_log(line, false);
                }
            }
            PolicyEvent::Engine(Event::SiteChecked { id, at, ok, problem }) => {
                self.lock().checks.insert(*id, SiteCheck { at: *at, ok: *ok, problem: problem.clone() });
            }
            PolicyEvent::Engine(Event::StreamerIssue { id, issue }) => {
                let mut g = self.lock();
                match issue {
                    Some(text) => {
                        g.issues.insert(*id, text.clone());
                    }
                    None => {
                        g.issues.remove(id);
                    }
                }
            }
            PolicyEvent::Engine(Event::Checking(ids)) => self.lock().checking = ids.iter().copied().collect(),
            PolicyEvent::Engine(Event::Waiting(groups)) => {
                self.lock().waiting = groups.iter().map(|g| ((g.site_id, g.priority), g.holder.clone())).collect();
            }
            PolicyEvent::LiveSince(map) => self.lock().live_since = map.clone(),
            PolicyEvent::LastLive(map) => self.lock().last_live = map.clone(),
            PolicyEvent::Skipping(set) => self.lock().skipping = set.clone(),
            PolicyEvent::Resolution(id, size) => {
                let mut g = self.lock();
                match size {
                    Some(q) => {
                        g.resolutions.insert(*id, *q);
                    }
                    None => {
                        g.resolutions.remove(id);
                    }
                }
            }
            PolicyEvent::Restarts(map) => self.lock().restarts = map.clone(),
            PolicyEvent::Stalls(map) => self.lock().stalls = map.clone(),
            PolicyEvent::Warnings(map) => self.lock().warnings = map.clone(),
            PolicyEvent::Posts(pev) => self.lock().apply_posts_event(pev),
            _ => {}
        }
    }
}
