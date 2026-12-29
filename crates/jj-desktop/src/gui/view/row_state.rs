//! What a streamer row should show: warnings, flashing, tint and live times.

use super::*;

impl App {
    /// True when warnings picked by `on` show for the streamer's site; false while all warnings are disabled.
    pub(super) fn warn_shown(&self, streamer_id: StreamerId, on: impl Fn(&Site) -> bool) -> bool {
        let on = |x: &Site| x.warnings.warnings_enabled && on(x);
        if self.settings.notifications.disable_warnings {
            return false;
        }
        let st = self.settings.streamers.iter().find(|st| st.id == streamer_id);
        st.and_then(|st| self.settings.sites.iter().find(|x| x.id == st.site_id)).is_none_or(on)
    }

    /// True when the recording's file is stalled now and its streamer's STALLED chip is showing.
    pub(super) fn recording_stalled(&self, id: RecorderId) -> bool {
        self.recording_files.get(&id).is_some_and(|f| f.stalled)
            && self.processes.get(&id).is_some_and(|p| self.stall_count(p.streamer_id) > 0)
    }

    /// The streamer's stall count for its STALLED chip, or 0 when no chip shows.
    pub(super) fn stall_count(&self, id: StreamerId) -> u32 {
        if !self.warn_shown(id, |x| x.warnings.warn_stalled) {
            return 0;
        }
        self.board.stalls.get(&id).copied().unwrap_or(0)
    }

    pub(super) fn recording_openable(&self, id: RecorderId) -> bool {
        self.recording_files.get(&id).is_some_and(|f| f.openable)
    }

    /// The streamer's restart count, or 0 while it is below the site's threshold.
    pub(super) fn shown_restarts(&self, st: &Streamer) -> u32 {
        if !self.warn_shown(st.id, |x| x.warnings.warn_restarts) {
            return 0;
        }
        let count = self.board.restarts.get(&st.id).copied().unwrap_or(0);
        let threshold = self.settings.sites.iter().find(|x| x.id == st.site_id).map_or(1, |x| x.restart_threshold_or_default());
        if count >= threshold { count } else { 0 }
    }

    /// The streamer's INTERRUPT and ERROR counts.
    pub(super) fn warns(&self, id: StreamerId) -> Warnings {
        let w = self.board.warnings.get(&id).copied().unwrap_or_default();
        Warnings {
            interrupts: if self.warn_shown(id, |x| x.warnings.warn_interrupts) { w.interrupts } else { 0 },
            errors: if self.warn_shown(id, |x| x.warnings.warn_errors) { w.errors } else { 0 },
        }
    }

    /// True while something on screen pulses, so the fast animation tick is needed.
    pub(in crate::gui) fn animating(&self) -> bool {
        let p = &self.posts;
        !self.processes.is_empty()
            || self.board.statuses.values().any(|s| s.live || s.recording)
            || self.site_form.pending_jump.is_some()
            || self.updates.info.is_some()
            || crate::settings::load_problem().is_some()
            || crate::posts::load_problem().is_some()
            || self.monitor_alert()
            || (self.appearance.outline_posts && self.tab == Tab::Posts && !p.board.checking_accounts.is_empty())
            || (self.appearance.outline_streamers && self.tab == Tab::Livestreams && !self.board.checking.is_empty())
            || (self.tab == Tab::Livestreams && !self.board.waiting.is_empty())
            || (self.tab == Tab::Posts && !p.board.waiting.is_empty())
            || (p.add_choice().is_some() && p.board.cfg.sites.iter().all(|x| x.accounts.is_empty()))
            || (self.tab == Tab::Livestreams && self.settings.streamers.is_empty())
    }

    /// True when pulsing and glowing animations run.
    pub(in crate::gui) fn animations_active(&self) -> bool {
        self.display_prefs.animations
    }

    /// The 0..1 pulse level; a steady mid value while animations are off.
    pub(in crate::gui) fn pulse(&self) -> f32 {
        if self.animations_active() { skin::pulse(self.phase) } else { skin::STEADY_PULSE }
    }

    /// True while a warning chip shows for a streamer whose site has Flash on for that chip's kind.
    pub(super) fn monitor_alert(&self) -> bool {
        self.settings.streamers.iter().any(|st| self.flash_chip_shows(st))
    }

    /// True when flash picked by `on` is set for the streamer's site; also true when the site is unknown.
    pub(super) fn flash_on(&self, streamer_id: StreamerId, on: impl Fn(&Site) -> bool) -> bool {
        let st = self.settings.streamers.iter().find(|st| st.id == streamer_id);
        st.and_then(|st| self.settings.sites.iter().find(|x| x.id == st.site_id)).is_none_or(on)
    }

    /// True when a warning chip of the streamer is showing and its kind has Flash on.
    pub(super) fn flash_chip_shows(&self, st: &Streamer) -> bool {
        let w = self.warns(st.id);
        (self.stall_count(st.id) > 0 && self.flash_on(st.id, |x| x.warnings.flash_stalled))
            || (self.shown_restarts(st) > 0 && self.flash_on(st.id, |x| x.warnings.flash_restarts))
            || (w.interrupts > 0 && self.flash_on(st.id, |x| x.warnings.flash_interrupts))
            || (w.errors > 0 && self.flash_on(st.id, |x| x.warnings.flash_errors))
    }

    /// True when at least one STALLED, RESTARTED, INTERRUPT or ERROR chip is showing.
    pub(super) fn any_warning_chip(&self) -> bool {
        self.settings.streamers.iter().any(|st| self.any_chip_shows(st))
    }

    /// The recording of the streamer whose file is confirmed and can be opened.
    pub(super) fn openable_recording(&self, id: StreamerId) -> Option<RecorderId> {
        self.processes.values().find(|p| p.streamer_id == id && self.recording_openable(p.id)).map(|p| p.id)
    }

    /// True when the streamer's STALLED chip is showing and one of its recordings is stalled now.
    pub(super) fn streamer_stalled(&self, id: StreamerId) -> bool {
        self.processes.values().any(|p| p.streamer_id == id && self.recording_stalled(p.id))
    }

    /// Row tint: red while a recording is stalled, else yellow while a warning chip shows; each needs its kind's Flash on.
    pub(super) fn row_tint(&self, s: Skin, st: &Streamer) -> Option<Color> {
        if self.streamer_stalled(st.id) && self.flash_on(st.id, |x| x.warnings.flash_stalled) {
            Some(s.danger)
        } else if self.flash_chip_shows(st) {
            Some(s.warn)
        } else {
            None
        }
    }

    /// True when any of the streamer's warning chips is showing.
    pub(super) fn any_chip_shows(&self, st: &Streamer) -> bool {
        let w = self.warns(st.id);
        self.stall_count(st.id) > 0 || self.shown_restarts(st) > 0 || w.interrupts > 0 || w.errors > 0
    }

    /// Seconds the streamer has been live; only while the checker reports it live.
    pub(super) fn live_for(&self, id: StreamerId, status: StreamerStatus) -> Option<u64> {
        if !status.live {
            return None;
        }
        self.board.live_since.get(&id).map(|t| self.now.saturating_sub(*t))
    }

    /// The skip notice for a streamer: skipping while live, then a countdown to re-enabling once offline.
    pub(super) fn skip_message(&self, st: &Streamer, status: StreamerStatus) -> Option<String> {
        if !self.board.skipping.contains(&st.id) {
            return None;
        }
        let ends_at = self.board.last_live.get(&st.id).copied().zip(self.settings.sites.iter().find(|x| x.id == st.site_id));
        match ends_at {
            Some((last, site)) if !status.live => {
                let left = (last + site.end_after_or_default().saturating_mul(60)).saturating_sub(self.now);
                Some(format!("Enabling in {:02}:{:02}", left / 60, left % 60))
            }
            _ => Some("Skipping current stream...".to_string()),
        }
    }

    /// Seconds since the streamer was last seen live; hidden while live or when unknown.
    pub(super) fn last_live_ago(&self, id: StreamerId, status: StreamerStatus) -> Option<u64> {
        if status.live {
            return None;
        }
        self.board.last_live.get(&id).map(|t| self.now.saturating_sub(*t))
    }
}
