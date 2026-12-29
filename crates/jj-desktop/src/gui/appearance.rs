//! Sizes, scale and outlines of the window.

use super::look::LookMsg;
use super::prefs;

pub(super) struct Appearance {
    pub(super) row_min: f32,
    pub(super) row_max: f32,
    pub(super) compact_col_w: f32,
    pub(super) full_col_w: f32,
    /// Most characters of a streamer's name shown in the compact view.
    pub(super) name_clip: f32,
    pub(super) ui_scale_auto: bool,
    pub(super) ui_scale: f32,
    pub(super) ui_scale_draft: f32,
    pub(super) auto_scale: f32,
    /// Outline the streamer being checked on the Livestreams tab.
    pub(super) outline_streamers: bool,
    /// Outline the account being checked on the Posts tab.
    pub(super) outline_posts: bool,
}

/// A dragged column width, rounded to tens and kept within its limits.
pub(super) fn col_width(dragged: f32) -> f32 {
    ((dragged / 10.0).round() * 10.0).clamp(prefs::COL_W_MIN_LIMIT, prefs::COL_W_MAX_LIMIT)
}

impl Appearance {
    /// Sets the smallest row height, raising the largest if it would fall below.
    pub(super) fn set_row_min(&mut self, v: f32) {
        self.row_min = v.round().clamp(prefs::ROW_MIN_LIMIT, prefs::ROW_MAX_LIMIT);
        self.row_max = self.row_max.max(self.row_min);
    }

    /// Sets the largest row height, lowering the smallest if it would exceed it.
    pub(super) fn set_row_max(&mut self, v: f32) {
        self.row_max = v.round().clamp(prefs::ROW_MIN_LIMIT, prefs::ROW_MAX_LIMIT);
        self.row_min = self.row_min.min(self.row_max);
    }

    /// Applies a change of sizes, scale or outlines, saving it where the message says so.
    pub(super) fn update(&mut self, msg: LookMsg) {
        match msg {
            LookMsg::SetRowMin(v) => self.set_row_min(v),
            LookMsg::SetRowMax(v) => self.set_row_max(v),
            LookMsg::SaveRowRange => prefs::save_row_range(self.row_min, self.row_max),
            LookMsg::SetCompactColWidth(v) => self.compact_col_w = col_width(v),
            LookMsg::SaveCompactColWidth => prefs::save_compact_col_width(self.compact_col_w),
            LookMsg::SetFullColWidth(v) => self.full_col_w = col_width(v),
            LookMsg::SaveFullColWidth => prefs::save_full_col_width(self.full_col_w),
            LookMsg::ResetFullView => {
                self.full_col_w = prefs::FULL_COL_W_DEFAULT;
                prefs::save_full_col_width(self.full_col_w);
            }
            LookMsg::SetUiScaleAuto(on) => {
                self.ui_scale_auto = on;
                prefs::save_ui_scale_auto(on);
            }
            LookMsg::SetUiScale(v) => {
                self.ui_scale_draft = ((v * 20.0).round() / 20.0).clamp(prefs::UI_SCALE_MIN, prefs::UI_SCALE_MAX);
            }
            LookMsg::ApplyUiScale => {
                self.ui_scale = self.ui_scale_draft;
                prefs::save_ui_scale(self.ui_scale);
            }
            LookMsg::ResetUiScale => {
                self.ui_scale_auto = true;
                self.ui_scale = prefs::UI_SCALE_DEFAULT;
                self.ui_scale_draft = prefs::UI_SCALE_DEFAULT;
                prefs::save_ui_scale_auto(true);
                prefs::save_ui_scale(self.ui_scale);
            }
            LookMsg::SetNameClip(v) => {
                self.name_clip = v.round().clamp(prefs::NAME_CLIP_MIN_LIMIT, prefs::NAME_CLIP_MAX_LIMIT);
            }
            LookMsg::SaveNameClip => prefs::save_name_clip(self.name_clip),
            LookMsg::SetOutlineStreamers(on) => {
                self.outline_streamers = on;
                prefs::save_outline_streamers(on);
            }
            LookMsg::SetOutlinePosts(on) => {
                self.outline_posts = on;
                prefs::save_outline_posts(on);
            }
            LookMsg::ResetRowRange => {
                self.row_min = prefs::ROW_MIN_DEFAULT;
                self.row_max = prefs::ROW_MAX_DEFAULT;
                self.compact_col_w = prefs::COMPACT_COL_W_DEFAULT;
                self.name_clip = prefs::NAME_CLIP_DEFAULT;
                prefs::save_row_range(self.row_min, self.row_max);
                prefs::save_compact_col_width(self.compact_col_w);
                prefs::save_name_clip(self.name_clip);
            }
            LookMsg::ThemeChosen(_) | LookMsg::SetLogLines(_) | LookMsg::SaveLogLines => {}
        }
    }
}
