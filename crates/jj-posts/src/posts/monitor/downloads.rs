//! The download queue, finished downloads and matching saved files to posts.

use super::*;

impl PostsMonitor {
    /// Stops a queued or running download and returns the post to not saved.
    pub(super) fn cancel_download(&mut self, id: &str) {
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
        } else if let Some(site) = site.filter(|_| !replacing) {
            // Waiting to retry: only what was kept for resuming goes, as a finished file may be unlinked there.
            tokio::spawn(runner::discard_kept(site.output_folder(&self.global_dir), id.to_string()));
        }
        self.save_lib();
        self.emit_changed(&[id.to_string()]);
    }

    /// The id of the queued post to download next: requested ones first, then Snapchat snaps oldest first since they expire, then the newest post's files in order.
    /// A site gives one only when nothing of it downloads and its wait is over.
    pub(super) fn next_queued(&self, now: Instant) -> Option<String> {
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

    pub(super) fn start_download(&mut self, id: String) {
        let site = self.post(&id).and_then(|p| self.cfg.site(p.site_id)).cloned();
        let Some(post) = self.post_mut(&id) else { return };
        let Some(site) = site else {
            post.state = PostState::Failed;
            post.attempts = crate::posts::MAX_ATTEMPTS;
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

    pub(super) fn on_downloaded(&mut self, id: &str, out: DownloadOutcome) {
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
    pub(super) fn split_photos(&mut self, id: &str, photos: &[PhotoFile]) -> Vec<String> {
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
    pub(super) fn needs_file(p: &Post) -> bool {
        match p.state {
            PostState::Remote | PostState::Failed => true,
            PostState::Ready => !p.file.as_deref().is_some_and(|f| Path::new(f).is_file()),
            _ => false,
        }
    }

    /// Scans the download folders in the background for files whose names hold the ids of posts that are not saved.
    pub(super) fn sync_files(&self) {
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
    pub(super) fn on_files_synced(&mut self, found: Vec<(String, String)>) {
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
}
