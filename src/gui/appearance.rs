//! Sizes, scale and outlines of the window.

pub(super) struct Appearance {
    pub(super) row_min: f32,
    pub(super) row_max: f32,
    pub(super) compact_col_w: f32,
    pub(super) full_col_w: f32,
    pub(super) ui_scale_auto: bool,
    pub(super) ui_scale: f32,
    pub(super) ui_scale_draft: f32,
    pub(super) auto_scale: f32,
    /// Outline the streamer being checked on the Livestreams tab.
    pub(super) outline_streamers: bool,
    /// Outline the account being checked on the Posts tab.
    pub(super) outline_posts: bool,
}
