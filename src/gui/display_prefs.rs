//! Window size and rendering preferences.

pub(super) struct DisplayPrefs {
    pub(super) remember_size: bool,
    pub(super) vsync: bool,
    pub(super) antialiasing: bool,
    pub(super) animations: bool,
    pub(super) win_w: f32,
    pub(super) win_h: f32,
}
