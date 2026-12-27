//! The Livestreams site settings screen: which site is shown, the edits not yet saved and removal.

use super::*;

#[derive(Default)]
pub(super) struct SiteForm {
    pub(super) drafts: HashMap<SiteId, SiteDraft>,
    /// The entry picked in the site dropdown.
    pub(super) settings_site: Option<SiteSel>,
    /// The custom site whose "Remove site" is awaiting confirmation.
    pub(super) confirm_remove_site: Option<SiteId>,
    /// The name of a site just added, to be picked once the policy layer reports it.
    pub(super) pending_jump: Option<String>,
}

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

impl SiteForm {
    /// Handles a message of this screen. `settings` is the settings as stored.
    pub(super) fn update(&mut self, msg: SiteMsg, settings: &Settings) -> Reply {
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
                    if let Some(found) = settings.sites.iter().find(|s| s.name.eq_ignore_ascii_case(&site.name)) {
                        self.settings_site = Some(SiteSel::Site(found.id));
                    } else {
                        self.settings_site = Some(SiteSel::Template(preset));
                        self.pending_jump = Some(site.name.clone());
                        return Reply::send(PolicyCommand::AddSite(site));
                    }
                }
            },
            SiteMsg::AskRemoveSite(id) => self.confirm_remove_site = id,
            SiteMsg::RemoveSite(id) => {
                self.confirm_remove_site = None;
                self.settings_site = None;
                return Reply::send(PolicyCommand::RemoveSite(id));
            }
            SiteMsg::SwapSites(a, b) => return Reply::send(PolicyCommand::SwapSites(a, b)),
            SiteMsg::DiscardSite => {
                self.drafts.remove(&NEW_SITE_ID);
                self.settings_site = None;
            }
            SiteMsg::BrowseSiteOutput(id) => {
                let start = self.output_folder(id, &settings.default_output_dir);
                return Reply::task(Task::perform(
                    async move {
                        let mut dlg = rfd::AsyncFileDialog::new().set_title("Output folder");
                        if start.is_dir() {
                            dlg = dlg.set_directory(start);
                        }
                        dlg.pick_folder().await.map(|h| h.path().to_path_buf())
                    },
                    move |p| Msg::Site(SiteMsg::SiteOutputChosen(id, p)),
                ));
            }
            SiteMsg::SiteOutputChosen(id, Some(dir)) => {
                if let Some(d) = self.drafts.get_mut(&id) {
                    d.output = dir.to_string_lossy().into_owned();
                }
            }
            SiteMsg::SiteOutputChosen(_, None) => {}
            SiteMsg::OpenSiteOutput(id) => {
                let dir = self.output_folder(id, &settings.default_output_dir);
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
                let topic = settings.notifications.ntfy_topic.as_str();
                let parsing_off = parsing_overridden(settings);
                if let Some(site) = self.drafts.get(&id).and_then(|d| d.to_site(topic, parsing_off)) {
                    if id == NEW_SITE_ID {
                        self.drafts.remove(&NEW_SITE_ID);
                        self.pending_jump = Some(site.name.clone());
                        return Reply::send(PolicyCommand::AddSite(site));
                    }
                    return Reply::send(PolicyCommand::UpdateSite(site.with_id(id)));
                }
            }
            SiteMsg::RevertSite(id) => {
                if let Some(site) = settings.sites.iter().find(|s| s.id == id) {
                    self.drafts.insert(id, SiteDraft::from_site(site));
                }
            }
            SiteMsg::TestNotify(id) => {
                if let Some(d) = self.drafts.get(&id) {
                    let topic = settings.notifications.ntfy_topic.as_str();
                    let targets = d.test_targets(topic);
                    if d.ntfy_ok(topic) && !targets.is_empty() {
                        let site_name = if d.name.trim().is_empty() { "Site".to_string() } else { d.name.trim().to_string() };
                        let folder = PathBuf::from(crate::layout::base_dir(&d.output, &settings.default_output_dir));
                        return Reply::send(PolicyCommand::TestNotification { site_name, targets, folder });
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
                if let Some(site) = settings.sites.iter().find(|s| s.id == id) {
                    let draft = SiteDraft::from_defaults(&site.name, preset_for_name(&site.name));
                    self.drafts.insert(id, draft);
                }
            }
        }
        Reply::none()
    }

    /// The folder a site's output field points at.
    fn output_folder(&self, id: SiteId, global: &str) -> PathBuf {
        PathBuf::from(self.drafts.get(&id).map_or(global.trim(), |d| crate::layout::base_dir(&d.output, global)))
    }

    /// The dropdown entry shown: the picked one, else the first site.
    pub(super) fn choice(&self, opts: &[SiteSelOption]) -> Option<SiteSelOption> {
        let picked = self.settings_site.and_then(|t| match t {
            SiteSel::Template(p) => {
                let name = new_site(p).name;
                opts.iter().find(|o| o.target == t || o.name.eq_ignore_ascii_case(&name))
            }
            _ => opts.iter().find(|o| o.target == t),
        });
        picked.or_else(|| opts.iter().find(|o| matches!(o.target, SiteSel::Site(_)))).cloned()
    }

    /// Picks a newly added site once it exists; true when it did.
    pub(super) fn try_jump(&mut self, settings: &Settings) -> bool {
        let Some(name) = self.pending_jump.as_deref() else { return false };
        let Some(id) = settings.sites.iter().find(|s| s.name.eq_ignore_ascii_case(name)).map(|s| s.id) else {
            return false;
        };
        self.pending_jump = None;
        self.settings_site = Some(SiteSel::Site(id));
        true
    }

    /// Follows a change of the stored settings, keeping drafts that have unsaved edits.
    pub(super) fn sync(&mut self, old: &Settings, new: &Settings) {
        self.drafts.retain(|id, _| *id == NEW_SITE_ID || new.sites.iter().any(|x| x.id == *id));
        for site in &new.sites {
            let before = old.sites.iter().find(|o| o.id == site.id);
            let editing = match (self.drafts.get(&site.id), before) {
                (Some(d), Some(before)) => *d != SiteDraft::from_site(before),
                _ => false,
            };
            if !editing {
                self.drafts.insert(site.id, SiteDraft::from_site(site));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picking_a_missing_preset_adds_it_and_picks_it_once_saved() {
        let mut settings = crate::settings::default_settings();
        settings.sites.clear();
        let mut form = SiteForm::default();
        let reply = form.update(SiteMsg::PickSettingsSite(SiteSel::Template(Preset::Twitch)), &settings);
        assert_eq!(reply.commands.len(), 1);
        assert!(!form.try_jump(&settings));
        settings.sites.push(new_site(Preset::Twitch).with_id(5));
        assert!(form.try_jump(&settings));
        assert_eq!(form.settings_site, Some(SiteSel::Site(5)));
    }

    #[test]
    fn saving_the_new_blank_site_needs_a_name() {
        let settings = crate::settings::default_settings();
        let mut form = SiteForm::default();
        assert!(form.update(SiteMsg::PickSettingsSite(SiteSel::New), &settings).commands.is_empty());
        assert!(form.update(SiteMsg::SaveSite(NEW_SITE_ID), &settings).commands.is_empty());
        assert!(form.drafts.contains_key(&NEW_SITE_ID));
    }
}
