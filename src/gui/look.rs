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
    pub(super) fn look_update(&mut self, msg: LookMsg) -> Task<Msg> {
        match msg {
            LookMsg::ThemeChosen(k) => {
                self.kind = k;
                prefs::save_theme_name(k.name());
            }
            LookMsg::SetRowMin(v) => self.appearance.set_row_min(v),
            LookMsg::SetRowMax(v) => self.appearance.set_row_max(v),
            LookMsg::SaveRowRange => prefs::save_row_range(self.appearance.row_min, self.appearance.row_max),
            LookMsg::SetCompactColWidth(v) => self.appearance.compact_col_w = appearance::col_width(v),
            LookMsg::SaveCompactColWidth => prefs::save_compact_col_width(self.appearance.compact_col_w),
            LookMsg::SetFullColWidth(v) => self.appearance.full_col_w = appearance::col_width(v),
            LookMsg::SaveFullColWidth => prefs::save_full_col_width(self.appearance.full_col_w),
            LookMsg::ResetFullView => {
                self.appearance.full_col_w = prefs::FULL_COL_W_DEFAULT;
                prefs::save_full_col_width(self.appearance.full_col_w);
            }
            LookMsg::SetUiScaleAuto(on) => {
                let old = self.scale_factor();
                self.appearance.ui_scale_auto = on;
                prefs::save_ui_scale_auto(on);
                self.rescale(old);
            }
            LookMsg::SetUiScale(v) => {
                self.appearance.ui_scale_draft = ((v * 20.0).round() / 20.0).clamp(prefs::UI_SCALE_MIN, prefs::UI_SCALE_MAX);
            }
            LookMsg::ApplyUiScale => {
                let old = self.scale_factor();
                self.appearance.ui_scale = self.appearance.ui_scale_draft;
                prefs::save_ui_scale(self.appearance.ui_scale);
                self.rescale(old);
            }
            LookMsg::ResetUiScale => {
                let old = self.scale_factor();
                self.appearance.ui_scale_auto = true;
                self.appearance.ui_scale = prefs::UI_SCALE_DEFAULT;
                self.appearance.ui_scale_draft = prefs::UI_SCALE_DEFAULT;
                prefs::save_ui_scale_auto(true);
                prefs::save_ui_scale(self.appearance.ui_scale);
                self.rescale(old);
            }
            LookMsg::SetNameClip(v) => {
                self.appearance.name_clip = v.round().clamp(prefs::NAME_CLIP_MIN_LIMIT, prefs::NAME_CLIP_MAX_LIMIT);
            }
            LookMsg::SaveNameClip => prefs::save_name_clip(self.appearance.name_clip),
            LookMsg::SetLogLines(v) => {
                self.log_panel.lines = ((v / 100.0).round() * 100.0).clamp(prefs::LOG_LINES_MIN_LIMIT, prefs::LOG_LINES_MAX_LIMIT);
            }
            LookMsg::SaveLogLines => {
                prefs::save_log_lines(self.log_panel.lines);
                self.log.truncate(self.log_panel.lines as usize);
            }
            LookMsg::SetOutlineStreamers(on) => {
                self.appearance.outline_streamers = on;
                prefs::save_outline_streamers(on);
            }
            LookMsg::SetOutlinePosts(on) => {
                self.appearance.outline_posts = on;
                prefs::save_outline_posts(on);
            }
            LookMsg::ResetRowRange => {
                self.appearance.row_min = prefs::ROW_MIN_DEFAULT;
                self.appearance.row_max = prefs::ROW_MAX_DEFAULT;
                self.appearance.compact_col_w = prefs::COMPACT_COL_W_DEFAULT;
                self.appearance.name_clip = prefs::NAME_CLIP_DEFAULT;
                prefs::save_row_range(self.appearance.row_min, self.appearance.row_max);
                prefs::save_compact_col_width(self.appearance.compact_col_w);
                prefs::save_name_clip(self.appearance.name_clip);
            }
        }
        Task::none()
    }
}
