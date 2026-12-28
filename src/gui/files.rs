//! State, messages and logic of the Files tab.

use super::{App, Msg, Reply, Tab, prefs};
use crate::api::{now_secs, Settings};
use crate::filemgr::claims::{Claim, FileClaims};
use crate::filemgr::jobs::{self, FixupSpec, MoveSpec, Outcome, Token, TrimSpec};
use crate::filemgr::ops::{self, DeleteMode};
use crate::filemgr::owners::{self, Who};
use crate::filemgr::player::{self, Kind};
use crate::filemgr::postfiles::path_key;
use crate::filemgr::rows::{self, GroupBy, Row, Sel, Sort, SortKey};
use crate::filemgr::scan::{self, FileRec, Root, ScanResult};
use crate::filemgr::file_name;
use crate::policy::PolicyCommand;
use crate::posts::{PostsBoard, PostsCommand};
use iced::widget::scrollable::{AbsoluteOffset, Viewport};
use iced::{Task, keyboard};
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Height of one list row in pixels.
pub const ROW_H: f32 = 28.0;
const SCAN_EVERY: Duration = Duration::from_millis(900);
/// Scan interval while nothing is recording, being written or being moved.
const SCAN_IDLE_EVERY: Duration = Duration::from_secs(4);
const STATUS_SECS: u64 = 4;
const TRIM_IDS: [&str; 6] = ["files-trim-0", "files-trim-1", "files-trim-2", "files-trim-3", "files-trim-4", "files-trim-5"];

pub fn scroll_id() -> iced::widget::Id {
    iced::widget::Id::new("files-scroll")
}

/// Id of one Trim time field; `n` counts the six fields from the start hours.
pub fn trim_id(n: usize) -> iced::widget::Id {
    iced::widget::Id::new(TRIM_IDS[n.min(5)])
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobKind {
    Fixup,
    Trim,
    Move,
}

impl JobKind {
    pub fn label(self) -> &'static str {
        match self {
            JobKind::Fixup => "Fixup",
            JobKind::Trim => "Trim",
            JobKind::Move => "Move",
        }
    }

    /// Tag shown on the file's row while the job runs.
    pub fn busy(self) -> &'static str {
        match self {
            JobKind::Fixup => "Fixing…",
            JobKind::Trim => "Trimming…",
            JobKind::Move => "Moving…",
        }
    }
}

pub struct RunningJob {
    pub id: u64,
    pub kind: JobKind,
    pub target: PathBuf,
    pub token: Arc<Token>,
    /// Keeps the files to this job until it is reported done.
    _claim: Claim,
}

/// The inline action panel under the header.
#[derive(Debug, Clone, PartialEq)]
pub enum Panel {
    Fixup { target: PathBuf, delete_original: bool, convert_mp4: bool },
    Trim { target: PathBuf, start: [String; 3], end: [String; 3], delete_original: bool, convert_mp4: bool },
    Move { target: PathBuf, fixup: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelKind {
    Fixup,
    Trim,
    Move,
}

impl Panel {
    pub fn kind(&self) -> PanelKind {
        match self {
            Panel::Fixup { .. } => PanelKind::Fixup,
            Panel::Trim { .. } => PanelKind::Trim,
            Panel::Move { .. } => PanelKind::Move,
        }
    }
}

/// The file a move is currently writing at its destination.
pub struct Moving {
    pub name: String,
    pub tmp: PathBuf,
    pub size: u64,
    pub rate: f64,
    pub last_poll: Instant,
}

pub struct FilesState {
    /// How many files were being written when the rows were last built.
    built_writing: usize,
    /// The rows need rebuilding even if the next scan finds no changes.
    stale: bool,
    pub records: HashMap<PathBuf, FileRec>,
    pub roots: Vec<Root>,
    pub rows: Vec<Row>,
    pub sel: Option<Sel>,
    pub collapsed: HashSet<PathBuf>,
    pub sort: Sort,
    pub group: GroupBy,
    /// Streamer and site name pairs used to match unrecorded files.
    known: Vec<(String, String)>,
    /// Each file's streamer and site as of the last rebuild.
    who: HashMap<PathBuf, Who>,
    built_owners: u64,
    pub delete_empty: bool,
    pub hide_posts: bool,
    pub move_dir: String,
    pub panel: Option<Panel>,
    pub jobs: Vec<RunningJob>,
    /// Files with a job or deletion in progress in either front end.
    pub claims: FileClaims,
    pub moving: Option<Moving>,
    status: Option<(String, u64)>,
    scanning: bool,
    last_scan: Option<Instant>,
    pub(super) scroll_y: f32,
    view_h: f32,
    next_job: u64,
}

impl FilesState {
    pub fn new() -> Self {
        let p = prefs::load_files();
        FilesState {
            records: HashMap::new(),
            roots: Vec::new(),
            rows: Vec::new(),
            sel: None,
            collapsed: HashSet::new(),
            sort: Sort { key: SortKey::from_name(&p.sort), asc: p.asc },
            group: GroupBy::from_id(&p.group_by),
            known: Vec::new(),
            who: HashMap::new(),
            built_owners: 0,
            delete_empty: p.delete_empty,
            hide_posts: p.hide_posts,
            move_dir: p.move_dir,
            panel: None,
            jobs: Vec::new(),
            claims: FileClaims::default(),
            moving: None,
            status: None,
            scanning: false,
            last_scan: None,
            built_writing: 0,
            stale: true,
            scroll_y: 0.0,
            view_h: 0.0,
            next_job: 1,
        }
    }

    /// Called when the tab is opened.
    pub fn on_enter(&mut self) {
        self.stale = true;
        self.scroll_y = 0.0;
        self.last_scan = None;
    }

    fn save_prefs(&self) {
        prefs::save_files(&prefs::FilesPrefs {
            sort: self.sort.key.name().to_string(),
            asc: self.sort.asc,
            group_by: self.group.id().to_string(),
            delete_empty: self.delete_empty,
            hide_posts: self.hide_posts,
            move_dir: self.move_dir.clone(),
        });
    }

    /// Rebuilds the rows; returns true when the selection moved to another item.
    fn rebuild(&mut self) -> bool {
        self.stale = false;
        self.built_owners = owners::version();
        self.who = if self.group.is_virtual() {
            let stored = owners::snapshot();
            self.records.iter().map(|(p, r)| (p.clone(), owners::resolve(p, &r.root, &stored, &self.known))).collect()
        } else {
            HashMap::new()
        };
        let rows = rows::build_rows(&self.roots, &self.records, self.sort, self.group, &self.who, &self.collapsed, Instant::now());
        let sel = rows::keep_selection(&self.rows, self.sel.as_ref(), &rows, self.group != GroupBy::None);
        let moved = sel != self.sel;
        self.sel = sel;
        self.rows = rows;
        moved
    }

    fn say(&mut self, msg: impl Into<String>) {
        self.status = Some((msg.into(), now_secs()));
    }

    /// The status line text while it is still fresh.
    pub fn status_text(&self, now: u64) -> Option<&str> {
        self.status.as_ref().filter(|(_, at)| now.saturating_sub(*at) < STATUS_SECS).map(|(m, _)| m.as_str())
    }

    /// The running job working on `path`.
    pub fn job_for(&self, path: &Path) -> Option<&RunningJob> {
        self.jobs.iter().find(|j| j.target == path)
    }

    /// True when the selection is a file.
    pub fn file_selected(&self) -> bool {
        matches!(self.sel, Some(Sel::File(_)))
    }

    /// Every collapsible group below an output folder under the current grouping.
    fn group_paths(&self) -> HashSet<PathBuf> {
        match self.group {
            GroupBy::None => HashSet::new(),
            GroupBy::Folder => rows::subfolders(&self.records, &self.roots),
            g => rows::group_keys(&self.records, &self.roots, g, &self.who),
        }
    }

    /// True when some group is currently collapsed.
    pub fn any_collapsed(&self) -> bool {
        self.group_paths().iter().any(|d| self.collapsed.contains(d))
    }

    /// True when some group is currently expanded.
    pub fn any_expanded(&self) -> bool {
        self.group_paths().iter().any(|d| !self.collapsed.contains(d))
    }
}

#[derive(Debug, Clone)]
pub enum FilesMsg {
    Scanned(ScanResult),
    Key(keyboard::Event),
    Scrolled(Viewport),
    Select(Sel),
    Activate(Sel),
    HeaderSort(SortKey),
    SetGroup(GroupBy),
    ToggleDeleteEmpty(bool),
    ToggleHidePosts(bool),
    SyncPosts,
    ExpandAll,
    CollapseAll,
    OpenSelected,
    RevealSelected,
    DeleteSelected,
    OpenPanel(PanelKind),
    ClosePanel,
    FixupDelete(bool),
    FixupMp4(bool),
    TrimField(bool, usize, String),
    TrimDelete(bool),
    TrimMp4(bool),
    MoveFixup(bool),
    RunFixup,
    RunTrim,
    ChooseMoveDest,
    MoveDestChosen(Option<PathBuf>),
    CancelJob(u64),
    JobDone(u64, Outcome),
}

/// What the Files tab reads from the rest of the app.
pub(super) struct FilesContext<'a> {
    pub(super) settings: &'a Settings,
    /// The Posts library, to hide its files and pick their players.
    pub(super) posts: &'a PostsBoard,
    /// A recorder is running, so files are changing.
    pub(super) recording: bool,
    /// The window's height, which estimates the list's until it has reported its own.
    pub(super) window_h: f32,
}

/// Subscription mapper for key presses on the Files tab.
pub fn key_msg(e: keyboard::Event) -> Msg {
    Msg::Files(FilesMsg::Key(e))
}

impl FilesState {
    /// Starts a rescan once a second while the Files tab is shown.
    pub(super) fn tick(&mut self, ctx: &FilesContext) -> Task<Msg> {
        let now = Instant::now();
        let busy = ctx.recording || self.built_writing > 0 || !self.jobs.is_empty() || self.moving.is_some();
        let every = if busy { SCAN_EVERY } else { SCAN_IDLE_EVERY };
        if self.scanning || self.last_scan.is_some_and(|t| now.duration_since(t) < every) {
            return Task::none();
        }
        let roots = scan::settings_roots(ctx.settings);
        let moving = self.moving.as_ref().map(|m| m.tmp.clone());
        self.scanning = true;
        self.last_scan = Some(now);
        let known = owners::known_streamers(ctx.settings);
        self.stale |= self.roots != roots || self.known != known;
        self.known = known;
        self.roots = roots.clone();
        Task::perform(
            async move { tokio::task::spawn_blocking(move || scan::scan(&roots, moving.as_deref())).await.unwrap_or_default() },
            |r| Msg::Files(FilesMsg::Scanned(r)),
        )
    }

    /// Makes sure the selected row is inside the visible part of the list.
    fn scroll_to_selected(&mut self, window_h: f32) -> Task<Msg> {
        let Some(sel) = &self.sel else { return Task::none() };
        let Some(i) = rows::row_index(&self.rows, sel) else { return Task::none() };
        let h = self.view_height(window_h);
        let (top, off) = (i as f32 * ROW_H, self.scroll_y);
        let y = if top < off {
            top
        } else if top + ROW_H > off + h {
            top + ROW_H - h
        } else {
            return Task::none();
        };
        self.scroll_y = y;
        iced::widget::operation::scroll_to(scroll_id(), AbsoluteOffset { x: 0.0, y })
    }

    /// Centres the selected row in the list when it would be outside the visible area.
    fn center_selected(&mut self, window_h: f32) -> Task<Msg> {
        let Some(sel) = &self.sel else { return Task::none() };
        let Some(i) = rows::row_index(&self.rows, sel) else { return Task::none() };
        let h = self.view_height(window_h);
        let max = (self.rows.len() as f32 * ROW_H - h).max(0.0);
        let (top, off) = (i as f32 * ROW_H, self.scroll_y.min(max));
        if top >= off && top + ROW_H <= off + h {
            return Task::none();
        }
        let y = ((i as f32 + 0.5) * ROW_H - h / 2.0).clamp(0.0, max);
        self.scroll_y = y;
        iced::widget::operation::scroll_to(scroll_id(), AbsoluteOffset { x: 0.0, y })
    }

    pub(super) fn view_height(&self, window_h: f32) -> f32 {
        if self.view_h > 0.0 { self.view_h } else { (window_h - 330.0).max(ROW_H * 4.0) }
    }

    fn select(&mut self, sel: Option<Sel>, window_h: f32) -> Task<Msg> {
        if sel.is_none() {
            return Task::none();
        }
        self.sel = sel;
        self.scroll_to_selected(window_h)
    }

    fn key(&mut self, ev: keyboard::Event, ctx: &FilesContext) -> Task<Msg> {
        use keyboard::Key;
        use keyboard::key::Named;
        let keyboard::Event::KeyPressed { key, modifiers, .. } = ev else { return Task::none() };
        if self.panel.is_some() {
            if key.as_ref() == Key::Named(Named::Escape) {
                self.panel = None;
            }
            return Task::none();
        }
        let page = ((self.view_height(ctx.window_h) / ROW_H) as isize - 1).max(1);
        let cur = self.sel.clone();
        match key.as_ref() {
            Key::Named(Named::ArrowUp) => {
                let s = rows::step(&self.rows, cur.as_ref(), -1);
                self.select(s, ctx.window_h)
            }
            Key::Named(Named::ArrowDown) => {
                let s = rows::step(&self.rows, cur.as_ref(), 1);
                self.select(s, ctx.window_h)
            }
            Key::Named(Named::PageUp) => {
                let s = rows::step(&self.rows, cur.as_ref(), -page);
                self.select(s, ctx.window_h)
            }
            Key::Named(Named::PageDown) => {
                let s = rows::step(&self.rows, cur.as_ref(), page);
                self.select(s, ctx.window_h)
            }
            Key::Named(Named::Home) => {
                let s = rows::edge(&self.rows, false);
                self.select(s, ctx.window_h)
            }
            Key::Named(Named::End) => {
                let s = rows::edge(&self.rows, true);
                self.select(s, ctx.window_h)
            }
            Key::Named(Named::Enter) => {
                if let Some(s) = cur {
                    self.activate(s, ctx);
                }
                Task::none()
            }
            Key::Named(Named::Space) | Key::Character(" ") => {
                self.reveal_selected();
                Task::none()
            }
            Key::Named(Named::Delete) => self.delete(modifiers.shift(), ctx.window_h),
            _ => Task::none(),
        }
    }

    /// Opens a file, or toggles a folder.
    fn activate(&mut self, sel: Sel, ctx: &FilesContext) {
        match sel {
            Sel::File(p) => player::open_file(&p, &self.player_command(&p, ctx)),
            Sel::Folder(p) => self.toggle(p),
        }
    }

    /// The player command for a file: its post's site, else its recording's site, else the global one.
    fn player_command(&self, path: &Path, ctx: &FilesContext) -> String {
        let global = &ctx.settings.players;
        let key = path_key(path);
        let post = ctx.posts.posts.iter().find(|p| p.file.as_deref().is_some_and(|f| path_key(Path::new(f)) == key));
        if let Some(post) = post {
            let kind = if post.photo { Kind::Image } else { Kind::Video };
            let (video, image) = ctx.posts.cfg.site(post.site_id).map_or(("", ""), |s| (s.player_path.as_str(), s.image_player.as_str()));
            return player::choose(kind, video, image, global);
        }
        let Some(kind) = Kind::of(path) else { return String::new() };
        let root = self.records.get(path).map_or(Path::new(""), |r| r.root.as_path());
        let who = owners::resolve(path, root, &owners::snapshot(), &self.known);
        let site = who.site.and_then(|name| ctx.settings.sites.iter().find(|s| s.name == name));
        let (video, image) = site.map_or(("", ""), |s| (s.players.video_player.as_str(), s.players.image_player.as_str()));
        player::choose(kind, video, image, global)
    }

    fn toggle(&mut self, p: PathBuf) {
        if !self.collapsed.remove(&p) {
            self.collapsed.insert(p);
        }
        self.rebuild();
    }

    fn reveal_selected(&mut self) {
        let path = match &self.sel {
            Some(Sel::File(p)) => p.clone(),
            Some(Sel::Folder(p)) if rows::is_virtual(p) => {
                self.say("That group is not a folder on disk");
                return;
            }
            Some(Sel::Folder(p)) => p.clone(),
            None => return,
        };
        if let Err(e) = ops::reveal(&path) {
            self.say(format!("Could not open folder: {e}"));
        }
    }

    fn delete(&mut self, permanent: bool, window_h: f32) -> Task<Msg> {
        let Some(Sel::File(path)) = self.sel.clone() else { return Task::none() };
        if self.job_for(&path).is_some() {
            self.say("That file has a job running - cancel it first");
            return Task::none();
        }
        let Some(_claim) = self.claims.claim(&[&path]) else {
            self.say("That file has a job running in the Web UI");
            return Task::none();
        };
        let mode = if permanent { DeleteMode::Permanent } else { DeleteMode::Trash };
        let root = self.records.get(&path).map(|r| r.root.clone());
        let name = file_name(&path).into_owned();
        match ops::delete(&path, mode) {
            Err(e) => {
                self.say(format!("Delete failed: {e}"));
                Task::none()
            }
            Ok(()) => {
                self.records.remove(&path);
                let note = match (self.delete_empty, root, path.parent()) {
                    (true, Some(r), Some(dir)) => ops::remove_empty_folder(dir, &r, mode),
                    _ => String::new(),
                };
                self.rebuild();
                let how = if permanent { "Deleted permanently" } else { "Moved to recycle bin" };
                self.say(format!("{how}: {name}{note}"));
                self.center_selected(window_h)
            }
        }
    }

    /// Checks a job can start for `target`; says why in the status line when it cannot.
    fn can_start(&mut self, kind: JobKind, target: &Path) -> bool {
        let label = kind.label();
        if !target.is_file() {
            self.say(format!("{label} failed: the file no longer exists"));
            return false;
        }
        if self.jobs.iter().any(|j| j.kind == kind) {
            self.say(format!("A {label} is already running - please wait"));
            return false;
        }
        if self.job_for(target).is_some() {
            self.say("That file already has a job running");
            return false;
        }
        true
    }

    /// Holds `paths` for a job; says why in the status line when the Web UI has one of them.
    fn hold(&mut self, paths: &[&Path]) -> Option<Claim> {
        let claim = self.claims.claim(paths);
        if claim.is_none() {
            self.say("That file has a job running in the Web UI");
        }
        claim
    }

    fn launch<F, Fut>(&mut self, kind: JobKind, target: PathBuf, claim: Claim, make: F) -> Task<Msg>
    where
        F: FnOnce(Arc<Token>) -> Fut,
        Fut: Future<Output = Outcome> + Send + 'static,
    {
        let id = self.next_job;
        self.next_job += 1;
        let token = Arc::new(Token::default());
        let fut = make(token.clone());
        self.jobs.push(RunningJob { id, kind, target, token, _claim: claim });
        Task::perform(fut, move |o| Msg::Files(FilesMsg::JobDone(id, o)))
    }

    /// Handles a message of the tab. The reply holds the command for the Posts monitor and the line
    /// for the Log tab, where there is one.
    pub(super) fn update(&mut self, m: FilesMsg, ctx: &FilesContext) -> Reply {
        let mut task = Task::none();
        let mut reply = Reply::none();
        match m {
            FilesMsg::Scanned(mut res) => {
                let now = Instant::now();
                let mut files = std::mem::take(&mut res.files);
                if self.hide_posts {
                    let hidden = crate::posts::post_files(&ctx.posts.posts);
                    files.retain(|s| !hidden.hides(&s.path));
                }
                self.scanning = false;
                let changed = scan::merge(&mut self.records, files, now);
                if let (Some(mv), Some(size)) = (self.moving.as_mut(), res.moving) {
                    let dt = now.saturating_duration_since(mv.last_poll).as_secs_f64().max(0.001);
                    if size != mv.size {
                        mv.rate = (size as f64 - mv.size as f64) / dt;
                    }
                    mv.size = size;
                    mv.last_poll = now;
                }
                let writing = self.records.values().filter(|r| r.writing(now)).count();
                if changed || self.stale || writing != self.built_writing || owners::version() != self.built_owners {
                    self.built_writing = writing;
                    let had_sel = self.sel.is_some();
                    if self.rebuild() && had_sel {
                        task = self.center_selected(ctx.window_h);
                    }
                }
            }
            FilesMsg::Key(ev) => task = self.key(ev, ctx),
            FilesMsg::Scrolled(v) => {
                self.scroll_y = v.absolute_offset().y;
                self.view_h = v.bounds().height;
            }
            FilesMsg::Select(s) => {
                if let Sel::Folder(p) = &s {
                    self.toggle(p.clone());
                }
                self.sel = Some(s);
            }
            FilesMsg::Activate(s) => self.activate(s, ctx),
            FilesMsg::HeaderSort(k) => {
                self.sort = self.sort.click(k);
                self.save_prefs();
                self.rebuild();
            }
            FilesMsg::SetGroup(g) => {
                self.group = g;
                self.save_prefs();
                self.rebuild();
            }
            FilesMsg::ToggleDeleteEmpty(on) => {
                self.delete_empty = on;
                self.save_prefs();
            }
            FilesMsg::ToggleHidePosts(on) => {
                self.hide_posts = on;
                self.save_prefs();
                self.stale = true;
                self.last_scan = None;
            }
            FilesMsg::SyncPosts => {
                reply.commands.push(PolicyCommand::Posts(PostsCommand::SyncFiles));
            }
            FilesMsg::ExpandAll => {
                self.collapsed.clear();
                self.rebuild();
            }
            FilesMsg::CollapseAll => {
                let subs = self.group_paths();
                self.collapsed.extend(subs);
                self.rebuild();
            }
            FilesMsg::OpenSelected => {
                if let Some(Sel::File(p)) = self.sel.clone() {
                    self.activate(Sel::File(p), ctx);
                }
            }
            FilesMsg::RevealSelected => self.reveal_selected(),
            FilesMsg::DeleteSelected => task = self.delete(false, ctx.window_h),
            FilesMsg::OpenPanel(kind) => {
                if self.panel.as_ref().map(Panel::kind) == Some(kind) {
                    self.panel = None;
                } else if let Some(Sel::File(target)) = self.sel.clone() {
                    self.panel = Some(match kind {
                        PanelKind::Fixup => Panel::Fixup { target, delete_original: true, convert_mp4: true },
                        PanelKind::Trim => Panel::Trim {
                            target,
                            start: Default::default(),
                            end: Default::default(),
                            delete_original: false,
                            convert_mp4: false,
                        },
                        PanelKind::Move => Panel::Move { target, fixup: false },
                    });
                }
            }
            FilesMsg::ClosePanel => self.panel = None,
            FilesMsg::FixupDelete(v) => {
                if let Some(Panel::Fixup { delete_original, .. }) = &mut self.panel {
                    *delete_original = v;
                }
            }
            FilesMsg::FixupMp4(v) => {
                if let Some(Panel::Fixup { convert_mp4, .. }) = &mut self.panel {
                    *convert_mp4 = v;
                }
            }
            FilesMsg::TrimDelete(v) => {
                if let Some(Panel::Trim { delete_original, .. }) = &mut self.panel {
                    *delete_original = v;
                }
            }
            FilesMsg::TrimMp4(v) => {
                if let Some(Panel::Trim { convert_mp4, .. }) = &mut self.panel {
                    *convert_mp4 = v;
                }
            }
            FilesMsg::MoveFixup(v) => {
                if let Some(Panel::Move { fixup, .. }) = &mut self.panel {
                    *fixup = v;
                }
            }
            FilesMsg::TrimField(is_end, i, v) => {
                let digits: String = v.chars().filter(|c| c.is_ascii_digit()).take(2).collect();
                if let Some(Panel::Trim { start, end, .. }) = &mut self.panel {
                    let slot = if is_end { &mut end[i] } else { &mut start[i] };
                    let filled = slot.len() < 2 && digits.len() == 2;
                    *slot = digits;
                    let n = usize::from(is_end) * 3 + i;
                    if filled && n < 5 {
                        task = iced::widget::operation::focus(trim_id(n + 1));
                    }
                }
            }
            FilesMsg::RunFixup => {
                let Some(Panel::Fixup { target, delete_original, convert_mp4 }) = self.panel.clone() else { return reply };
                if !self.can_start(JobKind::Fixup, &target) {
                    return reply;
                }
                let Some(claim) = self.hold(&[&target]) else { return reply };
                self.panel = None;
                self.say(format!("Fixup started: {}", file_name(&target)));
                let spec = FixupSpec { path: target.clone(), delete_original, convert_mp4 };
                task = self.launch(JobKind::Fixup, target, claim, move |t| jobs::fixup(spec, t));
            }
            FilesMsg::RunTrim => {
                let Some(Panel::Trim { target, start, end, delete_original, convert_mp4 }) = self.panel.clone() else { return reply };
                let (s, e) = match (jobs::parse_hms(&start), jobs::parse_hms(&end)) {
                    (Ok(s), Ok(e)) => (s, e),
                    (Err(m), _) | (_, Err(m)) => {
                        self.say(m);
                        return reply;
                    }
                };
                if e <= s {
                    self.say("End must be after Start");
                    return reply;
                }
                if !self.can_start(JobKind::Trim, &target) {
                    return reply;
                }
                let Some(claim) = self.hold(&[&target]) else { return reply };
                self.panel = None;
                self.say(format!("Trim started: {}", file_name(&target)));
                let spec = TrimSpec { path: target.clone(), start: jobs::fmt_hms(s), end: jobs::fmt_hms(e), delete_original, convert_mp4 };
                task = self.launch(JobKind::Trim, target, claim, move |t| jobs::trim(spec, t));
            }
            FilesMsg::ChooseMoveDest => {
                let Some(Panel::Move { target, .. }) = &self.panel else { return reply };
                let name = file_name(target).into_owned();
                let dir = PathBuf::from(&self.move_dir);
                task = Task::perform(
                    async move {
                        let mut dlg = rfd::AsyncFileDialog::new().set_title("Move file to").set_file_name(name);
                        if dir.is_dir() {
                            dlg = dlg.set_directory(dir);
                        }
                        dlg.save_file().await.map(|h| h.path().to_path_buf())
                    },
                    |p| Msg::Files(FilesMsg::MoveDestChosen(p)),
                );
            }
            FilesMsg::MoveDestChosen(None) => {}
            FilesMsg::MoveDestChosen(Some(dest)) => {
                let Some(Panel::Move { target, fixup }) = self.panel.clone() else { return reply };
                if !self.can_start(JobKind::Move, &target) {
                    return reply;
                }
                let Some(claim) = self.hold(&[&target, &dest]) else { return reply };
                self.panel = None;
                if let Some(dir) = dest.parent() {
                    self.move_dir = dir.to_string_lossy().into_owned();
                    self.save_prefs();
                }
                let cleanup = if self.delete_empty {
                    let root = self.records.get(&target).map(|r| r.root.clone());
                    root.zip(target.parent().map(Path::to_path_buf)).map(|(r, folder)| (folder, r))
                } else {
                    None
                };
                self.moving = Some(Moving { name: file_name(&dest).into_owned(), tmp: jobs::move_tmp(&dest), size: 0, rate: 0.0, last_poll: Instant::now() });
                self.say(format!("Move started: {}", file_name(&target)));
                let spec = MoveSpec { src: target.clone(), dest, fixup, cleanup };
                task = self.launch(JobKind::Move, target, claim, move |t| jobs::move_file(spec, t));
            }
            FilesMsg::CancelJob(id) => {
                let cancelled = self.jobs.iter().find(|j| j.id == id).is_some_and(|j| j.token.cancel());
                if cancelled {
                    self.say("Cancelling…");
                }
            }
            FilesMsg::JobDone(id, outcome) => {
                if let Some(pos) = self.jobs.iter().position(|j| j.id == id) {
                    let job = self.jobs.remove(pos);
                    if job.kind == JobKind::Move {
                        self.moving = None;
                    }
                }
                let (Outcome::Done(msg) | Outcome::Cancelled(msg) | Outcome::Failed(msg)) = outcome;
                self.say(msg.clone());
                self.last_scan = None;
                reply.notes.push(format!("Files: {msg}"));
            }
        }
        reply.task = task;
        reply
    }
}

impl App {
    pub(super) fn files_tick(&mut self) -> Task<Msg> {
        let ctx = FilesContext {
            settings: &self.settings,
            posts: &self.posts.board,
            recording: !self.processes.is_empty(),
            window_h: self.display_prefs.win_h,
        };
        self.files.tick(&ctx)
    }

    pub(super) fn files_update(&mut self, m: FilesMsg) -> Task<Msg> {
        // A key press can still arrive just after the tab is left.
        if matches!(m, FilesMsg::Key(_)) && self.tab != Tab::Files {
            return Task::none();
        }
        let ctx = FilesContext {
            settings: &self.settings,
            posts: &self.posts.board,
            recording: !self.processes.is_empty(),
            window_h: self.display_prefs.win_h,
        };
        let reply = self.files.update(m, &ctx);
        self.act(reply)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx<'a>(settings: &'a Settings, posts: &'a PostsBoard) -> FilesContext<'a> {
        FilesContext { settings, posts, recording: false, window_h: 700.0 }
    }

    #[test]
    fn syncing_posts_asks_the_monitor() {
        let (settings, posts) = (crate::settings::default_settings(), PostsBoard::default());
        let reply = FilesState::new().update(FilesMsg::SyncPosts, &ctx(&settings, &posts));
        assert!(matches!(reply.commands.as_slice(), [PolicyCommand::Posts(PostsCommand::SyncFiles)]));
    }

    #[test]
    fn a_finished_job_is_reported_and_logged() {
        let (settings, posts) = (crate::settings::default_settings(), PostsBoard::default());
        let mut files = FilesState::new();
        let reply = files.update(FilesMsg::JobDone(1, Outcome::Done("Trimmed a.mp4".into())), &ctx(&settings, &posts));
        assert_eq!(reply.notes, vec!["Files: Trimmed a.mp4".to_string()]);
        assert_eq!(files.status_text(now_secs()), Some("Trimmed a.mp4"));
    }
}
