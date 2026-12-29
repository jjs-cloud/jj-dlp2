//! Adding streamers, their rows and their settings popups.

use super::*;

#[derive(Default)]
pub(super) struct StreamerForm {
    pub(super) drafts: HashMap<StreamerId, StreamerDraft>,
    /// The username typed into the add-streamer box.
    pub(super) new_streamer: String,
    /// The entry picked in the add-streamer dropdown.
    pub(super) add_site: Option<SiteTarget>,
    /// The streamer whose settings popup is open.
    pub(super) streamer_settings: Option<StreamerId>,
    /// The streamer whose check-priority popup is open.
    pub(super) priority_menu: Option<StreamerId>,
    pub(super) schedule_picker: Option<(StreamerId, PickerTarget)>,
}

/// Adding streamers, their rows and their settings popups.
#[derive(Debug, Clone)]
pub enum StreamerMsg {
    NewStreamerUsername(String),
    PickStreamerSite(SiteTarget),
    AddStreamer,
    RemoveStreamer(StreamerId),
    ToggleStreamer(StreamerId, bool),
    SkipStream(StreamerId),
    /// Opens (`Some`) or closes (`None`) a streamer's settings popup.
    StreamerSettings(Option<StreamerId>),
    /// Opens (`Some`) or closes (`None`) the check-priority popup of a streamer.
    PriorityMenu(Option<StreamerId>),
    SetStreamerPriority(StreamerId, CheckPriority),
    StreamerEdit(StreamerId, StreamerField),
    OpenSchedulePicker(StreamerId, PickerTarget),
    CloseSchedulePicker,
    SchedulePicked(StreamerId, StreamerField),
    SaveStreamer(StreamerId),
    RevertStreamer(StreamerId),
    DefaultsStreamer(StreamerId),
}

impl StreamerForm {
    /// Handles a message of this screen. `add_choice` is the site a new streamer would be added to.
    pub(super) fn update(&mut self, msg: StreamerMsg, settings: &Settings, add_choice: Option<SiteOption>) -> Reply {
        match msg {
            StreamerMsg::NewStreamerUsername(v) => self.new_streamer = v,
            StreamerMsg::PickStreamerSite(target) => self.add_site = Some(target),
            StreamerMsg::AddStreamer => {
                let mut reply = Reply::task(iced::widget::operation::focus(username_input_id()));
                if let Some(choice) = add_choice.filter(|_| !self.new_streamer.trim().is_empty()) {
                    let username = std::mem::take(&mut self.new_streamer);
                    let name = String::new();
                    self.add_site = Some(choice.target);
                    reply.commands.push(match choice.target {
                        SiteTarget::Site(site_id) => PolicyCommand::AddStreamer { site_id, name, username },
                        SiteTarget::Template(preset) => PolicyCommand::AddStreamerToPreset { preset, name, username },
                    });
                }
                return reply;
            }
            StreamerMsg::RemoveStreamer(id) => return Reply::send(PolicyCommand::RemoveStreamer(id)),
            StreamerMsg::ToggleStreamer(id, enabled) => return Reply::send(PolicyCommand::SetStreamerEnabled { id, enabled }),
            StreamerMsg::SkipStream(id) => return Reply::send(PolicyCommand::SkipStream(id)),
            StreamerMsg::StreamerSettings(id) => {
                self.schedule_picker = None;
                self.streamer_settings = id;
            }
            StreamerMsg::PriorityMenu(id) => self.priority_menu = id,
            StreamerMsg::SetStreamerPriority(id, priority) => {
                return Reply { commands: self.set_priority(id, priority, settings).into_iter().collect(), ..Reply::none() };
            }
            StreamerMsg::StreamerEdit(id, field) => self.edit(id, field, settings),
            StreamerMsg::OpenSchedulePicker(id, target) => self.schedule_picker = Some((id, target)),
            StreamerMsg::CloseSchedulePicker => self.schedule_picker = None,
            StreamerMsg::SchedulePicked(id, field) => {
                self.schedule_picker = None;
                self.edit(id, field, settings);
            }
            StreamerMsg::SaveStreamer(id) => return Reply { commands: self.save(id, settings), ..Reply::none() },
            StreamerMsg::RevertStreamer(id) => {
                if let Some(st) = settings.streamers.iter().find(|s| s.id == id) {
                    self.drafts.insert(id, StreamerDraft::from_streamer(st));
                }
            }
            StreamerMsg::DefaultsStreamer(id) => {
                let name = self.drafts.get(&id).map(|d| d.name.clone()).unwrap_or_default();
                self.drafts.insert(id, StreamerDraft { name, ..StreamerDraft::from_options(&StreamerOptions::default()) });
            }
        }
        Reply::none()
    }

    /// Applies one edit to a streamer's draft.
    fn edit(&mut self, id: StreamerId, field: StreamerField, settings: &Settings) {
        let Some(st) = settings.streamers.iter().find(|s| s.id == id) else { return };
        let d = self.drafts.entry(id).or_insert_with(|| StreamerDraft::from_streamer(st));
        let digits = |v: &str| v.len() <= 6 && v.chars().all(|c| c.is_ascii_digit());
        match field {
            StreamerField::Name(v) => d.name = v,
            StreamerField::FolderLayout(v) => d.folder_layout = v,
            StreamerField::Notify(v) => d.notify = v,
            StreamerField::AutoSuffix(v) => d.auto_suffix = v,
            StreamerField::UpgradeQuality(v) => d.upgrade_quality = v,
            StreamerField::QuickCheck(v) => d.quick_check = v,
            StreamerField::Split(v) => {
                d.split = v;
                if v != Some(true) {
                    d.split_minutes.clear();
                }
            }
            StreamerField::SplitMinutes(v) if digits(&v) => {
                d.split = if v.is_empty() { None } else { Some(true) };
                d.split_minutes = v;
            }
            StreamerField::IntroEnabled(v) => d.intro_enabled = v,
            StreamerField::IntroSplit(v) => d.intro_split = v,
            StreamerField::IntroMinutes(v) if digits(&v) => {
                if !v.is_empty() {
                    d.intro_enabled = true;
                }
                d.intro_minutes = v;
            }
            StreamerField::Priority(v) => d.priority = v,
            StreamerField::PauseChecking(v) => d.pause_checking = v,
            StreamerField::RecorderArgs(v) => d.recorder_args = v,
            StreamerField::SplitMinutes(_) | StreamerField::IntroMinutes(_) => {}
            StreamerField::ScheduleEnabled(v) => d.schedule.enabled = v,
            StreamerField::ScheduleMode(v) => d.schedule.mode = v,
            StreamerField::ScheduleDay(i, v) => {
                if let Some(day) = d.schedule.days.get_mut(i) {
                    *day = v;
                }
            }
            StreamerField::OneOffStartDate(v) => d.schedule.one_off_start = Some(with_date(d.schedule.one_off_start, v)),
            StreamerField::OneOffStartTime(v) => d.schedule.one_off_start = Some(with_time(d.schedule.one_off_start, v)),
            StreamerField::OneOffEndDate(v) => d.schedule.one_off_end = Some(with_date(d.schedule.one_off_end, v)),
            StreamerField::OneOffEndTime(v) => d.schedule.one_off_end = Some(with_time(d.schedule.one_off_end, v)),
            StreamerField::RecurringStart(v) => d.schedule.start_time = Some(v),
            StreamerField::RecurringEnd(v) => d.schedule.end_time = Some(v),
        }
    }

    /// The commands that save a streamer's draft; none while it is invalid.
    fn save(&self, id: StreamerId, settings: &Settings) -> Vec<PolicyCommand> {
        let mut commands = Vec::new();
        let Some(d) = self.drafts.get(&id).filter(|d| !d.invalid()) else { return commands };
        if settings.streamers.iter().find(|s| s.id == id).is_some_and(|s| s.name != d.name.trim()) {
            commands.push(PolicyCommand::SetStreamerName { id, name: d.name.clone() });
        }
        commands.push(PolicyCommand::SetStreamerOptions { id, options: d.to_options() });
        commands
    }

    /// Closes the priority popup and returns the command saving the streamer's new check priority, leaving
    /// its other options as saved.
    pub(super) fn set_priority(&mut self, id: StreamerId, priority: CheckPriority, settings: &Settings) -> Option<PolicyCommand> {
        self.priority_menu = None;
        if let Some(d) = self.drafts.get_mut(&id) {
            d.priority = priority;
        }
        let st = settings.streamers.iter().find(|s| s.id == id)?;
        let options = StreamerOptions { priority, ..st.options.clone() };
        Some(PolicyCommand::SetStreamerOptions { id, options })
    }

    /// Follows a change of the stored settings, keeping drafts that have unsaved edits and closing the
    /// popups of streamers that are gone.
    pub(super) fn sync(&mut self, old: &Settings, new: &Settings) {
        self.drafts.retain(|id, _| new.streamers.iter().any(|x| x.id == *id));
        for st in &new.streamers {
            let before = old.streamers.iter().find(|o| o.id == st.id);
            let editing = match (self.drafts.get(&st.id), before) {
                (Some(d), Some(before)) => d.differs_from(before),
                _ => false,
            };
            if !editing {
                self.drafts.insert(st.id, StreamerDraft::from_streamer(st));
            }
        }
        let known = |id: StreamerId| new.streamers.iter().any(|x| x.id == id);
        self.streamer_settings = self.streamer_settings.filter(|id| known(*id));
        self.priority_menu = self.priority_menu.filter(|id| known(*id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choice() -> Option<SiteOption> {
        Some(SiteOption { target: SiteTarget::Site(1), name: "s".into() })
    }

    #[test]
    fn adding_needs_a_username() {
        let settings = crate::settings::default_settings();
        let mut form = StreamerForm { new_streamer: "  ".into(), ..Default::default() };
        assert!(form.update(StreamerMsg::AddStreamer, &settings, choice()).commands.is_empty());
        assert_eq!(form.new_streamer, "  ");
        form.new_streamer = "ash".into();
        assert_eq!(form.update(StreamerMsg::AddStreamer, &settings, choice()).commands.len(), 1);
        assert!(form.new_streamer.is_empty());
        assert_eq!(form.add_site, Some(SiteTarget::Site(1)));
    }

    #[test]
    fn popups_of_a_removed_streamer_close() {
        let settings = crate::settings::default_settings();
        let mut form = StreamerForm { streamer_settings: Some(7), priority_menu: Some(7), ..Default::default() };
        form.sync(&settings, &settings);
        assert_eq!((form.streamer_settings, form.priority_menu), (None, None));
    }
}
