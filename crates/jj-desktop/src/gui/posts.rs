//! Posts monitor front end: the library view, filters and site drafts; the monitor itself runs in the policy layer.

use super::{prefs, App, Msg, Reply};
use crate::api::{now_secs, CheckEvery, CheckPriority, Settings, SiteKey};
use crate::posts::{device_id_ok, new_device_id, parse_checks, Account, PhotoDownloader, Post, PostSite, PostState, PostsCommand, PostsEvent, PostLister, Preset, SiteId, VideoDownloader, MIN_INTERVAL_SECS};
pub use crate::posts::AccountKey;
use crate::posts::{PostsBoard, DEFAULT_DOWNLOAD_JITTER_SECS, DEFAULT_DOWNLOAD_WAIT_SECS};
use crate::policy::PolicyCommand;
use iced::widget::scrollable::AbsoluteOffset;
use iced::widget::text_editor::{Action, Content, Edit};
use iced::Task;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

/// Cards shown before "Show more" is pressed, and added by each press.
pub const PAGE: usize = 40;
const STATUS_SECS: u64 = 5;
/// Longest wait or jitter between downloads that can be set, in seconds.
const MAX_DOWNLOAD_WAIT_SECS: u64 = 86_400;
/// Draft key for the unsaved blank site; real site ids start at 1.
pub const NEW_SITE: SiteId = 0;

/// Scrollable id of the post grid.
pub fn grid_scroll_id() -> iced::widget::Id {
    iced::widget::Id::new("posts-grid")
}

/// What the add-account dropdown can point at: an existing site, or a preset that has no site yet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AddTarget {
    Site(SiteId),
    Template(Preset),
}

/// One entry of the add-account dropdown.
#[derive(Debug, Clone, PartialEq)]
pub struct AddOption {
    pub target: AddTarget,
    pub name: String,
}

impl std::fmt::Display for AddOption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name)
    }
}

/// Which slice of the library the main area shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Unviewed,
    Viewed,
    Starred,
    /// Only listed while it is open.
    Dismissed,
    Failed,
}

impl Section {
    pub fn label(self) -> &'static str {
        match self {
            Section::Unviewed => "Unviewed",
            Section::Viewed => "Viewed",
            Section::Starred => "Starred",
            Section::Dismissed => "Dismissed",
            Section::Failed => "Failed",
        }
    }
}

fn in_section(p: &Post, section: Section) -> bool {
    if (p.state == PostState::Removed) != (section == Section::Dismissed) {
        return false;
    }
    match section {
        Section::Dismissed => true,
        Section::Unviewed => !p.viewed,
        Section::Viewed => p.viewed,
        Section::Starred => p.starred,
        Section::Failed => p.state == PostState::Failed,
    }
}

/// True when the lowercase `query` is blank or appears in the title or account.
fn matches_query(p: &Post, query: &str) -> bool {
    query.is_empty() || p.title.to_lowercase().contains(query) || p.account.to_lowercase().contains(query)
}

/// True for filled-in arguments that have no `{url}`.
fn lacks_url(args: &str) -> bool {
    !args.trim().is_empty() && !args.contains("{url}")
}

/// Unsaved edits to one account's settings popup.
#[derive(Debug, Clone, PartialEq)]
pub struct AccountDraft {
    pub priority: CheckPriority,
    /// Resolves the account's TikTok videos with tikwm; `None` follows the site.
    pub tikwm: Option<bool>,
}

impl AccountDraft {
    pub fn from_account(acct: &Account) -> Self {
        AccountDraft { priority: acct.priority, tikwm: acct.tikwm }
    }

    /// The settings a new account starts with.
    pub fn defaults() -> Self {
        AccountDraft { priority: CheckPriority::default(), tikwm: None }
    }
}

/// One edit of an account's draft.
#[derive(Debug, Clone)]
pub enum AccountField {
    Priority(CheckPriority),
    Tikwm(Option<bool>),
}

/// Unsaved edits to one site's settings card.
pub struct SiteDraft {
    pub name: String,
    /// Seconds between checks for each priority, Highest to Lowest; blank uses the default.
    pub check_every: [String; 5],
    pub exe: String,
    pub url_template: String,
    pub new_priority: CheckPriority,
    pub output_dir: String,
    pub auto_delete: String,
    pub auto_limit: String,
    pub auto_secs: String,
    pub checker: Content,
    pub download: Content,
    pub post_lister: PostLister,
    pub photo_downloader: PhotoDownloader,
    pub video_downloader: VideoDownloader,
    pub download_wait: String,
    pub download_jitter: String,
    pub gallery_exe: String,
    pub gallery_args: String,
    pub gallery_fast: bool,
    pub gallery_fast_args: String,
    pub gallery_download_args: String,
    pub tiktok_photos: bool,
    /// The site's TikTok device id; only edited, and only shown, for the TikTok site.
    pub device_id: String,
    /// True for the built-in TikTok site, the only one that uses the device id.
    pub tiktok: bool,
    pub tikwm: bool,
    pub tikwm_fallback: bool,
    /// Seconds after the submit at which tikwm is asked for the result, comma separated; blank uses the default.
    pub tikwm_checks: String,
    pub paused: bool,
    pub auto_download: bool,
    pub backfill: bool,
    pub mark_on_open: bool,
    pub notify: bool,
    pub notify_desktop: bool,
    pub notify_ntfy: bool,
    pub ntfy_topic: String,
    pub open_m3u8: bool,
    pub m3u8: String,
    pub player: String,
    pub image_player: String,
}

impl SiteDraft {
    pub fn from_site(site: &PostSite) -> Self {
        SiteDraft {
            name: site.name.clone(),
            check_every: CheckPriority::ALL.map(|p| site.check_every.get(p).map(|n| n.to_string()).unwrap_or_default()),
            exe: site.exe_path.clone(),
            url_template: site.url_template.clone(),
            new_priority: site.new_priority,
            output_dir: site.output_dir.clone(),
            auto_delete: site.auto_delete_days.map(|n| n.to_string()).unwrap_or_default(),
            auto_limit: site.auto_download_limit_mb.map(|n| n.to_string()).unwrap_or_default(),
            auto_secs: site.auto_download_secs.map(|n| n.to_string()).unwrap_or_default(),
            checker: Content::with_text(&site.checker_args),
            download: Content::with_text(&site.download_args),
            post_lister: site.post_lister,
            photo_downloader: site.photo_downloader,
            video_downloader: site.video_downloader,
            download_wait: site.download_wait_secs.to_string(),
            download_jitter: site.download_jitter_secs.to_string(),
            gallery_exe: site.gallery_dl_path.clone(),
            gallery_args: site.gallery_dl_args.clone(),
            gallery_fast: site.gallery_dl_fast,
            gallery_fast_args: site.gallery_dl_fast_args.clone(),
            gallery_download_args: site.gallery_dl_download_args.clone(),
            tiktok_photos: site.use_tiktok_photos,
            device_id: site.device_id.clone(),
            tiktok: site.key() == Some(SiteKey::Tiktok),
            tikwm: site.use_tikwm,
            tikwm_fallback: site.tikwm_fallback,
            tikwm_checks: site.tikwm_checks.clone(),
            paused: site.paused,
            auto_download: site.auto_download,
            backfill: site.backfill,
            mark_on_open: site.mark_on_open,
            notify: site.notify,
            notify_desktop: site.notify_desktop,
            notify_ntfy: site.notify_ntfy,
            ntfy_topic: site.ntfy_topic.clone(),
            open_m3u8: site.open_m3u8,
            m3u8: site.m3u8_args.clone(),
            player: site.player_path.clone(),
            image_player: site.image_player.clone(),
        }
    }

    /// The template for a site name: its preset's, else blank; the name is kept.
    pub fn from_defaults(name: &str) -> Self {
        SiteDraft::from_site(&PostSite { name: name.to_string(), ..PostSite::from_preset(Preset::from_name(name)) })
    }

    /// `base` with these edits applied; `None` while a field is invalid.
    pub fn build(&self, base: &PostSite) -> Option<PostSite> {
        let number = |text: &str, min: u64| match text.trim() {
            "" => Some(None),
            t => t.parse::<u64>().ok().filter(|n| *n >= min).map(Some),
        };
        let seconds = |text: &str, default: u64| match text.trim() {
            "" => Some(default),
            t => t.parse::<u64>().ok().filter(|n| *n <= MAX_DOWNLOAD_WAIT_SECS),
        };
        if self.name.trim().is_empty() || self.url_template.trim().is_empty() || self.bad_download_wait() || self.bad_gallery_args() || self.bad_gallery_fast_args() || self.bad_gallery_download_args() || self.bad_device_id() || self.bad_tikwm_checks() {
            return None;
        }
        let mut check_every = CheckEvery::default();
        for p in CheckPriority::ALL {
            check_every.set(p, number(&self.check_every[p.rank()], MIN_INTERVAL_SECS)?);
        }
        Some(PostSite {
            name: self.name.trim().to_string(),
            check_every,
            exe_path: self.exe.clone(),
            url_template: self.url_template.clone(),
            new_priority: self.new_priority,
            output_dir: self.output_dir.clone(),
            auto_delete_days: number(&self.auto_delete, 1)?,
            auto_download_limit_mb: number(&self.auto_limit, 1)?,
            auto_download_secs: number(&self.auto_secs, 1)?,
            checker_args: self.checker.text(),
            download_args: self.download.text(),
            post_lister: self.post_lister,
            photo_downloader: self.photo_downloader,
            video_downloader: self.video_downloader,
            download_wait_secs: seconds(&self.download_wait, DEFAULT_DOWNLOAD_WAIT_SECS)?,
            download_jitter_secs: seconds(&self.download_jitter, DEFAULT_DOWNLOAD_JITTER_SECS)?,
            gallery_dl_path: self.gallery_exe.clone(),
            gallery_dl_args: self.gallery_args.clone(),
            gallery_dl_fast: self.gallery_fast,
            gallery_dl_fast_args: self.gallery_fast_args.clone(),
            gallery_dl_download_args: self.gallery_download_args.clone(),
            use_tiktok_photos: self.tiktok_photos,
            device_id: self.device_id.trim().to_string(),
            use_tikwm: self.tikwm,
            tikwm_fallback: self.tikwm_fallback,
            tikwm_checks: self.tikwm_checks.trim().to_string(),
            paused: self.paused,
            auto_download: self.auto_download,
            backfill: self.backfill,
            mark_on_open: self.mark_on_open,
            notify: self.notify,
            notify_desktop: self.notify_desktop,
            notify_ntfy: self.notify_ntfy,
            ntfy_topic: self.ntfy_topic.clone(),
            open_m3u8: self.open_m3u8,
            m3u8_args: self.m3u8.clone(),
            player_path: self.player.trim().to_string(),
            image_player: self.image_player.trim().to_string(),
            ..base.clone()
        })
    }

    /// True when gallery-dl lists this site's posts.
    pub fn gallery_on(&self) -> bool {
        self.post_lister == PostLister::GalleryDl
    }

    /// True when gallery-dl also downloads photos or videos of this site.
    pub fn gallery_downloads(&self) -> bool {
        self.gallery_on() && (self.photo_downloader == PhotoDownloader::GalleryDl || self.video_downloader == VideoDownloader::GalleryDl)
    }

    /// True while the wait or the jitter is filled in with something that is not a number of seconds.
    pub fn bad_download_wait(&self) -> bool {
        [&self.download_wait, &self.download_jitter].iter().any(|t| !t.trim().is_empty() && t.trim().parse::<u64>().map_or(true, |n| n > MAX_DOWNLOAD_WAIT_SECS))
    }

    /// True while the TikTok site's device id is blank or not made of digits only.
    pub fn bad_device_id(&self) -> bool {
        self.tiktok && !device_id_ok(&self.device_id)
    }

    /// True while the tikwm check times are filled in but are not increasing whole seconds.
    pub fn bad_tikwm_checks(&self) -> bool {
        !self.tikwm_checks.trim().is_empty() && parse_checks(&self.tikwm_checks).is_err()
    }

    /// True while gallery-dl lists and its listing arguments are filled in without `{url}`.
    pub fn bad_gallery_args(&self) -> bool {
        self.gallery_on() && lacks_url(&self.gallery_args)
    }

    /// True while the fast check is on and its arguments are blank or have no `{url}`.
    pub fn bad_gallery_fast_args(&self) -> bool {
        self.gallery_on() && self.gallery_fast && (self.gallery_fast_args.trim().is_empty() || lacks_url(&self.gallery_fast_args))
    }

    /// True while gallery-dl downloads and its download arguments are filled in without `{url}`.
    pub fn bad_gallery_download_args(&self) -> bool {
        self.gallery_downloads() && lacks_url(&self.gallery_download_args)
    }

    /// False while notifications and ntfy are on without a usable topic, own or `global`.
    pub fn ntfy_ok(&self, global: &str) -> bool {
        !(self.notify && self.notify_ntfy) || crate::notify::topic_ok(&self.ntfy_topic, global)
    }

    /// True when the edits are valid, or the site is unsaved.
    pub fn valid(&self, global: &str) -> bool {
        self.ntfy_ok(global) && self.build(&PostSite::default()).is_some()
    }

    /// True when the edits differ from the saved site.
    pub fn differs_from(&self, saved: &PostSite) -> bool {
        self.build(saved).is_none_or(|b| b != *saved)
    }
}

pub struct PostsState {
    /// Sites, library and check progress as the policy layer reports them.
    pub board: PostsBoard,
    pub section: Section,
    pub account: Option<AccountKey>,
    /// Sites collapsed in the sidebar; not saved, so every launch starts expanded.
    pub collapsed: HashSet<SiteId>,
    pub search: String,
    pub shown: usize,
    pub drafts: HashMap<SiteId, SiteDraft>,
    pub add_site: Option<AddTarget>,
    pub add_name: String,
    pub settings_site: Option<AddTarget>,
    /// The custom site whose "Remove site" is awaiting confirmation.
    pub confirm_remove: Option<SiteId>,
    /// The account whose settings popup is open.
    pub account_settings: Option<AccountKey>,
    /// Unsaved edits of the account settings popup, kept per account.
    pub account_drafts: HashMap<AccountKey, AccountDraft>,
    pub newest_first: bool,
    pub card_w: f32,
    status: Option<(String, u64)>,
    /// Cached unviewed count for the tab badge; cleared whenever the library changes.
    unviewed: std::cell::Cell<Option<usize>>,
}

impl PostsState {
    pub fn new() -> Self {
        let prefs = prefs::load_posts();
        PostsState {
            board: PostsBoard::default(),
            section: Section::Unviewed,
            account: None,
            collapsed: HashSet::new(),
            search: String::new(),
            shown: PAGE,
            drafts: HashMap::new(),
            add_site: None,
            add_name: String::new(),
            settings_site: None,
            confirm_remove: None,
            account_settings: None,
            account_drafts: HashMap::new(),
            newest_first: prefs.newest_first,
            card_w: prefs.card_w,
            status: None,
            unviewed: std::cell::Cell::new(None),
        }
    }

    fn say(&mut self, msg: impl Into<String>) {
        self.status = Some((msg.into(), now_secs()));
    }

    /// The status line text while it is still fresh.
    pub fn status_text(&self, now: u64) -> Option<&str> {
        self.status.as_ref().filter(|(_, at)| now.saturating_sub(*at) < STATUS_SECS).map(|(m, _)| m.as_str())
    }

    fn account_ok(&self, p: &Post) -> bool {
        self.account.as_ref().is_none_or(|(sid, name)| p.site_id == *sid && p.account.eq_ignore_ascii_case(name))
    }

    /// Posts in the current section, account and search, in display order.
    pub fn visible(&self) -> Vec<&Post> {
        let q = self.search.trim().to_lowercase();
        let mut v: Vec<&Post> = self.board.posts.iter().filter(|p| in_section(p, self.section) && self.account_ok(p) && matches_query(p, &q)).collect();
        let dismissed = self.section == Section::Dismissed;
        v.sort_by_key(|p| if dismissed { p.dismissed_since() } else { p.sort_time() });
        if self.newest_first {
            v.reverse();
        }
        v
    }

    /// Whether the search box holds text.
    pub fn searching(&self) -> bool {
        !self.search.trim().is_empty()
    }

    /// The sidebar's sites and accounts. While searching, these are the accounts whose name matches, those with a
    /// matching post in the current section, and the selected one; sites left without any are dropped.
    pub fn sidebar_accounts(&self) -> Vec<(&PostSite, Vec<&Account>)> {
        let q = self.search.trim().to_lowercase();
        let hits: HashSet<(SiteId, String)> = self
            .board
            .posts
            .iter()
            .filter(|p| !q.is_empty() && in_section(p, self.section) && matches_query(p, &q))
            .map(|p| (p.site_id, p.account.to_ascii_lowercase()))
            .collect();
        let selected = |sid: SiteId, name: &str| self.account.as_ref().is_some_and(|(s, n)| *s == sid && n.eq_ignore_ascii_case(name));
        self.board
            .cfg
            .sites
            .iter()
            .map(|site| {
                let accounts: Vec<&Account> = site
                    .accounts
                    .iter()
                    .filter(|a| {
                        q.is_empty()
                            || a.name.to_lowercase().contains(&q)
                            || hits.contains(&(site.id, a.name.to_ascii_lowercase()))
                            || selected(site.id, &a.name)
                    })
                    .collect();
                (site, accounts)
            })
            .filter(|(_, accounts)| !accounts.is_empty())
            .collect()
    }

    /// Posts in `section`, for the account when one is given.
    pub fn count(&self, section: Section, account: Option<(SiteId, &str)>) -> usize {
        self.board.posts
            .iter()
            .filter(|p| in_section(p, section) && account.is_none_or(|(sid, n)| p.site_id == sid && p.account.eq_ignore_ascii_case(n)))
            .count()
    }

    pub fn unviewed_total(&self) -> usize {
        if let Some(n) = self.unviewed.get() {
            return n;
        }
        let n = self.count(Section::Unviewed, None);
        self.unviewed.set(Some(n));
        n
    }

    /// True when every site that has accounts to check is paused.
    pub fn all_paused(&self) -> bool {
        let mut live = self.board.cfg.sites.iter().filter(|s| s.has_enabled_accounts()).peekable();
        live.peek().is_some() && live.all(|s| s.paused)
    }

    /// The dropdown entries: each named preset (its site once created), then custom sites.
    pub fn add_options(&self) -> Vec<AddOption> {
        let mut out: Vec<AddOption> = Vec::new();
        for preset in Preset::NAMED.into_iter().filter(|p| !p.is_disabled()) {
            let name = preset.label();
            let found = self.board.cfg.sites.iter().find(|s| s.name.trim().eq_ignore_ascii_case(name));
            out.push(match found {
                Some(site) => AddOption { target: AddTarget::Site(site.id), name: site.name.clone() },
                None => AddOption { target: AddTarget::Template(preset), name: name.to_string() },
            });
        }
        for site in &self.board.cfg.sites {
            if !out.iter().any(|o| o.target == AddTarget::Site(site.id)) {
                out.push(AddOption { target: AddTarget::Site(site.id), name: site.name.clone() });
            }
        }
        out
    }

    /// The dropdown entry the username box adds to: the picked one, else the first.
    pub fn add_choice(&self) -> Option<AddOption> {
        let opts = self.add_options();
        let picked = self.add_site.and_then(|t| match t {
            AddTarget::Site(_) => opts.iter().find(|o| o.target == t),
            AddTarget::Template(p) => opts.iter().find(|o| o.target == t || o.name.trim().eq_ignore_ascii_case(p.label())),
        });
        let choice = picked.or_else(|| opts.first()).cloned();
        choice
    }

    /// The Settings > Posts dropdown entries: the add-account entries, then New site.
    pub fn settings_options(&self) -> Vec<AddOption> {
        let mut out = self.add_options();
        out.push(AddOption { target: AddTarget::Template(Preset::Blank), name: "New site".to_string() });
        out
    }

    /// The dropdown entry shown in Settings > Posts: the picked one, else the first.
    pub fn settings_choice(&self, opts: &[AddOption]) -> Option<AddOption> {
        let picked = self.settings_site.and_then(|t| match t {
            AddTarget::Site(_) => opts.iter().find(|o| o.target == t),
            AddTarget::Template(Preset::Blank) => opts.iter().find(|o| o.target == t),
            AddTarget::Template(p) => opts.iter().find(|o| o.target == t || o.name.trim().eq_ignore_ascii_case(p.label())),
        });
        picked.or_else(|| opts.iter().find(|o| matches!(o.target, AddTarget::Site(_)))).cloned()
    }

    /// The sites listed in the sidebar: those with accounts.
    fn listed_sites(&self) -> impl Iterator<Item = &PostSite> {
        self.board.cfg.sites.iter().filter(|s| !s.accounts.is_empty())
    }

    /// True when some listed site is collapsed.
    pub fn any_collapsed(&self) -> bool {
        !self.searching() && self.listed_sites().any(|s| self.collapsed.contains(&s.id))
    }

    /// True when some listed site is expanded.
    pub fn any_expanded(&self) -> bool {
        !self.searching() && self.listed_sites().any(|s| !self.collapsed.contains(&s.id))
    }

    /// The site's check countdown for the sidebar: paused, checking or seconds left.
    pub fn site_countdown(&self, site: &PostSite) -> Option<String> {
        if site.paused {
            return Some("paused".to_string());
        }
        if self.board.checking.contains(&site.id) {
            return Some("checking…".to_string());
        }
        self.board.next_checks.get(&site.id).map(|at| format!("{}s", at.saturating_sub(now_secs())))
    }

    /// Applies an editor action to a site's checker or download argument draft.
    fn edit_args(&mut self, id: SiteId, action: Action, checker: bool) {
        if matches!(action, Action::Edit(Edit::Enter)) {
            return;
        }
        let Some(d) = self.drafts.get_mut(&id) else { return };
        let content = if checker { &mut d.checker } else { &mut d.download };
        content.perform(action);
    }

    /// Back to the Unviewed section with all accounts and an empty search box.
    pub fn reset_filters(&mut self) {
        self.section = Section::Unviewed;
        self.account = None;
        self.search.clear();
        self.reset_view();
    }

    fn reset_view(&mut self) {
        self.shown = PAGE;
    }

    /// Applies a state change reported by the policy layer.
    fn apply(&mut self, ev: PostsEvent) {
        self.unviewed.set(None);
        match ev {
            PostsEvent::Notice(msg) => self.say(msg),
            PostsEvent::SiteAdded { id, name } => {
                let unsaved = self.drafts.get(&NEW_SITE).is_some_and(|d| d.name.trim().eq_ignore_ascii_case(name.trim()));
                if unsaved {
                    self.drafts.remove(&NEW_SITE);
                }
                if let Some(site) = self.board.cfg.site(id) {
                    self.drafts.entry(id).or_insert_with(|| SiteDraft::from_site(site));
                }
                let wanted = matches!(self.settings_site, Some(AddTarget::Template(p)) if p.label().eq_ignore_ascii_case(name.trim()));
                if unsaved || wanted {
                    self.settings_site = Some(AddTarget::Site(id));
                }
            }
            ev => {
                let sites_changed = matches!(ev, PostsEvent::Config(_));
                self.board.apply(ev);
                if sites_changed {
                    self.follow_sites();
                }
            }
        }
    }

    /// Gives new sites a draft and drops the drafts of sites and accounts that are gone.
    fn follow_sites(&mut self) {
        let cfg = &self.board.cfg;
        for site in &cfg.sites {
            self.drafts.entry(site.id).or_insert_with(|| SiteDraft::from_site(site));
        }
        self.drafts.retain(|id, _| *id == NEW_SITE || cfg.site(*id).is_some());
        self.collapsed.retain(|id| cfg.site(*id).is_some());
        self.account_drafts.retain(|(sid, name), _| cfg.site(*sid).is_some_and(|s| s.accounts.iter().any(|a| a.name == *name)));
    }
}

/// One editable field of a site's settings card.
#[derive(Debug, Clone)]
pub enum SiteField {
    Name(String),
    CheckEvery(CheckPriority, String),
    NewPriority(CheckPriority),
    Exe(String),
    UrlTemplate(String),
    OutDir(String),
    AutoDelete(String),
    AutoLimit(String),
    AutoSecs(String),
    Checker(Action),
    Download(Action),
    PostLister(PostLister),
    PhotoDownloader(PhotoDownloader),
    VideoDownloader(VideoDownloader),
    DownloadWait(String),
    DownloadJitter(String),
    GalleryExe(String),
    GalleryArgs(String),
    GalleryFast(bool),
    GalleryFastArgs(String),
    GalleryDownloadArgs(String),
    TiktokPhotos(bool),
    DeviceId(String),
    RandomizeDeviceId,
    UseTikwm(bool),
    TikwmFallback(bool),
    TikwmChecks(String),
    Paused(bool),
    AutoDownload(bool),
    Backfill(bool),
    MarkOnOpen(bool),
    Notify(bool),
    NotifyDesktop(bool),
    NotifyNtfy(bool),
    NtfyTopic(String),
    OpenM3u8(bool),
    M3u8Args(String),
    Player(String),
    ImagePlayer(String),
}

#[derive(Debug, Clone)]
pub enum PostsMsg {
    SetSection(Section),
    SetAccount(Option<AccountKey>),
    /// Filters to the account named on a post card and goes to the top of the list.
    FilterFromCard(AccountKey),
    Search(String),
    ShowMore,
    /// Expands or collapses a site in the sidebar.
    ToggleSite(SiteId),
    ExpandAll,
    CollapseAll,
    Paused(bool),
    Play(String),
    OpenPage(String),
    OpenProfile(String),
    ToggleViewed(String),
    ToggleStar(String),
    Download(String),
    /// Downloads a TikTok video in high quality from tikwm, replacing a saved file.
    DownloadHq(String),
    CancelDownload(String),
    Reveal(String),
    Delete(String),
    Dismiss(String),
    RestoreStarred(String),
    MarkAllViewed,
    NewestFirst(bool),
    CardWidth(f32),
    CardWidthSave,
    PickSettingsSite(AddTarget),
    SaveSite(SiteId),
    RevertSite(SiteId),
    DefaultsSite(SiteId),
    DiscardSite,
    /// Starts or cancels the remove-site confirmation.
    AskRemoveSite(Option<SiteId>),
    RemoveSite(SiteId),
    Site(SiteId, SiteField),
    RemoveAccount(SiteId, String),
    CheckAccount(SiteId, String),
    /// Opens (`Some`) or closes (`None`) an account's settings popup.
    AccountSettings(Option<AccountKey>),
    /// Edits the unsaved settings of an account.
    AccountEdit(SiteId, String, AccountField),
    SaveAccount(SiteId, String),
    RevertAccount(SiteId, String),
    DefaultsAccount(SiteId, String),
    PickAddSite(AddTarget),
    AddName(String),
    AddAccount,
    BrowseOutput(SiteId),
    OutputChosen(SiteId, Option<PathBuf>),
    OpenOutputDir(SiteId),
}

impl PostsState {
    fn out_dir(&self, id: SiteId, global: &str) -> PathBuf {
        self.board.cfg.site(id).map_or_else(|| PathBuf::from(global), |s| s.output_folder(global))
    }

    /// Marks every opened post viewed.
    #[must_use]
    pub(super) fn mark_opened_viewed(&self) -> Option<PolicyCommand> {
        let ids: Vec<String> = self.board.posts.iter().filter(|p| p.opened_at.is_some() && !p.viewed).map(|p| p.id.clone()).collect();
        (!ids.is_empty()).then(|| PolicyCommand::Posts(PostsCommand::SetViewed { ids, viewed: true }))
    }

    /// Handles a message of the tab or of Settings > Posts. The reply holds what the monitor is
    /// asked to do.
    pub(super) fn update(&mut self, m: PostsMsg, settings: &Settings) -> Reply {
        if matches!(m, PostsMsg::PickSettingsSite(_)) {
            self.confirm_remove = None;
        }
        let mut commands: Vec<PolicyCommand> = Vec::new();
        let mut send = |command: PostsCommand| commands.push(PolicyCommand::Posts(command));
        match m {
            PostsMsg::SetSection(s) => {
                let marked = if s != self.section { self.mark_opened_viewed() } else { None };
                self.section = s;
                self.reset_view();
                return Reply { commands: marked.into_iter().collect(), ..Reply::none() };
            }
            PostsMsg::SetAccount(a) => {
                self.account = a;
                self.reset_view();
            }
            PostsMsg::FilterFromCard(key) => {
                self.account = Some(key);
                self.reset_view();
                return Reply::task(iced::widget::operation::scroll_to(grid_scroll_id(), AbsoluteOffset { x: 0.0, y: 0.0 }));
            }
            PostsMsg::Search(q) => {
                self.search = q;
                self.reset_view();
            }
            PostsMsg::ShowMore => self.shown += PAGE,
            // Sites stay open during a search, so a click on a heading must not change what is collapsed.
            PostsMsg::ToggleSite(_) if self.searching() => {}
            PostsMsg::ToggleSite(id) => {
                if !self.collapsed.remove(&id) {
                    self.collapsed.insert(id);
                }
            }
            PostsMsg::ExpandAll => self.collapsed.clear(),
            PostsMsg::CollapseAll => {
                let ids: Vec<SiteId> = self.listed_sites().map(|s| s.id).collect();
                self.collapsed.extend(ids);
            }
            PostsMsg::Paused(v) => {
                for d in self.drafts.values_mut() {
                    d.paused = v;
                }
                send(PostsCommand::SetPaused(v));
            }
            PostsMsg::Play(id) => send(PostsCommand::Play(id)),
            PostsMsg::OpenPage(id) => send(PostsCommand::OpenPage(id)),
            PostsMsg::OpenProfile(id) => send(PostsCommand::OpenProfile(id)),
            PostsMsg::ToggleViewed(id) => {
                let viewed = self.board.posts.iter().find(|p| p.id == id).is_some_and(|p| p.viewed || p.opened_at.is_some());
                send(PostsCommand::SetViewed { ids: vec![id], viewed: !viewed });
            }
            PostsMsg::ToggleStar(id) => {
                let starred = self.board.posts.iter().find(|p| p.id == id).is_some_and(|p| p.starred);
                send(PostsCommand::SetStarred { id, starred: !starred });
            }
            PostsMsg::Download(id) => send(PostsCommand::Download(id)),
            PostsMsg::DownloadHq(id) => send(PostsCommand::DownloadHq(id)),
            PostsMsg::CancelDownload(id) => send(PostsCommand::CancelDownload(id)),
            PostsMsg::Reveal(id) => send(PostsCommand::Reveal(id)),
            PostsMsg::Delete(id) => send(PostsCommand::Delete(id)),
            PostsMsg::Dismiss(id) => send(PostsCommand::Dismiss(id)),
            PostsMsg::RestoreStarred(id) => send(PostsCommand::RestoreStarred(id)),
            PostsMsg::MarkAllViewed => {
                let ids: Vec<String> = self.visible().iter().map(|p| p.id.clone()).collect();
                self.say(format!("Marked {} as viewed", ids.len()));
                send(PostsCommand::SetViewed { ids, viewed: true });
            }
            PostsMsg::NewestFirst(v) => {
                self.newest_first = v;
                prefs::save_posts(&prefs::PostsPrefs { newest_first: v, card_w: self.card_w });
            }
            PostsMsg::CardWidth(v) => {
                self.card_w = ((v / 10.0).round() * 10.0).clamp(prefs::CARD_W_MIN, prefs::CARD_W_MAX);
            }
            PostsMsg::CardWidthSave => {
                prefs::save_posts(&prefs::PostsPrefs { newest_first: self.newest_first, card_w: self.card_w });
            }
            PostsMsg::PickSettingsSite(AddTarget::Template(Preset::Blank)) => {
                self.drafts.entry(NEW_SITE).or_insert_with(|| SiteDraft::from_site(&PostSite::from_preset(Preset::Blank)));
                self.settings_site = Some(AddTarget::Template(Preset::Blank));
            }
            PostsMsg::PickSettingsSite(AddTarget::Template(preset)) => {
                let site = PostSite::from_preset(preset);
                if let Some(found) = self.board.cfg.sites.iter().find(|s| s.name.trim().eq_ignore_ascii_case(site.name.trim())) {
                    self.settings_site = Some(AddTarget::Site(found.id));
                } else {
                    self.settings_site = Some(AddTarget::Template(preset));
                    send(PostsCommand::AddSite(site));
                }
            }
            PostsMsg::PickSettingsSite(target) => self.settings_site = Some(target),
            PostsMsg::SaveSite(id) => {
                if let Some(command) = self.save_site(id, &settings.notifications.ntfy_topic) {
                    send(command);
                }
            }
            PostsMsg::RevertSite(id) => {
                if let Some(site) = self.board.cfg.site(id) {
                    let draft = SiteDraft::from_site(site);
                    self.drafts.insert(id, draft);
                }
            }
            PostsMsg::DefaultsSite(id) => {
                let name = self.drafts.get(&id).map(|d| d.name.clone()).unwrap_or_default();
                let device_id = self.drafts.get(&id).map(|d| d.device_id.clone());
                let mut draft = SiteDraft::from_defaults(&name);
                if let Some(device_id) = device_id {
                    draft.device_id = device_id;
                }
                self.drafts.insert(id, draft);
            }
            PostsMsg::DiscardSite => {
                self.drafts.remove(&NEW_SITE);
                self.settings_site = None;
            }
            PostsMsg::AskRemoveSite(id) => self.confirm_remove = id,
            PostsMsg::RemoveSite(id) => {
                self.confirm_remove = None;
                self.settings_site = None;
                if self.add_site == Some(AddTarget::Site(id)) {
                    self.add_site = None;
                }
                if self.account.as_ref().is_some_and(|(sid, _)| *sid == id) {
                    self.account = None;
                }
                self.account_settings = None;
                send(PostsCommand::RemoveSite(id));
            }
            PostsMsg::Site(id, field) => self.site_field(id, field),
            PostsMsg::RemoveAccount(id, name) => {
                if self.account.as_ref() == Some(&(id, name.clone())) {
                    self.account = None;
                }
                self.account_settings = None;
                send(PostsCommand::RemoveAccount { site_id: id, name });
            }
            PostsMsg::CheckAccount(id, name) => send(PostsCommand::CheckAccount { site_id: id, name }),
            PostsMsg::AccountSettings(key) => {
                if let Some((sid, name)) = &key {
                    let saved = self.board.cfg.site(*sid).and_then(|s| s.accounts.iter().find(|a| a.name == *name)).map(AccountDraft::from_account);
                    if let Some(draft) = saved {
                        self.account_drafts.entry((*sid, name.clone())).or_insert(draft);
                    }
                }
                self.account_settings = key;
            }
            PostsMsg::AccountEdit(id, name, field) => {
                if let Some(d) = self.account_drafts.get_mut(&(id, name)) {
                    match field {
                        AccountField::Priority(p) => d.priority = p,
                        AccountField::Tikwm(v) => d.tikwm = v,
                    }
                }
            }
            PostsMsg::SaveAccount(id, name) => {
                if let Some(d) = self.account_drafts.get(&(id, name.clone())).cloned() {
                    send(PostsCommand::SetAccountSettings { site_id: id, name, priority: d.priority, tikwm: d.tikwm });
                }
            }
            PostsMsg::RevertAccount(id, name) => {
                let saved = self.board.cfg.site(id).and_then(|s| s.accounts.iter().find(|a| a.name == name)).map(AccountDraft::from_account);
                if let Some(draft) = saved {
                    self.account_drafts.insert((id, name), draft);
                }
            }
            PostsMsg::DefaultsAccount(id, name) => {
                self.account_drafts.insert((id, name), AccountDraft::defaults());
            }
            PostsMsg::PickAddSite(target) => self.add_site = Some(target),
            PostsMsg::AddName(v) => self.add_name = v,
            PostsMsg::AddAccount => {
                if let Some(command) = self.add_account() {
                    send(command);
                }
            }
            PostsMsg::BrowseOutput(id) => {
                let start = self.out_dir(id, &settings.default_output_dir);
                return Reply::task(Task::perform(
                    async move {
                        let mut dlg = rfd::AsyncFileDialog::new().set_title("Posts download folder");
                        if start.is_dir() {
                            dlg = dlg.set_directory(start);
                        }
                        dlg.pick_folder().await.map(|h| h.path().to_path_buf())
                    },
                    move |p| Msg::Posts(PostsMsg::OutputChosen(id, p)),
                ));
            }
            PostsMsg::OutputChosen(id, Some(dir)) => {
                if let Some(d) = self.drafts.get_mut(&id) {
                    d.output_dir = dir.to_string_lossy().into_owned();
                }
            }
            PostsMsg::OutputChosen(_, None) => {}
            PostsMsg::OpenOutputDir(id) => send(PostsCommand::OpenOutputDir(id)),
        }
        Reply { commands, ..Reply::none() }
    }

    /// Applies one edit to a site's unsaved draft.
    fn site_field(&mut self, id: SiteId, field: SiteField) {
        match field {
            SiteField::Checker(a) => return self.edit_args(id, a, true),
            SiteField::Download(a) => return self.edit_args(id, a, false),
            _ => {}
        }
        let Some(d) = self.drafts.get_mut(&id) else { return };
        match field {
            SiteField::Name(v) => d.name = v,
            SiteField::CheckEvery(p, v) => d.check_every[p.rank()] = v,
            SiteField::NewPriority(v) => d.new_priority = v,
            SiteField::Exe(v) => d.exe = v,
            SiteField::UrlTemplate(v) => d.url_template = v,
            SiteField::OutDir(v) => d.output_dir = v,
            SiteField::AutoDelete(v) => d.auto_delete = v,
            SiteField::AutoLimit(v) => d.auto_limit = v,
            SiteField::AutoSecs(v) => d.auto_secs = v,
            SiteField::PostLister(v) => d.post_lister = v,
            SiteField::PhotoDownloader(v) => d.photo_downloader = v,
            SiteField::VideoDownloader(v) => d.video_downloader = v,
            SiteField::DownloadWait(v) => d.download_wait = v,
            SiteField::DownloadJitter(v) => d.download_jitter = v,
            SiteField::GalleryExe(v) => d.gallery_exe = v,
            SiteField::GalleryArgs(v) => d.gallery_args = v,
            SiteField::GalleryFast(v) => {
                d.gallery_fast = v;
                if !v {
                    d.gallery_fast_args.clear();
                }
            }
            SiteField::GalleryFastArgs(v) => d.gallery_fast_args = v,
            SiteField::GalleryDownloadArgs(v) => d.gallery_download_args = v,
            SiteField::TiktokPhotos(v) => d.tiktok_photos = v,
            SiteField::DeviceId(v) => {
                if d.tiktok {
                    d.device_id = v;
                }
            }
            SiteField::RandomizeDeviceId => {
                if d.tiktok {
                    d.device_id = new_device_id();
                }
            }
            SiteField::UseTikwm(v) => d.tikwm = v,
            SiteField::TikwmFallback(v) => d.tikwm_fallback = v,
            SiteField::TikwmChecks(v) => d.tikwm_checks = v,
            SiteField::Paused(v) => d.paused = v,
            SiteField::AutoDownload(v) => d.auto_download = v,
            SiteField::Backfill(v) => d.backfill = v,
            SiteField::MarkOnOpen(v) => d.mark_on_open = v,
            SiteField::Notify(v) => d.notify = v,
            SiteField::NotifyDesktop(v) => d.notify_desktop = v,
            SiteField::NotifyNtfy(v) => d.notify_ntfy = v,
            SiteField::NtfyTopic(v) => d.ntfy_topic = v,
            SiteField::OpenM3u8(v) => d.open_m3u8 = v,
            SiteField::M3u8Args(v) => d.m3u8 = v,
            SiteField::Player(v) => d.player = v,
            SiteField::ImagePlayer(v) => d.image_player = v,
            SiteField::Checker(_) | SiteField::Download(_) => {}
        }
    }

    /// The command that saves a site's draft: adds the unsaved blank site, or updates an existing one.
    /// `None` while the draft is invalid or its name is taken.
    fn save_site(&mut self, id: SiteId, topic: &str) -> Option<PostsCommand> {
        let saved = self.board.cfg.site(id).cloned().unwrap_or_default();
        let site = self.drafts.get(&id).filter(|d| d.ntfy_ok(topic)).and_then(|d| d.build(&saved))?;
        if self.board.cfg.sites.iter().any(|s| s.id != id && s.name.trim().eq_ignore_ascii_case(&site.name)) {
            self.say(format!("A site named {} already exists", site.name));
            return None;
        }
        Some(if id == NEW_SITE { PostsCommand::AddSite(site) } else { PostsCommand::UpdateSite(site) })
    }

    /// The command that adds the typed username or profile URL to the site chosen under the posts
    /// grid; `None` when the site does not accept it.
    fn add_account(&mut self) -> Option<PostsCommand> {
        let choice = self.add_choice()?;
        let add_name = &self.add_name;
        let rejected = match choice.target {
            AddTarget::Site(id) => self.board.cfg.site(id).filter(|s| s.account_from_input(add_name).is_none()).map(|s| s.input_error(add_name)),
            AddTarget::Template(preset) => {
                let site = PostSite::from_preset(preset);
                site.account_from_input(add_name).is_none().then(|| site.input_error(add_name))
            }
        };
        if let Some(msg) = rejected {
            self.say(msg);
            return None;
        }
        let input = std::mem::take(&mut self.add_name);
        self.add_site = Some(choice.target);
        Some(match choice.target {
            AddTarget::Site(site_id) => PostsCommand::AddAccount { site_id, input },
            AddTarget::Template(preset) => PostsCommand::AddAccountToPreset { preset, input },
        })
    }
}

impl App {
    /// Applies a state change reported by the policy layer.
    pub(super) fn posts_on_event(&mut self, ev: PostsEvent) {
        if matches!(ev, PostsEvent::Config(_)) {
            self.disk_panel.dirty = true;
        }
        self.posts.apply(ev);
    }

    pub(super) fn posts_update(&mut self, m: PostsMsg) -> Task<Msg> {
        let adding = matches!(m, PostsMsg::AddAccount);
        let reply = self.posts.update(m, &self.settings);
        // The setup popup comes back for an account added after it was closed.
        if adding && !reply.commands.is_empty() {
            self.setup_dismissed = false;
        }
        self.act(reply)
    }

    /// Label of the Posts tab, with the unviewed count.
    pub(super) fn posts_tab_label(&self) -> String {
        match self.posts.unviewed_total() {
            0 => "Posts".to_string(),
            n => format!("Posts ({n})"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_filter_posts() {
        let mut p = Post { viewed: true, starred: true, ..Default::default() };
        assert!(in_section(&p, Section::Viewed) && in_section(&p, Section::Starred) && !in_section(&p, Section::Unviewed));
        p.state = PostState::Removed;
        assert!(!in_section(&p, Section::Viewed));
    }

    #[test]
    fn fast_check_arguments_are_required_while_it_is_on() {
        let mut d = SiteDraft::from_defaults("Instagram Posts");
        d.gallery_fast = true;
        assert!(d.gallery_fast && !d.bad_gallery_fast_args() && d.build(&PostSite::default()).is_some());
        d.gallery_fast_args = "  ".into();
        assert!(d.bad_gallery_fast_args() && d.build(&PostSite::default()).is_none());
        d.gallery_fast_args = "--post-range 1-1".into();
        assert!(d.bad_gallery_fast_args());
        d.gallery_fast_args = "--post-range 1-1 {url}".into();
        assert!(!d.bad_gallery_fast_args());
        d.gallery_fast = false;
        d.gallery_fast_args.clear();
        assert!(!d.bad_gallery_fast_args() && d.build(&PostSite::default()).is_some());
        d.post_lister = PostLister::Off;
        d.gallery_fast = true;
        assert!(!d.bad_gallery_fast_args());
    }

    #[test]
    fn search_matches_title_or_account() {
        let p = Post { title: "Funny Cat".into(), account: "Emiru".into(), ..Default::default() };
        assert!(matches_query(&p, "") && matches_query(&p, "cat") && matches_query(&p, "emi") && !matches_query(&p, "dog"));
    }

    #[test]
    fn search_narrows_the_sidebar() {
        let account = |name: &str| Account { name: name.into(), url: String::new(), enabled: true, baselined: false, log_stdout: false, log_stderr: false, channel_id: None, latest_id: None, priority: CheckPriority::Normal, tikwm: None };
        let mut st = PostsState::new();
        st.board.cfg.sites = vec![PostSite { id: 1, accounts: vec![account("Emiru"), account("Other"), account("Third")], ..Default::default() }];
        st.board.posts = vec![Post { site_id: 1, account: "other".into(), title: "Funny Cat".into(), ..Default::default() }];
        let names = |st: &PostsState| st.sidebar_accounts().iter().flat_map(|(_, a)| a.iter().map(|a| a.name.clone())).collect::<Vec<_>>();
        st.search = "emi".into();
        assert_eq!(names(&st), ["Emiru"]);
        st.search = "cat".into();
        assert_eq!(names(&st), ["Other"]);
        st.account = Some((1, "Third".into()));
        assert_eq!(names(&st), ["Other", "Third"]);
        st.section = Section::Viewed;
        assert_eq!(names(&st), ["Third"]);
        st.reset_filters();
        assert_eq!(names(&st).len(), 3);
    }

    #[test]
    fn events_update_the_read_model() {
        let mut st = PostsState::new();
        let a = Post { id: "a".into(), ..Default::default() };
        st.apply(PostsEvent::Library(vec![a.clone()]));
        st.apply(PostsEvent::Changed(vec![Post { starred: true, ..a }, Post { id: "b".into(), ..Default::default() }]));
        assert_eq!(st.board.posts.len(), 2);
        assert!(st.board.posts[0].starred);
        st.apply(PostsEvent::Removed(vec!["a".into()]));
        assert_eq!(st.board.posts.len(), 1);
    }

    #[test]
    fn an_account_the_site_rejects_is_not_sent() {
        let settings = crate::settings::default_settings();
        let mut st = PostsState::new();
        let reply = st.update(PostsMsg::AddAccount, &settings);
        assert!(reply.commands.is_empty());
    }

    #[test]
    fn sites_collapse_and_expand() {
        let settings = crate::settings::default_settings();
        let mut st = PostsState::new();
        let account = Account { name: "a".into(), url: String::new(), enabled: true, baselined: false, log_stdout: false, log_stderr: false, channel_id: None, latest_id: None, priority: CheckPriority::Normal, tikwm: None };
        st.board.cfg.sites = vec![PostSite { id: 1, accounts: vec![account], ..Default::default() }, PostSite { id: 2, ..Default::default() }];
        assert!(st.any_expanded() && !st.any_collapsed());
        let _ = st.update(PostsMsg::ToggleSite(1), &settings);
        assert!(st.any_collapsed() && !st.any_expanded());
        let _ = st.update(PostsMsg::ExpandAll, &settings);
        assert!(st.collapsed.is_empty());
        let _ = st.update(PostsMsg::CollapseAll, &settings);
        assert!(st.collapsed.contains(&1) && !st.collapsed.contains(&2));
    }

    #[test]
    fn marking_all_viewed_asks_the_monitor() {
        let settings = crate::settings::default_settings();
        let mut st = PostsState::new();
        st.apply(PostsEvent::Library(vec![Post { id: "a".into(), ..Default::default() }]));
        let reply = st.update(PostsMsg::MarkAllViewed, &settings);
        assert!(matches!(reply.commands.as_slice(), [PolicyCommand::Posts(PostsCommand::SetViewed { viewed: true, .. })]));
    }
}
