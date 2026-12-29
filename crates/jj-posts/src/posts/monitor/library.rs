//! What happens to posts already in the library: playing, deleting and ageing out.

use super::*;

impl PostsMonitor {
    /// Removes the matching posts and their thumbnails; returns their ids.
    pub(super) fn take_posts(&mut self, matches: impl Fn(&Post) -> bool) -> Vec<String> {
        for p in self.posts.iter().filter(|p| matches(p)) {
            let _ = std::fs::remove_file(p.thumb_path());
        }
        let ids = self.posts.iter().filter(|p| matches(p)).map(|p| p.id.clone()).collect();
        self.posts.retain(|p| !matches(p));
        ids
    }

    /// Opens the downloaded file, else the stream or the post page, and marks it viewed.
    pub(super) fn play(&mut self, id: &str) {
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
    pub(super) fn open_stream(&mut self, id: &str, url: &str) {
        let Some(post) = self.post(id).cloned() else { return };
        let (site_id, player) = (post.site_id, self.player_command(&post));
        let result = runner::play_stream(&player, url, id).map_err(|e| format!("Could not play the stream: {e}"));
        self.after_open(id, site_id, result);
    }

    /// Dims the post after a successful open, or reports the failure.
    pub(super) fn after_open(&mut self, id: &str, site_id: SiteId, result: Result<(), String>) {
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
    pub(super) fn trash(&mut self, id: &str) -> Result<String, String> {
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
    pub(super) fn sweep(&mut self) {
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
