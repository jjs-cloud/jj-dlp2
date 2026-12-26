//! Sizes, scale and outlines of the window.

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
}
