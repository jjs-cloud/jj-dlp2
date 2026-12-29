//! Window size and rendering preferences.

use super::window_fit::WindowMsg;
use super::{prefs, LastSize, Msg};
use iced::{window, Size, Task};

pub(super) struct DisplayPrefs {
    pub(super) remember_size: bool,
    pub(super) vsync: bool,
    pub(super) antialiasing: bool,
    pub(super) animations: bool,
    pub(super) win_w: f32,
    pub(super) win_h: f32,
    /// Where the size is left for saving after the window has closed.
    pub(super) last_size: LastSize,
}

impl DisplayPrefs {
    /// Notes the window's size, which is also what is saved on exit.
    pub(super) fn set_size(&mut self, w: f32, h: f32) {
        self.win_w = w;
        self.win_h = h;
        *self.last_size.lock().unwrap() = Some((w, h));
    }

    /// Handles the switches and the size reset. Fitting the window to the monitor involves the UI
    /// scale as well, so `App::window_update` does that.
    pub(super) fn update(&mut self, msg: WindowMsg) -> Task<Msg> {
        match msg {
            WindowMsg::SetRememberSize(on) => {
                self.remember_size = on;
                prefs::save_remember_size(on);
                if on {
                    prefs::save_window_size(self.win_w, self.win_h);
                }
            }
            WindowMsg::SetVsync(on) => {
                self.vsync = on;
                prefs::save_vsync(on);
            }
            WindowMsg::SetAntialiasing(on) => {
                self.antialiasing = on;
                prefs::save_antialiasing(on);
            }
            WindowMsg::SetAnimations(on) => {
                self.animations = on;
                prefs::save_animations(on);
            }
            WindowMsg::ResetWindowSize => {
                let (w, h) = (prefs::WIN_DEFAULT_W, prefs::WIN_DEFAULT_H);
                self.set_size(w, h);
                if self.remember_size {
                    prefs::save_window_size(w, h);
                }
                return window::latest().and_then(move |id| window::resize(id, Size::new(w, h)));
            }
            WindowMsg::Resized(_) | WindowMsg::FitWindow(..) | WindowMsg::FitRetry(..) | WindowMsg::ApplyFit(..) => {}
        }
        Task::none()
    }
}
