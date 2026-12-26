//! Adding streamers, their rows and their settings popups.

use super::*;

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

impl App {
    pub(super) fn streamer_update(&mut self, msg: StreamerMsg) -> Task<Msg> {
        match msg {
            StreamerMsg::NewStreamerUsername(v) => self.new_streamer = v,
            StreamerMsg::PickStreamerSite(target) => self.add_site = Some(target),
            StreamerMsg::AddStreamer => {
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
            StreamerMsg::RemoveStreamer(id) => self.client.send(PolicyCommand::RemoveStreamer(id)),
            StreamerMsg::ToggleStreamer(id, enabled) => self.client.send(PolicyCommand::SetStreamerEnabled { id, enabled }),
            StreamerMsg::SkipStream(id) => self.client.send(PolicyCommand::SkipStream(id)),
            StreamerMsg::StreamerSettings(id) => {
                self.schedule_picker = None;
                self.streamer_settings = id;
            }
            StreamerMsg::PriorityMenu(id) => self.priority_menu = id,
            StreamerMsg::SetStreamerPriority(id, priority) => self.set_streamer_priority(id, priority),
            StreamerMsg::StreamerEdit(id, field) => self.edit_streamer(id, field),
            StreamerMsg::OpenSchedulePicker(id, target) => self.schedule_picker = Some((id, target)),
            StreamerMsg::CloseSchedulePicker => self.schedule_picker = None,
            StreamerMsg::SchedulePicked(id, field) => {
                self.schedule_picker = None;
                self.edit_streamer(id, field);
            }
            StreamerMsg::SaveStreamer(id) => self.save_streamer(id),
            StreamerMsg::RevertStreamer(id) => {
                if let Some(st) = self.settings.streamers.iter().find(|s| s.id == id) {
                    self.streamer_drafts.insert(id, StreamerDraft::from_streamer(st));
                }
            }
            StreamerMsg::DefaultsStreamer(id) => {
                let name = self.streamer_drafts.get(&id).map(|d| d.name.clone()).unwrap_or_default();
                self.streamer_drafts.insert(id, StreamerDraft { name, ..StreamerDraft::from_options(&StreamerOptions::default()) });
            }
        }
        Task::none()
    }
}
