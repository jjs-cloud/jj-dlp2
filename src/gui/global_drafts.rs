//! The settings that apply to every site: their text while being edited, and what the screen does with it.

use super::*;

#[derive(Default)]
pub(super) struct GlobalDrafts {
    pub(super) ntfy: String,
    /// A random topic has been offered in the global topic box this session.
    pub(super) ntfy_seeded: bool,
    pub(super) out: String,
    /// The global video and image player commands being typed.
    pub(super) video_player: String,
    pub(super) image_player: String,
}

/// Settings that apply to every site: notifications, startup delays, output folder and players.
#[derive(Debug, Clone)]
pub enum GeneralMsg {
    SetDisableNotifications(bool),
    SetDisableWarnings(bool),
    SetDelayLive(bool),
    SetDelayPosts(bool),
    GlobalNtfyEdit(String),
    GlobalNtfySave,
    GlobalNtfyRandomize,
    GlobalNtfyRevert,
    GlobalOutEdit(String),
    GlobalOutSave,
    GlobalVideoPlayerEdit(String),
    GlobalImagePlayerEdit(String),
    GlobalPlayersSave,
    BrowseGlobalOut,
    GlobalOutChosen(Option<PathBuf>),
    OpenGlobalOut,
}

impl GlobalDrafts {
    /// The folder the output field points at; `default_out` while it is blank.
    fn out_dir<'a>(&'a self, default_out: &'a str) -> &'a str {
        let dir = self.out.trim();
        if dir.is_empty() { default_out } else { dir }
    }

    /// Handles an edit or a button. `saved` is the settings as stored.
    pub(super) fn update(&mut self, msg: GeneralMsg, saved: &Settings, default_out: &str) -> Reply {
        let save_notify = |n: GlobalNotify| Reply::send(PolicyCommand::SetGlobalNotify(n));
        match msg {
            GeneralMsg::SetDisableNotifications(v) => {
                return save_notify(GlobalNotify { disable_notifications: v, ..saved.notifications.clone() });
            }
            GeneralMsg::SetDisableWarnings(v) => {
                return save_notify(GlobalNotify { disable_warnings: v, ..saved.notifications.clone() });
            }
            GeneralMsg::SetDelayLive(v) => {
                return Reply::send(PolicyCommand::SetStartupDelay(StartupDelay { live: v, ..saved.startup_delay }));
            }
            GeneralMsg::SetDelayPosts(v) => {
                return Reply::send(PolicyCommand::SetStartupDelay(StartupDelay { posts: v, ..saved.startup_delay }));
            }
            GeneralMsg::GlobalNtfyEdit(v) => self.ntfy = v,
            GeneralMsg::GlobalNtfyRandomize => self.ntfy = notify::random_topic(),
            GeneralMsg::GlobalNtfyRevert => self.ntfy = saved.notifications.ntfy_topic.clone(),
            GeneralMsg::GlobalNtfySave => {
                return save_notify(GlobalNotify { ntfy_topic: self.ntfy.trim().to_string(), ..saved.notifications.clone() });
            }
            GeneralMsg::GlobalOutEdit(v) => self.out = v,
            GeneralMsg::GlobalVideoPlayerEdit(v) => self.video_player = v,
            GeneralMsg::GlobalImagePlayerEdit(v) => self.image_player = v,
            GeneralMsg::GlobalPlayersSave => {
                let players = Players { video: self.video_player.trim().to_string(), image: self.image_player.trim().to_string() };
                return Reply::send(PolicyCommand::SetGlobalPlayers(players));
            }
            GeneralMsg::GlobalOutSave => return Reply::send(PolicyCommand::SetGlobalOutputDir(self.out.trim().to_string())),
            GeneralMsg::BrowseGlobalOut => {
                let start = PathBuf::from(self.out_dir(default_out));
                return Reply::task(Task::perform(
                    async move {
                        let mut dlg = rfd::AsyncFileDialog::new().set_title("Global output folder");
                        if start.is_dir() {
                            dlg = dlg.set_directory(start);
                        }
                        dlg.pick_folder().await.map(|h| h.path().to_path_buf())
                    },
                    |v| Msg::General(GeneralMsg::GlobalOutChosen(v)),
                ));
            }
            GeneralMsg::GlobalOutChosen(Some(dir)) => self.out = dir.to_string_lossy().into_owned(),
            GeneralMsg::GlobalOutChosen(None) => {}
            GeneralMsg::OpenGlobalOut => {
                let dir = PathBuf::from(self.out_dir(default_out));
                let _ = std::fs::create_dir_all(&dir);
                crate::filemgr::ops::open_detached(dir);
            }
        }
        Reply::none()
    }

    /// Moves the fields the user has not touched from the `old` settings to the `new` ones. The first
    /// time, offers a random ntfy topic when none is saved and returns the command that saves it.
    pub(super) fn sync(&mut self, old: &Settings, new: &Settings) -> Option<PolicyCommand> {
        if self.out.is_empty() || self.out == old.default_output_dir {
            self.out = new.default_output_dir.clone();
        }
        if self.video_player == old.players.video {
            self.video_player = new.players.video.clone();
        }
        if self.image_player == old.players.image {
            self.image_player = new.players.image.clone();
        }
        if self.ntfy == old.notifications.ntfy_topic {
            self.ntfy = new.notifications.ntfy_topic.clone();
        }
        if self.ntfy_seeded {
            return None;
        }
        self.ntfy_seeded = true;
        if !new.notifications.ntfy_topic.trim().is_empty() {
            return None;
        }
        self.ntfy = notify::random_topic();
        Some(PolicyCommand::SetGlobalNotify(GlobalNotify { ntfy_topic: self.ntfy.clone(), ..new.notifications.clone() }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_field_being_typed_in_is_left_alone() {
        let old = crate::settings::default_settings();
        let mut new = old.clone();
        new.players.video = "mpv {file}".into();
        new.players.image = "view {file}".into();
        let mut drafts = GlobalDrafts { video_player: "typed".into(), ntfy_seeded: true, ..Default::default() };
        assert!(drafts.sync(&old, &new).is_none());
        assert_eq!((drafts.video_player.as_str(), drafts.image_player.as_str()), ("typed", "view {file}"));
    }

    #[test]
    fn a_random_topic_is_offered_once() {
        let settings = crate::settings::default_settings();
        let mut drafts = GlobalDrafts::default();
        assert!(drafts.sync(&settings, &settings).is_some());
        assert!(drafts.sync(&settings, &settings).is_none());
    }
}
