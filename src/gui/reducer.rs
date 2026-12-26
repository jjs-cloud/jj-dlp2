//! Applies each `Msg` to the application state.

use super::*;

impl App {
    pub(super) fn update(&mut self, msg: Msg) -> Task<Msg> {
        let label = update_label(&msg);
        let _t = crate::perf::timer(label, 30);
        let _p = crate::perf::update_phase(label);
        crate::perf::count("gui.update");
        self.update_inner(msg)
    }

    /// A one-line summary of what the window shows, for stall reports in perf.log.
    pub(super) fn perf_context(&self) -> String {
        format!(
            "tab={:?}/{:?} posts={} shown={} files_rows={} procs={} log_lines={} streamers={} size={}x{} minimized={}",
            self.tab,
            self.log_panel.tab,
            self.posts.posts.len(),
            self.posts.shown,
            self.files.rows.len(),
            self.processes.len(),
            self.log.len(),
            self.settings.streamers.len(),
            self.display_prefs.win_w as u32,
            self.display_prefs.win_h as u32,
            self.minimized
        )
    }

    pub(super) fn update_inner(&mut self, msg: Msg) -> Task<Msg> {
        if matches!(msg, Msg::PickSettingsSite(_)) {
            self.confirm_remove_site = None;
        }
        match msg {
            Msg::PolicyBatch(events) => {
                for _ in &events {
                    crate::perf::count("gui.policy_events");
                }
                for ev in events {
                    if matches!(ev, PolicyEvent::Update(UpdateEvent::Restarting)) {
                        return iced::exit();
                    }
                    self.on_event(ev);
                }
            }
            Msg::Anim(_) => {
                self.phase = (self.phase + 0.08) % 1.0;
                if let Some(task) = self.try_jump() {
                    return task;
                }
            }
            Msg::Tick(_) => {
                crate::perf::heartbeat();
                crate::engine::rates::tick();
                if crate::perf::enabled() {
                    crate::perf::set_context(self.perf_context());
                }
                self.now = now_secs();
                if !self.animating() {
                    self.phase = 0.25;
                }
                if let Some(task) = self.try_jump() {
                    return task;
                }
                let posts = self.disks_tick();
                if self.tab == Tab::Files {
                    return Task::batch([posts, self.files_tick()]);
                }
                if self.tab == Tab::Log && self.log_panel.tab == LogTab::Output {
                    return Task::batch([posts, self.logs_tick()]);
                }
                return posts;
            }
            Msg::SetTab(t) => {
                // Collapse all processes when leaving the Processes tab.
                if self.tab == Tab::Processes && t != Tab::Processes {
                    self.expanded_procs.clear();
                }
                if self.tab == Tab::Posts && t != Tab::Posts {
                    self.posts_mark_opened_viewed();
                    self.posts.reset_filters();
                }
                self.tab = t;
                self.streamer_settings = None;
                self.priority_menu = None;
                if t == Tab::Livestreams {
                    self.schedule_picker = None;
                    return iced::widget::operation::scroll_to(
                        livestreams_scroll_id(),
                        iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: 0.0 },
                    );
                }
                if t == Tab::Files {
                    self.files.on_enter();
                }
                if t == Tab::Log && self.log_panel.tab == LogTab::Output {
                    return Task::batch([self.logs_tick(), self.logs_restore_scroll()]);
                }
            }
            Msg::Files(m) => return self.files_update(m),
            Msg::Logs(m) => return self.logs_update(m),
            Msg::Posts(m) => return self.posts_update(m),
            Msg::Priority(m) => return self.priority_update(m),
            Msg::Frequency(m) => return self.frequency_update(m),
            Msg::SetSettingsTab(w) => {
                self.settings_tab = w;
                if w == SettingsTab::WebUi {
                    self.web_panel.ip = crate::netinfo::local_ip();
                }
            }
            Msg::SetNotifyTab(w) => self.notify_tab = w,
            Msg::PickNotifySite(id) => self.notify_site = Some(id),
            Msg::PickNotifyPostSite(id) => self.notify_post_site = Some(id),
            Msg::SetDisableNotifications(v) => {
                let n = GlobalNotify { disable_notifications: v, ..self.settings.notifications.clone() };
                self.client.send(PolicyCommand::SetGlobalNotify(n));
            }
            Msg::SetDisableWarnings(v) => {
                let n = GlobalNotify { disable_warnings: v, ..self.settings.notifications.clone() };
                self.client.send(PolicyCommand::SetGlobalNotify(n));
            }
            Msg::SetDelayLive(v) => {
                let d = StartupDelay { live: v, ..self.settings.startup_delay };
                self.client.send(PolicyCommand::SetStartupDelay(d));
            }
            Msg::SetDelayPosts(v) => {
                let d = StartupDelay { posts: v, ..self.settings.startup_delay };
                self.client.send(PolicyCommand::SetStartupDelay(d));
            }
            Msg::GlobalNtfyEdit(v) => self.global_drafts.ntfy = v,
            Msg::GlobalNtfyRandomize => self.global_drafts.ntfy = notify::random_topic(),
            Msg::GlobalNtfyRevert => self.global_drafts.ntfy = self.settings.notifications.ntfy_topic.clone(),
            Msg::GlobalNtfySave => {
                let n = GlobalNotify { ntfy_topic: self.global_drafts.ntfy.trim().to_string(), ..self.settings.notifications.clone() };
                self.client.send(PolicyCommand::SetGlobalNotify(n));
            }
            Msg::SetLogFilter(v) => self.log_panel.filter = v,
            Msg::SetLogTab(w) => {
                self.log_panel.tab = w;
                if w == LogTab::Output {
                    return Task::batch([self.logs_tick(), self.logs_restore_scroll()]);
                }
            }
            Msg::ThemeChosen(k) => {
                self.kind = k;
                prefs::save_theme_name(k.name());
            }
            Msg::AddDrive(mount) => self.add_drive(mount),
            Msg::RemoveDrive(mount) => self.remove_drive(&mount),
            Msg::MoveDrive(mount, delta) => self.move_drive(&mount, delta),
            Msg::DiskShowPercent(on) => self.set_disk_limits(disks::Limits { show_percent: on, ..self.disk_panel.limits }),
            Msg::DiskShowFree(on) => self.set_disk_limits(disks::Limits { show_free: on, ..self.disk_panel.limits }),
            Msg::DiskLowGb(v) => self.edit_low_gb(v),
            Msg::DiskLowPercent(v) => self.edit_low_percent(v),
            Msg::DisksRefreshed(snap) => self.on_disks(snap),
            Msg::OpenConfigDir => self.client.send(PolicyCommand::OpenConfigDir),
            Msg::OpenRecording(id) => self.client.send(PolicyCommand::OpenRecording(id)),
            Msg::HoverUrl(id) => self.hovered_url = id,
            Msg::OpenUrl(url) => {
                if url.starts_with("http://") || url.starts_with("https://") {
                    if let Err(e) = open::that_detached(&url) {
                        self.note(format!("could not open {url}: {e}"));
                    }
                }
            }
            Msg::NewStreamerUsername(v) => self.new_streamer = v,
            Msg::PickStreamerSite(target) => self.add_site = Some(target),
            Msg::AddStreamer => {
                if let Some(choice) = self.add_choice() {
                    let username = std::mem::take(&mut self.new_streamer);
                    let name = String::new();
                    if username.trim().is_empty() {
                        self.new_streamer = username;
                    } else {
                        self.add_site = Some(choice.target);
                        self.setup_dismissed = false;
                        self.client.send(match choice.target {
                            SiteTarget::Site(site_id) => PolicyCommand::AddStreamer { site_id, name, username },
                            SiteTarget::Template(preset) => PolicyCommand::AddStreamerToPreset { preset, name, username },
                        });
                    }
                }
                return iced::widget::operation::focus(username_input_id());
            }
            Msg::RemoveStreamer(id) => self.client.send(PolicyCommand::RemoveStreamer(id)),
            Msg::ToggleStreamer(id, enabled) => self.client.send(PolicyCommand::SetStreamerEnabled { id, enabled }),
            Msg::SkipStream(id) => self.client.send(PolicyCommand::SkipStream(id)),
            Msg::StreamerSettings(id) => {
                self.schedule_picker = None;
                self.streamer_settings = id;
            }
            Msg::PriorityMenu(id) => self.priority_menu = id,
            Msg::SetStreamerPriority(id, priority) => self.set_streamer_priority(id, priority),
            Msg::StreamerEdit(id, field) => self.edit_streamer(id, field),
            Msg::OpenSchedulePicker(id, target) => self.schedule_picker = Some((id, target)),
            Msg::CloseSchedulePicker => self.schedule_picker = None,
            Msg::SchedulePicked(id, field) => {
                self.schedule_picker = None;
                self.edit_streamer(id, field);
            }
            Msg::SaveStreamer(id) => self.save_streamer(id),
            Msg::RevertStreamer(id) => {
                if let Some(st) = self.settings.streamers.iter().find(|s| s.id == id) {
                    self.streamer_drafts.insert(id, StreamerDraft::from_streamer(st));
                }
            }
            Msg::DefaultsStreamer(id) => {
                let name = self.streamer_drafts.get(&id).map(|d| d.name.clone()).unwrap_or_default();
                self.streamer_drafts.insert(id, StreamerDraft { name, ..StreamerDraft::from_options(&StreamerOptions::default()) });
            }
            Msg::PickSettingsSite(target) => match target {
                SiteSel::New => {
                    self.drafts.entry(NEW_SITE_ID).or_insert_with(|| SiteDraft::from_defaults("", Preset::Blank));
                    self.settings_site = Some(SiteSel::New);
                }
                SiteSel::Site(id) => self.settings_site = Some(SiteSel::Site(id)),
                SiteSel::Template(preset) => {
                    let site = new_site(preset);
                    // Named presets are added once.
                    if let Some(found) = self.settings.sites.iter().find(|s| s.name.eq_ignore_ascii_case(&site.name)) {
                        self.settings_site = Some(SiteSel::Site(found.id));
                    } else {
                        self.settings_site = Some(SiteSel::Template(preset));
                        self.pending_jump = Some(site.name.clone());
                        self.client.send(PolicyCommand::AddSite(site));
                    }
                }
            },
            Msg::AskRemoveSite(id) => self.confirm_remove_site = id,
            Msg::RemoveSite(id) => {
                self.confirm_remove_site = None;
                self.settings_site = None;
                if self.add_site == Some(SiteTarget::Site(id)) {
                    self.add_site = None;
                }
                self.client.send(PolicyCommand::RemoveSite(id));
            }
            Msg::SwapSites(a, b) => self.client.send(PolicyCommand::SwapSites(a, b)),
            Msg::DiscardSite => {
                self.drafts.remove(&NEW_SITE_ID);
                self.settings_site = None;
            }
            Msg::BrowseSiteOutput(id) => {
                let global = &self.settings.default_output_dir;
                let start = std::path::PathBuf::from(self.drafts.get(&id).map_or(global.trim(), |d| crate::layout::base_dir(&d.output, global)));
                return Task::perform(
                    async move {
                        let mut dlg = rfd::AsyncFileDialog::new().set_title("Output folder");
                        if start.is_dir() {
                            dlg = dlg.set_directory(start);
                        }
                        dlg.pick_folder().await.map(|h| h.path().to_path_buf())
                    },
                    move |p| Msg::SiteOutputChosen(id, p),
                );
            }
            Msg::SiteOutputChosen(id, Some(dir)) => {
                if let Some(d) = self.drafts.get_mut(&id) {
                    d.output = dir.to_string_lossy().into_owned();
                }
            }
            Msg::SiteOutputChosen(_, None) => {}
            Msg::OpenSiteOutput(id) => {
                let global = &self.settings.default_output_dir;
                let dir = std::path::PathBuf::from(self.drafts.get(&id).map_or(global.trim(), |d| crate::layout::base_dir(&d.output, global)));
                let _ = std::fs::create_dir_all(&dir);
                crate::filemgr::ops::open_detached(dir);
            }
            Msg::Draft(id, field) => {
                if let Some(d) = self.drafts.get_mut(&id) {
                    match field {
                        DraftField::Name(v) => d.name = v,
                        DraftField::Exe(v) => d.exe = v,
                        DraftField::CheckEvery(p, v) => d.check_every[p.rank()] = v,
                        DraftField::NewPriority(v) => d.new_priority = v,
                        DraftField::CheckEveryLive(v) => d.check_every_live = v,
                        DraftField::EndAfter(v) => d.end_after = v,
                        DraftField::WarningClear(v) => d.warning_clear = v,
                        DraftField::RestartThreshold(v) => d.restart_threshold = v,
                        DraftField::ForwardOutput(v) => d.forward_output = v,
                        DraftField::InterruptPatterns(v) => d.interrupt_patterns = v,
                        DraftField::ErrorPatterns(v) => d.error_patterns = v,
                        DraftField::WarnInterrupts(v) => d.warn_interrupts = v,
                        DraftField::WarnErrors(v) => d.warn_errors = v,
                        DraftField::FileExistsGrace(v) => d.file_exists_grace = v,
                        DraftField::GrowthGrace(v) => d.growth_grace = v,
                        DraftField::StallWindow(v) => d.stall_window = v,
                        DraftField::FileCheckInterval(v) => d.file_check_interval = v,
                        DraftField::Checker(v) => d.checker = v,
                        DraftField::Recorder(v) => d.recorder = v,
                        DraftField::StreamChecker(v) => {
                            d.stream_checker = v;
                            if v == StreamChecker::YtDlp {
                                d.gallery_exe.clear();
                                d.gallery_args.clear();
                            }
                        }
                        DraftField::GalleryExe(v) => d.gallery_exe = v,
                        DraftField::GalleryArgs(v) => d.gallery_args = v,
                        DraftField::VideoPlayer(v) => d.video_player = v,
                        DraftField::ImagePlayer(v) => d.image_player = v,
                        DraftField::UrlTemplate(v) => d.url_template = v,
                        DraftField::Output(v) => d.output = v,
                        DraftField::Paused(v) => d.paused = v,
                        DraftField::FolderLayout(v) => d.folder_layout = v,
                        DraftField::Color(v) => d.color = v,
                        DraftField::UseThemeColor(v) => d.use_theme_color = v,
                        DraftField::PickColor(v) => {
                            d.color = v;
                            d.use_theme_color = false;
                        }
                        DraftField::Notify(v) => d.notify = v,
                        DraftField::NotifyDesktop(v) => d.notify_desktop = v,
                        DraftField::NotifyNtfy(v) => d.notify_ntfy = v,
                        DraftField::NtfyTopic(v) => d.ntfy_topic = v,
                        DraftField::NotifyCooldown(v) => d.notify_cooldown = v,
                        DraftField::NotifyTimeout(v) => d.notify_timeout = v,
                        DraftField::NotifyConfirmed(v) => d.notify_confirmed = v,
                        DraftField::NotifyStalled(v) => d.notify_stalled = v,
                        DraftField::NotifyRestarted(v) => d.notify_restarted = v,
                        DraftField::NotifyOnLaunch(v) => d.notify_on_launch = v,
                        DraftField::NotifyLive(v) => d.notify_live = v,
                        DraftField::WarningsEnabled(v) => d.warnings_enabled = v,
                        DraftField::FlashStalled(v) => d.flash_stalled = v,
                        DraftField::FlashRestarts(v) => d.flash_restarts = v,
                        DraftField::FlashInterrupts(v) => d.flash_interrupts = v,
                        DraftField::FlashErrors(v) => d.flash_errors = v,
                        DraftField::NotifyInterrupts(v) => d.notify_interrupts = v,
                        DraftField::NotifyErrors(v) => d.notify_errors = v,
                        DraftField::WarnStalled(v) => d.warn_stalled = v,
                        DraftField::WarnRestarts(v) => d.warn_restarts = v,
                        DraftField::SplitEnabled(v) => {
                            d.split_enabled = v;
                            if !v {
                                d.split_minutes.clear();
                            }
                        }
                        DraftField::SplitMinutes(v) => {
                            if !v.trim().is_empty() {
                                d.split_enabled = true;
                            }
                            d.split_minutes = v;
                        }
                        DraftField::AutoSuffix(v) => d.auto_suffix = v,
                        DraftField::UpgradeQuality(v) => d.upgrade_quality = v,
                        DraftField::RestartStalled(v) => d.restart_stalled = v,
                        DraftField::QuickCheck(v) => d.quick_check = v,
                        DraftField::QuickCheckSecs(v) => d.quick_check_secs = v,
                    }
                }
            }
            Msg::SaveSite(id) => {
                let topic = self.settings.notifications.ntfy_topic.as_str();
                let parsing_off = self.parsing_overridden();
                if let Some(site) = self.drafts.get(&id).and_then(|d| d.to_new_site(topic, parsing_off)) {
                    if id == NEW_SITE_ID {
                        self.drafts.remove(&NEW_SITE_ID);
                        self.pending_jump = Some(site.name.clone());
                        self.client.send(PolicyCommand::AddSite(site));
                    } else {
                        self.client.send(PolicyCommand::UpdateSite(site.into_site(id)));
                    }
                }
            }
            Msg::RevertSite(id) => {
                if let Some(site) = self.settings.sites.iter().find(|s| s.id == id) {
                    self.drafts.insert(id, SiteDraft::from_site(site));
                }
            }
            Msg::TestNotify(id) => {
                if let Some(d) = self.drafts.get(&id) {
                    let topic = self.settings.notifications.ntfy_topic.as_str();
                    let targets = d.test_targets(topic);
                    if d.ntfy_ok(topic) && !targets.is_empty() {
                        let site_name = if d.name.trim().is_empty() { "Site".to_string() } else { d.name.trim().to_string() };
                        let folder = PathBuf::from(crate::layout::base_dir(&d.output, &self.settings.default_output_dir));
                        self.client.send(PolicyCommand::TestNotification { site_name, targets, folder });
                    }
                }
            }
            Msg::DefaultsNotify(id) => {
                if let Some(d) = self.drafts.get_mut(&id) {
                    let defaults = SiteDraft::from_defaults(&d.name, preset_for_name(&d.name));
                    d.copy_notify_from(&defaults);
                }
            }
            Msg::DefaultsSite(id) => {
                if let Some(site) = self.settings.sites.iter().find(|s| s.id == id) {
                    let draft = SiteDraft::from_defaults(&site.name, preset_for_name(&site.name));
                    self.drafts.insert(id, draft);
                }
            }
            Msg::GlobalOutEdit(v) => self.global_drafts.out = v,
            Msg::GlobalVideoPlayerEdit(v) => self.global_drafts.video_player = v,
            Msg::GlobalImagePlayerEdit(v) => self.global_drafts.image_player = v,
            Msg::GlobalPlayersSave => {
                let players = Players { video: self.global_drafts.video_player.trim().to_string(), image: self.global_drafts.image_player.trim().to_string() };
                self.client.send(PolicyCommand::SetGlobalPlayers(players));
            }
            Msg::GlobalOutSave => self.client.send(PolicyCommand::SetGlobalOutputDir(self.global_drafts.out.trim().to_string())),
            Msg::BrowseGlobalOut => {
                let start = PathBuf::from(self.global_out_dir());
                return Task::perform(
                    async move {
                        let mut dlg = rfd::AsyncFileDialog::new().set_title("Global output folder");
                        if start.is_dir() {
                            dlg = dlg.set_directory(start);
                        }
                        dlg.pick_folder().await.map(|h| h.path().to_path_buf())
                    },
                    Msg::GlobalOutChosen,
                );
            }
            Msg::GlobalOutChosen(Some(dir)) => self.global_drafts.out = dir.to_string_lossy().into_owned(),
            Msg::GlobalOutChosen(None) => {}
            Msg::OpenGlobalOut => {
                let dir = PathBuf::from(self.global_out_dir());
                let _ = std::fs::create_dir_all(&dir);
                crate::filemgr::ops::open_detached(dir);
            }
            Msg::Recheck => self.client.send(PolicyCommand::Recheck),
            Msg::OpenSetup => self.setup_dismissed = false,
            Msg::CloseSetup => self.setup_dismissed = true,
            Msg::ClearWarnings => self.client.send(PolicyCommand::ClearWarnings),
            Msg::DismissWarning(id, chip) => self.client.send(PolicyCommand::DismissWarning(id, chip)),
            Msg::CopyText(text) => return iced::clipboard::write(text),
            Msg::WebToggle(on) => self.send_web_config(on),
            Msg::WebPortEdit(v) => self.web_panel.port = v.chars().filter(char::is_ascii_digit).take(5).collect(),
            Msg::WebUserEdit(v) => self.web_panel.user = v,
            Msg::WebPassEdit(v) => self.web_panel.pass = v,
            Msg::WebApply => self.send_web_config(self.settings.web.enabled),
            Msg::SetSortItem(item) => {
                match item {
                    prefs::SortItem::LiveFirst(_) => self.live_first = !self.live_first,
                    prefs::SortItem::GroupBySite(_) => self.group_by_site = !self.group_by_site,
                    prefs::SortItem::Key(k) => self.sort_key = k,
                    prefs::SortItem::Divider => return Task::none(),
                }
                prefs::save_sort(self.live_first, self.group_by_site, self.sort_key, self.sort_asc);
            }
            Msg::ToggleSortDir => {
                self.sort_asc = !self.sort_asc;
                prefs::save_sort(self.live_first, self.group_by_site, self.sort_key, self.sort_asc);
            }
            Msg::SetCompact(on) => {
                self.compact = on;
                prefs::save_compact(on);
            }
            Msg::SetRowMin(v) => {
                self.appearance.row_min = v.round().clamp(prefs::ROW_MIN_LIMIT, prefs::ROW_MAX_LIMIT);
                self.appearance.row_max = self.appearance.row_max.max(self.appearance.row_min);
            }
            Msg::SetRowMax(v) => {
                self.appearance.row_max = v.round().clamp(prefs::ROW_MIN_LIMIT, prefs::ROW_MAX_LIMIT);
                self.appearance.row_min = self.appearance.row_min.min(self.appearance.row_max);
            }
            Msg::SaveRowRange => prefs::save_row_range(self.appearance.row_min, self.appearance.row_max),
            Msg::SetCompactColWidth(v) => {
                self.appearance.compact_col_w = ((v / 10.0).round() * 10.0).clamp(prefs::COL_W_MIN_LIMIT, prefs::COL_W_MAX_LIMIT);
            }
            Msg::SaveCompactColWidth => prefs::save_compact_col_width(self.appearance.compact_col_w),
            Msg::SetFullColWidth(v) => {
                self.appearance.full_col_w = ((v / 10.0).round() * 10.0).clamp(prefs::COL_W_MIN_LIMIT, prefs::COL_W_MAX_LIMIT);
            }
            Msg::SaveFullColWidth => prefs::save_full_col_width(self.appearance.full_col_w),
            Msg::ResetFullView => {
                self.appearance.full_col_w = prefs::FULL_COL_W_DEFAULT;
                prefs::save_full_col_width(self.appearance.full_col_w);
            }
            Msg::SetUiScaleAuto(on) => {
                let old = self.scale_factor();
                self.appearance.ui_scale_auto = on;
                prefs::save_ui_scale_auto(on);
                self.rescale(old);
            }
            Msg::SetUiScale(v) => {
                self.appearance.ui_scale_draft = ((v * 20.0).round() / 20.0).clamp(prefs::UI_SCALE_MIN, prefs::UI_SCALE_MAX);
            }
            Msg::ApplyUiScale => {
                let old = self.scale_factor();
                self.appearance.ui_scale = self.appearance.ui_scale_draft;
                prefs::save_ui_scale(self.appearance.ui_scale);
                self.rescale(old);
            }
            Msg::ResetUiScale => {
                let old = self.scale_factor();
                self.appearance.ui_scale_auto = true;
                self.appearance.ui_scale = prefs::UI_SCALE_DEFAULT;
                self.appearance.ui_scale_draft = prefs::UI_SCALE_DEFAULT;
                prefs::save_ui_scale_auto(true);
                prefs::save_ui_scale(self.appearance.ui_scale);
                self.rescale(old);
            }
            Msg::SetNameClip(v) => {
                self.name_clip = v.round().clamp(prefs::NAME_CLIP_MIN_LIMIT, prefs::NAME_CLIP_MAX_LIMIT);
            }
            Msg::SaveNameClip => prefs::save_name_clip(self.name_clip),
            Msg::SetLogLines(v) => {
                self.log_panel.lines = ((v / 100.0).round() * 100.0).clamp(prefs::LOG_LINES_MIN_LIMIT, prefs::LOG_LINES_MAX_LIMIT);
            }
            Msg::SaveLogLines => {
                prefs::save_log_lines(self.log_panel.lines);
                self.log.truncate(self.log_panel.lines as usize);
            }
            Msg::SetLogWords(which, v) => {
                match which {
                    logcolor::WordList::Error => self.log_panel.words.error = v,
                    logcolor::WordList::Warn => self.log_panel.words.warn = v,
                    logcolor::WordList::Good => self.log_panel.words.good = v,
                    logcolor::WordList::ErrorNot => self.log_panel.words.error_not = v,
                    logcolor::WordList::WarnNot => self.log_panel.words.warn_not = v,
                    logcolor::WordList::GoodNot => self.log_panel.words.good_not = v,
                }
                self.log_panel.matcher = logcolor::Matcher::new(&self.log_panel.words);
                prefs::save_log_words(&self.log_panel.words);
            }
            Msg::ResetLogWords => {
                self.log_panel.words = prefs::LogWords::default();
                self.log_panel.matcher = logcolor::Matcher::new(&self.log_panel.words);
                prefs::save_log_words(&self.log_panel.words);
            }
            Msg::SetRememberSize(on) => {
                self.display_prefs.remember_size = on;
                prefs::save_remember_size(on);
                if on {
                    prefs::save_window_size(self.display_prefs.win_w, self.display_prefs.win_h);
                }
            }
            Msg::SetOutlineStreamers(on) => {
                self.appearance.outline_streamers = on;
                prefs::save_outline_streamers(on);
            }
            Msg::SetOutlinePosts(on) => {
                self.appearance.outline_posts = on;
                prefs::save_outline_posts(on);
            }
            Msg::SetVsync(on) => {
                self.display_prefs.vsync = on;
                prefs::save_vsync(on);
            }
            Msg::SetAntialiasing(on) => {
                self.display_prefs.antialiasing = on;
                prefs::save_antialiasing(on);
            }
            Msg::SetAnimations(on) => {
                self.display_prefs.animations = on;
                prefs::save_animations(on);
            }
            Msg::ResetWindowSize => {
                let (w, h) = (prefs::WIN_DEFAULT_W, prefs::WIN_DEFAULT_H);
                self.display_prefs.win_w = w;
                self.display_prefs.win_h = h;
                *LAST_SIZE.lock().unwrap() = Some((w, h));
                if self.display_prefs.remember_size {
                    prefs::save_window_size(w, h);
                }
                return window::latest().and_then(move |id| window::resize(id, Size::new(w, h)));
            }
            Msg::ResetRowRange => {
                self.appearance.row_min = prefs::ROW_MIN_DEFAULT;
                self.appearance.row_max = prefs::ROW_MAX_DEFAULT;
                self.appearance.compact_col_w = prefs::COMPACT_COL_W_DEFAULT;
                self.name_clip = prefs::NAME_CLIP_DEFAULT;
                prefs::save_row_range(self.appearance.row_min, self.appearance.row_max);
                prefs::save_compact_col_width(self.appearance.compact_col_w);
                prefs::save_name_clip(self.name_clip);
            }
            Msg::FitWindow(id, monitor, pos, tries) => {
                let Some(monitor) = monitor else {
                    if tries >= FIT_MAX_TRIES {
                        return Task::none();
                    }
                    let wait = tokio::time::sleep(Duration::from_millis(250));
                    return Task::perform(wait, move |_| Msg::FitRetry(id, tries + 1));
                };
                let scale = self.scale_factor();
                let mon = Size::new(monitor.width * scale, monitor.height * scale);
                let center = pos.map(|p| Point::new(p.x + self.display_prefs.win_w * scale / 2.0, p.y + self.display_prefs.win_h * scale / 2.0));
                let target = prefs::auto_scale(mon.width, mon.height);
                if target != self.appearance.auto_scale {
                    self.appearance.auto_scale = target;
                    prefs::save_auto_scale(target);
                    if self.appearance.ui_scale_auto {
                        let wait = tokio::time::sleep(Duration::from_millis(150));
                        return Task::perform(wait, move |_| Msg::ApplyFit(id, mon, center));
                    }
                }
                return self.fit_window(id, mon, center, false);
            }
            Msg::FitRetry(id, tries) => return App::fit_query(id, tries),
            Msg::ApplyFit(id, mon, center) => return self.fit_window(id, mon, center, true),
            Msg::Resized(size) => {
                self.minimized = size.width < 1.0 || size.height < 1.0;
                if self.minimized {
                    return Task::none();
                }
                self.display_prefs.win_w = size.width;
                self.display_prefs.win_h = size.height;
                *LAST_SIZE.lock().unwrap() = Some((size.width, size.height));
            }
            Msg::SetWrapOutput(on) => {
                self.wrap_output = on;
                prefs::save_wrap_output(on);
            }
            Msg::CopyOutput(id) => {
                if let Some(log) = self.output.get(&id) {
                    return iced::clipboard::write(log.text.clone());
                }
            }
            Msg::ToggleProc(id) => {
                if !self.expanded_procs.remove(&id) {
                    self.expanded_procs.insert(id);
                }
            }
            Msg::UpdateClicked => {
                if self.updates.info.is_some() {
                    self.updates.error = None;
                    self.updates.stage = UpdateStage::Confirm;
                }
            }
            Msg::UpdateCancel => self.updates.stage = UpdateStage::Idle,
            Msg::UpdateConfirm => {
                if self.updates.info.is_some() {
                    self.updates.stage = UpdateStage::Installing;
                    self.client.send(PolicyCommand::InstallUpdate);
                }
            }
            Msg::CheckUpdateNow => self.client.send(PolicyCommand::CheckForUpdate),
            Msg::ShowChangelog => self.updates.changelog_open = true,
            Msg::CloseChangelog => {
                self.updates.changelog_open = false;
                crate::changelog::mark_seen();
            }
            Msg::SetUpdateChecks(on) => {
                self.updates.config.enabled = on;
                self.client.send(PolicyCommand::SetUpdateConfig(self.updates.config));
            }
            Msg::SetIncludeRc(on) => {
                self.updates.config.include_rc = on;
                self.client.send(PolicyCommand::SetUpdateConfig(self.updates.config));
            }
            Msg::SetLiveSiteOff(key, off) => self.client.send(PolicyCommand::SetLiveSiteOff { key, off }),
            Msg::SetPostsSiteOff(key, off) => self.client.send(PolicyCommand::SetPostsSiteOff { key, off }),
            Msg::StartFresh => {
                if crate::settings::load_problem().is_some() || crate::posts::load_problem().is_some() {
                    self.client.send(PolicyCommand::DiscardBrokenConfig);
                }
            }
        }
        Task::none()
    }
}

/// Perf label naming the kind of message being handled.
fn update_label(msg: &Msg) -> &'static str {
    match msg {
        Msg::PolicyBatch(_) => "gui.update[policy]",
        Msg::Tick(_) => "gui.update[tick]",
        Msg::Anim(_) => "gui.update[anim]",
        Msg::Files(_) => "gui.update[files]",
        Msg::Logs(_) => "gui.update[logs]",
        Msg::Posts(_) => "gui.update[posts]",
        Msg::Priority(_) => "gui.update[priority]",
        Msg::Frequency(_) => "gui.update[frequency]",
        _ => "gui.update[other]",
    }
}
