//! Choosing, editing, saving and removing Livestreams sites.

use super::*;

/// Choosing, editing, saving and removing Livestreams sites.
#[derive(Debug, Clone)]
pub enum SiteMsg {
    PickSettingsSite(SiteSel),
    DiscardSite,
    /// Starts or cancels the remove-site confirmation.
    AskRemoveSite(Option<SiteId>),
    RemoveSite(SiteId),
    SwapSites(SiteId, SiteId),
    BrowseSiteOutput(SiteId),
    SiteOutputChosen(SiteId, Option<std::path::PathBuf>),
    OpenSiteOutput(SiteId),
    Draft(SiteId, DraftField),
    SaveSite(SiteId),
    RevertSite(SiteId),
    DefaultsSite(SiteId),
    DefaultsNotify(SiteId),
    TestNotify(SiteId),
}

impl App {
    pub(super) fn site_update(&mut self, msg: SiteMsg) -> Task<Msg> {
        if matches!(msg, SiteMsg::PickSettingsSite(_)) {
            self.confirm_remove_site = None;
        }
        match msg {
            SiteMsg::PickSettingsSite(target) => match target {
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
            SiteMsg::AskRemoveSite(id) => self.confirm_remove_site = id,
            SiteMsg::RemoveSite(id) => {
                self.confirm_remove_site = None;
                self.settings_site = None;
                if self.add_site == Some(SiteTarget::Site(id)) {
                    self.add_site = None;
                }
                self.client.send(PolicyCommand::RemoveSite(id));
            }
            SiteMsg::SwapSites(a, b) => self.client.send(PolicyCommand::SwapSites(a, b)),
            SiteMsg::DiscardSite => {
                self.drafts.remove(&NEW_SITE_ID);
                self.settings_site = None;
            }
            SiteMsg::BrowseSiteOutput(id) => {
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
                    move |p| Msg::Site(SiteMsg::SiteOutputChosen(id, p)),
                );
            }
            SiteMsg::SiteOutputChosen(id, Some(dir)) => {
                if let Some(d) = self.drafts.get_mut(&id) {
                    d.output = dir.to_string_lossy().into_owned();
                }
            }
            SiteMsg::SiteOutputChosen(_, None) => {}
            SiteMsg::OpenSiteOutput(id) => {
                let global = &self.settings.default_output_dir;
                let dir = std::path::PathBuf::from(self.drafts.get(&id).map_or(global.trim(), |d| crate::layout::base_dir(&d.output, global)));
                let _ = std::fs::create_dir_all(&dir);
                crate::filemgr::ops::open_detached(dir);
            }
            SiteMsg::Draft(id, field) => {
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
            SiteMsg::SaveSite(id) => {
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
            SiteMsg::RevertSite(id) => {
                if let Some(site) = self.settings.sites.iter().find(|s| s.id == id) {
                    self.drafts.insert(id, SiteDraft::from_site(site));
                }
            }
            SiteMsg::TestNotify(id) => {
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
            SiteMsg::DefaultsNotify(id) => {
                if let Some(d) = self.drafts.get_mut(&id) {
                    let defaults = SiteDraft::from_defaults(&d.name, preset_for_name(&d.name));
                    d.copy_notify_from(&defaults);
                }
            }
            SiteMsg::DefaultsSite(id) => {
                if let Some(site) = self.settings.sites.iter().find(|s| s.id == id) {
                    let draft = SiteDraft::from_defaults(&site.name, preset_for_name(&site.name));
                    self.drafts.insert(id, draft);
                }
            }
        }
        Task::none()
    }
}
