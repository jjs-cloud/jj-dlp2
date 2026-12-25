//! Numbered parts of a recording: splits, restarts and renaming the first part.

use super::*;

impl Policy {
    /// The recorder arguments for a streamer's `part`, including its subfolders and the sidecar options.
    pub(super) fn override_args(&self, streamer: &Streamer, site: &Site, part: u32) -> Option<String> {
        let layout = streamer.options.folder_layout.unwrap_or(site.folder_layout);
        let dirs = layout::dirs(layout, &site.name, &streamer.name);
        outpath::recorder_override(streamer.options.recorder_or_site(site), &dirs, &outpath::sidecar_path(streamer.id), part)
    }

    /// Gives the engine each active streamer's part 1 recorder arguments, skipping disabled sites.
    pub(super) fn sync_overrides(&mut self) {
        outpath::ensure_sidecar_dir();
        self.parts.override_part.clear();
        for streamer in &self.settings.streamers {
            let Some(site) = self.settings.sites.iter().find(|s| s.id == streamer.site_id) else { continue };
            if site.is_disabled() {
                continue;
            }
            let args = self.override_args(streamer, site, 1);
            self.engine.send(Command::SetRecorderOverride { streamer_id: streamer.id, args });
        }
    }

    /// Sends the streamer's recorder arguments for `part` unless the engine already has them.
    pub(super) fn send_part_override(&mut self, id: StreamerId, part: u32) {
        if self.parts.override_part.get(&id).copied().unwrap_or(1) == part {
            return;
        }
        let Some(streamer) = self.settings.streamers.iter().find(|s| s.id == id) else { return };
        let Some(site) = self.settings.sites.iter().find(|s| s.id == streamer.site_id) else { return };
        if site.is_disabled() {
            return;
        }
        let args = self.override_args(streamer, site, part);
        self.engine.send(Command::SetRecorderOverride { streamer_id: id, args });
        self.parts.override_part.insert(id, part);
    }

    /// Before a recorder starts: moves a restarted recording on to its next part and queues part 1's rename.
    pub(super) fn prepare_part(&mut self, id: StreamerId) {
        let Some(streamer) = self.settings.streamers.iter().find(|s| s.id == id) else { return };
        let Some(site) = self.settings.sites.iter().find(|s| s.id == streamer.site_id) else { return };
        let Some(span) = self.live.span_start(id) else { return };
        if !self.parts.pending.insert(id) {
            if let Some(rec) = self.live.part(id).map(|r| r.part) {
                self.send_part_override(id, rec);
            }
            return;
        }
        let opts = &streamer.options;
        let continuing =
            opts.effective_auto_suffix(site) || opts.effective_split_minutes(site).is_some() || opts.intro_split_minutes().is_some();
        let part = match self.live.part(id).cloned() {
            None => {
                self.live.set_part(id, PartRecord { span, part: 1, file: None, unused: false, pending_one: None });
                1
            }
            Some(rec) if rec.unused => {
                self.live.set_part(id, PartRecord { unused: false, ..rec.clone() });
                rec.part
            }
            Some(rec) if continuing => {
                let next = rec.part + 1;
                let pending_one = rec.file.or(rec.pending_one);
                self.live.set_part(id, PartRecord { span, part: next, file: None, unused: false, pending_one });
                next
            }
            Some(rec) => rec.part,
        };
        self.send_part_override(id, part);
        self.flush_live();
    }

    /// Renames the queued part 1 file to `_part1` once the streamer's new part is confirmed growing.
    pub(super) fn commit_part_one(&mut self, streamer_id: StreamerId, recorder: RecorderId) {
        if self.parts.splitter.current(streamer_id) != Some(recorder) {
            return;
        }
        let Some(rec) = self.live.part(streamer_id).cloned() else { return };
        let Some(file) = rec.pending_one.clone() else { return };
        self.rename_part_one(streamer_id, Path::new(&file));
        self.live.set_part(streamer_id, PartRecord { pending_one: None, ..rec });
        self.flush_live();
    }

    /// Flags the streamer's current part as unused when its recorder ended without a file on disk.
    pub(super) fn note_part_unused(&mut self, streamer_id: StreamerId) {
        let Some(rec) = self.live.part(streamer_id).cloned() else { return };
        let dir = self.recording_dir(streamer_id);
        let made = outpath::read_sidecar(streamer_id, &dir).iter().any(|c| c.path.is_file());
        if !made && !rec.unused {
            self.live.set_part(streamer_id, PartRecord { unused: true, ..rec });
            self.flush_live();
        }
    }

    /// Records the streamer and site of a recording's verified file for the Files tab.
    pub(super) fn note_owner(&self, recorder: RecorderId) {
        let Some(streamer_id) = self.recorders.pids.get(&recorder).map(|(sid, _)| *sid) else { return };
        let (Some(path), Some(site)) = (self.files.trusted_path(recorder), self.site_of(streamer_id)) else { return };
        let owner = crate::filemgr::owners::Owner { streamer: self.streamer_name(streamer_id), site: site.name.clone() };
        crate::filemgr::owners::record(path, owner);
    }

    /// Stores the verified path of a streamer's part 1 file so it can be renamed when a second part appears.
    pub(super) fn note_part_one_file(&mut self, recorder: RecorderId) {
        let Some(streamer_id) = self.recorders.pids.get(&recorder).map(|(sid, _)| *sid) else { return };
        if self.parts.splitter.current(streamer_id) != Some(recorder) {
            return;
        }
        let Some(path) = self.files.trusted_path(recorder).map(|p| p.to_string_lossy().into_owned()) else { return };
        let Some(rec) = self.live.part(streamer_id).cloned() else { return };
        if rec.part == 1 && rec.file.as_ref() != Some(&path) {
            self.live.set_part(streamer_id, PartRecord { file: Some(path), ..rec });
            self.flush_live();
        }
    }

    /// Renames a streamer's finished part 1 file to `_part1`.
    pub(super) fn rename_part_one(&self, streamer_id: StreamerId, path: &Path) {
        let Some(target) = partname::suffix_path(path, 1) else { return };
        let name = self.streamer_name(streamer_id);
        let (path, events) = (path.to_path_buf(), self.events.clone());
        let work = move || {
            if !path.is_file() {
                return;
            }
            let line = if target.exists() {
                format!("{name}: not renaming {}: {} already exists", path.display(), target.display())
            } else {
                match std::fs::rename(&path, &target) {
                    Ok(()) => {
                        crate::filemgr::owners::inherit(&path, &target);
                        format!("{name}: renamed {} to {}", path.display(), target.display())
                    }
                    Err(e) => format!("{name}: could not rename {}: {e}", path.display()),
                }
            };
            uilog::append(&line);
            let _ = events.send(PolicyEvent::Log(line));
        };
        if cfg!(test) {
            work();
        } else {
            let _ = std::thread::Builder::new().name("rename".into()).spawn(work);
        }
    }

    /// Starts the next part of any recording whose part length has passed and gives up on splits that never confirmed.
    pub(super) fn split_tick(&mut self) {
        let mut plans = HashMap::new();
        for st in &self.settings.streamers {
            let Some(site) = self.settings.sites.iter().find(|s| s.id == st.site_id) else { continue };
            let Some(rec) = self.live.part(st.id) else { continue };
            let minutes = match st.options.intro_split_minutes() {
                Some(m) => (rec.part == 1).then_some(m),
                None => st.options.effective_split_minutes(site),
            };
            let Some(minutes) = minutes else { continue };
            let Some(span) = self.live.span_start(st.id) else { continue };
            let timeout = segments::verify_timeout(Thresholds::from_site(site).interval);
            plans.insert(st.id, Plan { span, minutes, next_part: rec.part + 1, timeout });
        }
        for step in self.parts.splitter.due(Instant::now(), &plans) {
            self.run_step(step);
        }
    }

    /// Carries out one step of a split.
    pub(super) fn run_step(&mut self, step: Step) {
        match step {
            Step::Start { streamer, part } => {
                self.send_part_override(streamer, part);
                self.log(format!("{}: starting part {part}", self.streamer_name(streamer)));
                self.engine.send(Command::StartSegment { id: streamer });
            }
            Step::Commit { streamer, old, part } => {
                let Some(span) = self.live.span_start(streamer) else { return };
                let first = self.live.part(streamer).and_then(|r| r.file.clone().filter(|_| r.part == 1));
                self.live.set_part(streamer, PartRecord { span, part, file: None, unused: false, pending_one: None });
                self.flush_live();
                self.log(format!("{}: recording part {part}", self.streamer_name(streamer)));
                if self.recorders.pids.contains_key(&old) {
                    self.parts.retiring.insert(old);
                    self.engine.send(Command::StopSegment { id: old });
                    if let Some(file) = first {
                        self.parts.rename_on_exit.insert(old, (streamer, PathBuf::from(file)));
                    }
                } else if let Some(file) = first {
                    self.rename_part_one(streamer, Path::new(&file));
                }
            }
            Step::Abort { streamer, part, stop } => {
                if let Some(id) = stop {
                    self.parts.retiring.insert(id);
                    self.engine.send(Command::StopSegment { id });
                }
                self.log(format!(
                    "{}: part {part} was not confirmed growing; keeping the current recording",
                    self.streamer_name(streamer)
                ));
            }
        }
    }

    /// Opens a recording's file, but only through its verified path.
    pub(super) fn open_recording(&self, id: RecorderId) {
        let Some(path) = self.files.trusted_path(id) else { return };
        if !path.is_file() {
            self.log(format!("recording file not found: {}", path.display()));
            return;
        }
        let site = self.recorders.pids.get(&id).and_then(|(sid, _)| self.site_of(*sid));
        let (site_video, site_image) = site.map_or(("", ""), |s| (s.video_player.as_str(), s.image_player.as_str()));
        let command = player::choose(player::Kind::Video, site_video, site_image, &self.settings.players);
        player::open_file(path, &command);
    }
}
