//! Theme, sizes, scale and outlines.

use super::*;

/// Theme, sizes, scale and outlines.
#[derive(Debug, Clone)]
pub enum LookMsg {
    ThemeChosen(ThemeKind),
    SetRowMin(f32),
    SetRowMax(f32),
    SaveRowRange,
    ResetRowRange,
    SetCompactColWidth(f32),
    SaveCompactColWidth,
    SetFullColWidth(f32),
    SaveFullColWidth,
    ResetFullView,
    SetUiScaleAuto(bool),
    SetUiScale(f32),
    ApplyUiScale,
    ResetUiScale,
    SetNameClip(f32),
    SaveNameClip,
    SetLogLines(f32),
    SaveLogLines,
    SetOutlineStreamers(bool),
    SetOutlinePosts(bool),
}

impl App {
    /// The theme and the log length are the app's; everything else belongs to `Appearance`.
    pub(super) fn look_update(&mut self, msg: LookMsg) -> Task<Msg> {
        match msg {
            LookMsg::ThemeChosen(k) => {
                self.kind = k;
                prefs::save_theme_name(k.name());
            }
            LookMsg::SetLogLines(v) => self.log_panel.set_lines(v),
            LookMsg::SaveLogLines => {
                prefs::save_log_lines(self.log_panel.lines);
                self.log.truncate(self.log_panel.lines as usize);
            }
            msg => {
                let old = self.scale_factor();
                self.appearance.update(msg);
                // Does nothing unless the message changed the UI scale.
                self.rescale(old);
            }
        }
        Task::none()
    }
}
