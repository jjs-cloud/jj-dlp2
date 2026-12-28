//! State, messages and logic of the Log tab's Output sub-tab.

use super::{App, Msg, Reply, prefs};
use crate::api::{SiteId, StreamerId};
use crate::logfile;
use crate::filemgr::ops;
use crate::posts::{LogTarget, PostsCommand};
use crate::policy::{PolicyCommand, logtail};
use iced::Task;
use iced::widget::scrollable::AbsoluteOffset;
use iced::widget::text_editor::{Action, Content, Edit, Motion};
use std::collections::HashSet;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::Arc;

/// Scrollable id of the file list.
pub fn list_scroll_id() -> iced::widget::Id {
    iced::widget::Id::new("logs-list-scroll")
}

/// Lines loaded when a file is opened.
const TAIL_LINES: usize = 500;
/// The view is cut back to `VIEW_KEEP` lines once it holds more than `VIEW_MAX`.
const VIEW_MAX: usize = 2000;
const VIEW_KEEP: usize = 1000;
/// Most lines held back while following is paused.
const PENDING_MAX: usize = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogKind {
    Stdout,
    Stderr,
}

impl LogKind {
    /// The name used in log file names.
    pub fn file_label(self) -> &'static str {
        match self {
            LogKind::Stdout => "stdout",
            LogKind::Stderr => "stderr",
        }
    }
}

#[derive(Debug, Clone)]
pub enum LogsMsg {
    Open(PathBuf, String),
    Listed(HashSet<String>),
    Polled(u64, Result<logtail::Chunk, ErrorKind>),
    Action(Action),
    SetFollow(bool),
    SetWrap(bool),
    Copy,
    RevealFolder,
    OpenUiLog,
    ListScrolled(f32),
    SetLogNew(bool),
    ToggleStreamer(StreamerId, LogKind, bool),
    ToggleChecker(SiteId, LogKind, bool),
    TogglePostChecker(SiteId, String, LogKind, bool),
    TogglePostDownloader(SiteId, LogKind, bool),
}

pub struct LogsState {
    /// File names present in the logs folder.
    pub existing: HashSet<String>,
    /// The viewed file and its display label.
    pub open: Option<(PathBuf, String)>,
    pub content: Content,
    pub follow: bool,
    pub wrap: bool,
    /// Scroll offset of the file list.
    list_y: f32,
    /// The saved offset was just restored and no scroll has been reported since.
    restoring: bool,
    /// The viewed file does not exist (yet).
    pub missing: bool,
    /// Lines that arrived while following was paused.
    pub pending: Vec<String>,
    offset: Option<u64>,
    lines: usize,
    generation: u64,
    polling: bool,
    listing: bool,
}

impl LogsState {
    pub fn new() -> Self {
        LogsState {
            existing: HashSet::new(),
            open: None,
            content: Content::new(),
            follow: true,
            wrap: prefs::load_wrap_logs(),
            list_y: 0.0,
            restoring: false,
            missing: false,
            pending: Vec::new(),
            offset: None,
            lines: 0,
            generation: 0,
            polling: false,
            listing: false,
        }
    }

    /// Whether the file's name is in the logs folder.
    pub fn has_file(&self, path: &std::path::Path) -> bool {
        path.file_name().and_then(|n| n.to_str()).is_some_and(|n| self.existing.contains(n))
    }

    /// Stores a reported list offset, ignoring the zero a freshly shown list reports before the restore lands.
    fn note_list_scroll(&mut self, y: f32) {
        if self.restoring && y == 0.0 {
            return;
        }
        self.restoring = false;
        self.list_y = y;
    }

    fn start(&mut self, path: PathBuf, label: String) {
        self.generation += 1;
        self.open = Some((path, label));
        self.content = Content::new();
        self.lines = 0;
        self.offset = None;
        self.pending.clear();
        self.follow = true;
        self.missing = false;
        self.polling = false;
    }

    fn to_end(&mut self) {
        self.content.perform(Action::Move(Motion::DocumentEnd));
    }

    /// Replaces the view with the given lines.
    fn show(&mut self, lines: &[String]) {
        self.content = Content::with_text(&lines.join("\n"));
        self.lines = lines.len();
        self.to_end();
    }

    /// Adds lines at the end, cutting the view back when it grows too long.
    fn append(&mut self, lines: &[String]) {
        if lines.is_empty() {
            return;
        }
        if self.lines == 0 {
            return self.show(lines);
        }
        self.to_end();
        self.content.perform(Action::Edit(Edit::Paste(Arc::new(format!("\n{}", lines.join("\n"))))));
        self.lines += lines.len();
        if self.lines > VIEW_MAX {
            let text = self.content.text();
            let all: Vec<&str> = text.lines().collect();
            let keep: Vec<String> = all[all.len().saturating_sub(VIEW_KEEP)..].iter().map(|l| l.to_string()).collect();
            self.show(&keep);
        }
    }

    fn apply(&mut self, chunk: logtail::Chunk) {
        let started = std::time::Instant::now();
        let size = crate::perf::enabled().then(|| (chunk.lines.len(), chunk.lines.iter().map(String::len).sum::<usize>()));
        self.apply_chunk(chunk);
        if let Some((lines, bytes)) = size.filter(|_| started.elapsed().as_millis() >= 30) {
            crate::perf::note(&format!("slow logs.apply: {} ms for {lines} lines, {bytes} bytes", started.elapsed().as_millis()));
        }
    }

    fn apply_chunk(&mut self, chunk: logtail::Chunk) {
        self.missing = false;
        self.offset = Some(chunk.offset);
        if chunk.restart {
            self.pending.clear();
            self.show(&chunk.lines);
        } else if self.follow {
            self.append(&chunk.lines);
        } else {
            self.pending.extend(chunk.lines);
            let over = self.pending.len().saturating_sub(PENDING_MAX);
            self.pending.drain(..over);
        }
    }

    /// Applies a viewer action; selecting or moving away from the end pauses following.
    fn act(&mut self, action: Action) {
        if action.is_edit() {
            return;
        }
        let pauses = match &action {
            Action::Move(_)
            | Action::Select(_)
            | Action::SelectWord
            | Action::SelectLine
            | Action::SelectAll
            | Action::Drag(_) => true,
            Action::Scroll { lines } => *lines < 0,
            _ => false,
        };
        if pauses {
            self.follow = false;
        }
        self.content.perform(action);
    }

    fn set_follow(&mut self, on: bool) {
        self.follow = on;
        if on {
            let lines = std::mem::take(&mut self.pending);
            self.append(&lines);
            self.to_end();
        }
    }
}

impl LogsState {
    /// Puts the file list back at its remembered scroll offset.
    pub(super) fn restore_scroll(&mut self) -> Task<Msg> {
        if self.list_y <= 0.0 {
            return Task::none();
        }
        self.restoring = true;
        iced::widget::operation::scroll_to(list_scroll_id(), AbsoluteOffset { x: 0.0, y: self.list_y })
    }

    /// Refreshes the file list and the viewed file while the Output sub-tab is shown.
    pub(super) fn tick(&mut self) -> Task<Msg> {
        let mut tasks = vec![self.poll()];
        if !self.listing {
            self.listing = true;
            tasks.push(Task::perform(
                async { tokio::task::spawn_blocking(logtail::existing).await.unwrap_or_default() },
                |files| Msg::Logs(LogsMsg::Listed(files)),
            ));
        }
        Task::batch(tasks)
    }

    fn poll(&mut self) -> Task<Msg> {
        let Some((path, _)) = self.open.clone() else { return Task::none() };
        if self.polling {
            return Task::none();
        }
        self.polling = true;
        let (generation, offset) = (self.generation, self.offset);
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || logtail::read(&path, offset, TAIL_LINES)).await.unwrap_or(Err(ErrorKind::Other))
            },
            move |result| Msg::Logs(LogsMsg::Polled(generation, result)),
        )
    }

    /// Handles the file viewer's messages. The log switches change other screens' drafts, so
    /// `App::logs_update` handles those.
    pub(super) fn update(&mut self, m: LogsMsg) -> Reply {
        match m {
            LogsMsg::Open(path, label) => {
                self.start(path, label);
                return Reply::task(self.poll());
            }
            LogsMsg::Listed(files) => {
                self.listing = false;
                self.existing = files;
            }
            LogsMsg::Polled(generation, result) => {
                if generation != self.generation {
                    return Reply::none();
                }
                self.polling = false;
                match result {
                    Ok(chunk) => self.apply(chunk),
                    Err(ErrorKind::NotFound) => {
                        self.missing = true;
                        self.offset = None;
                    }
                    Err(_) => {}
                }
            }
            LogsMsg::Action(action) => self.act(action),
            LogsMsg::SetFollow(on) => self.set_follow(on),
            LogsMsg::SetWrap(on) => {
                self.wrap = on;
                prefs::save_wrap_logs(on);
            }
            LogsMsg::Copy => {
                let text = self.content.selection().unwrap_or_else(|| self.content.text());
                return Reply::task(iced::clipboard::write(text));
            }
            LogsMsg::RevealFolder => {
                let dir = logfile::logs_dir();
                let _ = std::fs::create_dir_all(&dir);
                let result = match &self.open {
                    Some((file, _)) => ops::reveal(file),
                    None => open::that_detached(&dir).map_err(|e| e.to_string()),
                };
                if let Err(e) = result {
                    return Reply { notes: vec![format!("could not open {}: {e}", dir.display())], ..Reply::none() };
                }
            }
            LogsMsg::OpenUiLog => ops::open_detached(crate::uilog::path()),
            LogsMsg::ListScrolled(y) => self.note_list_scroll(y),
            LogsMsg::SetLogNew(_)
            | LogsMsg::ToggleStreamer(..)
            | LogsMsg::ToggleChecker(..)
            | LogsMsg::TogglePostChecker(..)
            | LogsMsg::TogglePostDownloader(..) => {}
        }
        Reply::none()
    }
}

impl App {
    pub(super) fn logs_update(&mut self, m: LogsMsg) -> Task<Msg> {
        match m {
            LogsMsg::SetLogNew(on) => self.client.send(PolicyCommand::SetLogNew(on)),
            LogsMsg::ToggleStreamer(id, kind, on) => self.toggle_streamer_log(id, kind, on),
            LogsMsg::ToggleChecker(id, kind, on) => self.toggle_checker_log(id, kind, on),
            LogsMsg::TogglePostChecker(site_id, name, kind, on) => self.set_post_log(site_id, LogTarget::Checker(name), kind, on),
            LogsMsg::TogglePostDownloader(site_id, kind, on) => self.set_post_log(site_id, LogTarget::Downloader, kind, on),
            m => {
                let reply = self.logs.update(m);
                return self.act(reply);
            }
        }
        Task::none()
    }

    /// Saves a streamer's log switch and mirrors it into its open settings draft.
    fn toggle_streamer_log(&mut self, id: StreamerId, kind: LogKind, on: bool) {
        let Some(streamer) = self.settings.streamers.iter().find(|s| s.id == id) else { return };
        let mut options = streamer.options.clone();
        let draft = self.streamer_form.drafts.get_mut(&id);
        match kind {
            LogKind::Stdout => {
                options.log_stdout = on;
                if let Some(d) = draft {
                    d.log_stdout = on;
                }
            }
            LogKind::Stderr => {
                options.log_stderr = on;
                if let Some(d) = draft {
                    d.log_stderr = on;
                }
            }
        }
        self.client.send(PolicyCommand::SetStreamerOptions { id, options });
    }

    /// Saves a site's checker log switch and mirrors it into its open settings draft.
    fn toggle_checker_log(&mut self, id: SiteId, kind: LogKind, on: bool) {
        let Some(found) = self.settings.sites.iter().find(|s| s.id == id) else { return };
        let mut site = found.clone();
        let draft = self.site_form.drafts.get_mut(&id);
        match kind {
            LogKind::Stdout => {
                site.checking.log_checker_stdout = on;
                if let Some(d) = draft {
                    d.log_stdout = on;
                }
            }
            LogKind::Stderr => {
                site.checking.log_checker_stderr = on;
                if let Some(d) = draft {
                    d.log_stderr = on;
                }
            }
        }
        self.client.send(PolicyCommand::UpdateSite(site));
    }

    /// Asks the Posts monitor to turn one of a Posts site's command logs on or off.
    fn set_post_log(&mut self, site_id: SiteId, target: LogTarget, kind: LogKind, on: bool) {
        let stderr = kind == LogKind::Stderr;
        self.client.send(PolicyCommand::Posts(PostsCommand::SetLog { site_id, target, stderr, on }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(lines: &[&str], restart: bool) -> logtail::Chunk {
        logtail::Chunk { lines: lines.iter().map(|l| l.to_string()).collect(), offset: 0, restart }
    }

    #[test]
    fn following_appends_new_lines() {
        let mut s = LogsState::new();
        s.apply(chunk(&["a", "b"], true));
        s.apply(chunk(&["c"], false));
        assert_eq!(s.content.text(), "a\nb\nc");
    }

    #[test]
    fn paused_lines_are_held_until_following_resumes() {
        let mut s = LogsState::new();
        s.apply(chunk(&["a"], true));
        s.act(Action::SelectAll);
        assert!(!s.follow);
        s.apply(chunk(&["b", "c"], false));
        assert_eq!(s.content.text(), "a");
        assert_eq!(s.pending.len(), 2);
        s.set_follow(true);
        assert_eq!(s.content.text(), "a\nb\nc");
        assert!(s.pending.is_empty());
    }

    #[test]
    fn restart_replaces_the_view() {
        let mut s = LogsState::new();
        s.apply(chunk(&["a", "b"], true));
        s.apply(chunk(&["x"], true));
        assert_eq!(s.content.text(), "x");
    }

    #[test]
    fn edits_are_ignored() {
        let mut s = LogsState::new();
        s.apply(chunk(&["a"], true));
        s.act(Action::Edit(Edit::Insert('z')));
        assert_eq!(s.content.text(), "a");
    }

    #[test]
    fn the_view_is_cut_back_when_too_long() {
        let mut s = LogsState::new();
        s.apply(chunk(&["first"], true));
        let many: Vec<String> = (0..VIEW_MAX).map(|i| format!("l{i}")).collect();
        s.apply(logtail::Chunk { lines: many, offset: 0, restart: false });
        let text = s.content.text();
        assert_eq!(text.lines().count(), VIEW_KEEP);
        assert!(text.ends_with(&format!("l{}", VIEW_MAX - 1)));
    }
}
