//! The window: its size, how it is drawn and fitting it to the monitor.

use super::*;

/// The window: its size, how it is drawn and fitting it to the monitor.
#[derive(Debug, Clone)]
pub enum WindowMsg {
    SetRememberSize(bool),
    SetVsync(bool),
    SetAntialiasing(bool),
    SetAnimations(bool),
    ResetWindowSize,
    Resized(Size),
    /// The monitor size and window position read at startup, with the number of retries so far.
    FitWindow(window::Id, Option<Size>, Option<Point>, u8),
    /// Reads the monitor size and window position again.
    FitRetry(window::Id, u8),
    /// Fits the window to the monitor (size, window centre) once a new UI scale is in effect.
    ApplyFit(window::Id, Size, Option<Point>),
}

impl App {
    pub(super) fn window_update(&mut self, msg: WindowMsg) -> Task<Msg> {
        match msg {
            WindowMsg::SetRememberSize(on) => {
                self.display_prefs.remember_size = on;
                prefs::save_remember_size(on);
                if on {
                    prefs::save_window_size(self.display_prefs.win_w, self.display_prefs.win_h);
                }
            }
            WindowMsg::SetVsync(on) => {
                self.display_prefs.vsync = on;
                prefs::save_vsync(on);
            }
            WindowMsg::SetAntialiasing(on) => {
                self.display_prefs.antialiasing = on;
                prefs::save_antialiasing(on);
            }
            WindowMsg::SetAnimations(on) => {
                self.display_prefs.animations = on;
                prefs::save_animations(on);
            }
            WindowMsg::ResetWindowSize => {
                let (w, h) = (prefs::WIN_DEFAULT_W, prefs::WIN_DEFAULT_H);
                self.display_prefs.win_w = w;
                self.display_prefs.win_h = h;
                *LAST_SIZE.lock().unwrap() = Some((w, h));
                if self.display_prefs.remember_size {
                    prefs::save_window_size(w, h);
                }
                return window::latest().and_then(move |id| window::resize(id, Size::new(w, h)));
            }
            WindowMsg::FitWindow(id, monitor, pos, tries) => {
                let Some(monitor) = monitor else {
                    if tries >= FIT_MAX_TRIES {
                        return Task::none();
                    }
                    let wait = tokio::time::sleep(Duration::from_millis(250));
                    return Task::perform(wait, move |_| Msg::Window(WindowMsg::FitRetry(id, tries + 1)));
                };
                let scale = self.scale_factor();
                let mon = Size::new(monitor.width * scale, monitor.height * scale);
                let center = pos.map(|p| Point::new(p.x + self.display_prefs.win_w * scale / 2.0, p.y + self.display_prefs.win_h * scale / 2.0));
                let target = prefs::auto_scale(mon.width, mon.height);
                if target != self.appearance.auto_scale {
                    self.appearance.auto_scale = target;
                    prefs::save_auto_scale(target);
                    if self.appearance.ui_scale_auto {
                        let wait = tokio::time::sleep(Duration::from_millis(150));
                        return Task::perform(wait, move |_| Msg::Window(WindowMsg::ApplyFit(id, mon, center)));
                    }
                }
                return self.fit_window(id, mon, center, false);
            }
            WindowMsg::FitRetry(id, tries) => return App::fit_query(id, tries),
            WindowMsg::ApplyFit(id, mon, center) => return self.fit_window(id, mon, center, true),
            WindowMsg::Resized(size) => {
                self.minimized = size.width < 1.0 || size.height < 1.0;
                if self.minimized {
                    return Task::none();
                }
                self.display_prefs.win_w = size.width;
                self.display_prefs.win_h = size.height;
                *LAST_SIZE.lock().unwrap() = Some((size.width, size.height));
            }
        }
        Task::none()
    }
}
