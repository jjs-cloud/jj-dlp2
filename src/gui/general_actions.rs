//! Settings that apply to every site: notifications, startup delays, output folder and players.

use super::*;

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

impl App {
    pub(super) fn general_update(&mut self, msg: GeneralMsg) -> Task<Msg> {
        match msg {
            GeneralMsg::SetDisableNotifications(v) => {
                let n = GlobalNotify { disable_notifications: v, ..self.settings.notifications.clone() };
                self.client.send(PolicyCommand::SetGlobalNotify(n));
            }
            GeneralMsg::SetDisableWarnings(v) => {
                let n = GlobalNotify { disable_warnings: v, ..self.settings.notifications.clone() };
                self.client.send(PolicyCommand::SetGlobalNotify(n));
            }
            GeneralMsg::SetDelayLive(v) => {
                let d = StartupDelay { live: v, ..self.settings.startup_delay };
                self.client.send(PolicyCommand::SetStartupDelay(d));
            }
            GeneralMsg::SetDelayPosts(v) => {
                let d = StartupDelay { posts: v, ..self.settings.startup_delay };
                self.client.send(PolicyCommand::SetStartupDelay(d));
            }
            GeneralMsg::GlobalNtfyEdit(v) => self.global_drafts.ntfy = v,
            GeneralMsg::GlobalNtfyRandomize => self.global_drafts.ntfy = notify::random_topic(),
            GeneralMsg::GlobalNtfyRevert => self.global_drafts.ntfy = self.settings.notifications.ntfy_topic.clone(),
            GeneralMsg::GlobalNtfySave => {
                let n = GlobalNotify { ntfy_topic: self.global_drafts.ntfy.trim().to_string(), ..self.settings.notifications.clone() };
                self.client.send(PolicyCommand::SetGlobalNotify(n));
            }
            GeneralMsg::GlobalOutEdit(v) => self.global_drafts.out = v,
            GeneralMsg::GlobalVideoPlayerEdit(v) => self.global_drafts.video_player = v,
            GeneralMsg::GlobalImagePlayerEdit(v) => self.global_drafts.image_player = v,
            GeneralMsg::GlobalPlayersSave => {
                let players = Players { video: self.global_drafts.video_player.trim().to_string(), image: self.global_drafts.image_player.trim().to_string() };
                self.client.send(PolicyCommand::SetGlobalPlayers(players));
            }
            GeneralMsg::GlobalOutSave => self.client.send(PolicyCommand::SetGlobalOutputDir(self.global_drafts.out.trim().to_string())),
            GeneralMsg::BrowseGlobalOut => {
                let start = PathBuf::from(self.global_out_dir());
                return Task::perform(
                    async move {
                        let mut dlg = rfd::AsyncFileDialog::new().set_title("Global output folder");
                        if start.is_dir() {
                            dlg = dlg.set_directory(start);
                        }
                        dlg.pick_folder().await.map(|h| h.path().to_path_buf())
                    },
                    |v| Msg::General(GeneralMsg::GlobalOutChosen(v)),
                );
            }
            GeneralMsg::GlobalOutChosen(Some(dir)) => self.global_drafts.out = dir.to_string_lossy().into_owned(),
            GeneralMsg::GlobalOutChosen(None) => {}
            GeneralMsg::OpenGlobalOut => {
                let dir = PathBuf::from(self.global_out_dir());
                let _ = std::fs::create_dir_all(&dir);
                crate::filemgr::ops::open_detached(dir);
            }
        }
        Task::none()
    }
}
