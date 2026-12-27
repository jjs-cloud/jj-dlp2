//! Notifications and the warning, stall and restart chips.

use super::notifier::{live_plan, LivePlan};
use super::*;

impl Policy {
    /// The streamer and site when notifications of `kind` are on for the streamer.
    pub(super) fn notify_target(&self, id: StreamerId, kind: Kind) -> Option<(Streamer, Site)> {
        if self.settings.notifications.disable_notifications {
            return None;
        }
        let st = self.settings.streamers.iter().find(|s| s.id == id)?;
        let site = self.site_of(id)?;
        notifier::wanted(st, site, kind).then(|| (st.clone(), site.clone()))
    }

    /// Notifies about a streamer unless it is off or cooling down; a live notification says why it isn't recording, or waits for confirmed growth.
    pub(super) fn notify_event(&mut self, id: StreamerId, kind: Kind, restarts: u32) {
        let Some((st, site)) = self.notify_target(id, kind) else { return };
        let now = Instant::now();
        let cooldown = Duration::from_secs(site.notify_cooldown_or_default().saturating_mul(60));
        if !self.notifier.gate.ready(id, kind, cooldown, now) {
            return;
        }
        let mut live = LiveStatus::Unconfirmed;
        let mut evicted = Vec::new();
        if kind == Kind::Live {
            match live_plan(self.decision_for(&st), site.alerts.notify_confirmed) {
                LivePlan::NotRecording { status, defer } => {
                    live = status;
                    if defer {
                        self.notifier.gate.defer(id);
                    }
                }
                LivePlan::AwaitGrowth => {
                    let evicted = self.evicted_by(id);
                    self.evictions.hold_note(id, evicted);
                    self.notifier.gate.hold(id);
                    return;
                }
                LivePlan::Recording => evicted = self.evicted_by(id),
            }
        }
        self.send_notification(&st, &site, kind, restarts, live, &evicted, now);
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn send_notification(&mut self, st: &Streamer, site: &Site, kind: Kind, restarts: u32, live: LiveStatus, evicted: &[String], now: Instant) {
        let targets = notifier::targets(site, &self.settings.notifications.ntfy_topic);
        if targets.is_empty() {
            return;
        }
        self.notifier.gate.mark_sent(st.id, kind, now);
        let msg = notifier::message(kind, st, site, restarts, live, evicted);
        let folder = self.recording_dir(st.id);
        self.dispatch_notification(msg, targets, false, Some(folder));
    }

    /// Delivers a notification on a blocking thread, adding the free space of `folder`, and logs any failure.
    pub(super) fn dispatch_notification(&self, msg: Message, targets: Targets, test: bool, folder: Option<PathBuf>) {
        if cfg!(test) {
            return;
        }
        let events = self.events.clone();
        tokio::task::spawn_blocking(move || {
            let msg = match folder {
                Some(folder) => notify::with_disk_space(msg, &folder),
                None => msg,
            };
            for line in notify::deliver(&msg, &targets, test) {
                uilog::append(&line);
                let _ = events.send(PolicyEvent::Log(line));
            }
        });
    }

    /// Hides restart, interrupt, error and stall chips older than each site's auto-clear time.
    pub(super) fn expire_warnings(&mut self) {
        let settings = &self.settings;
        self.chips.expire(Instant::now(), |id| warning_clear_minutes(settings, id));
        self.flush_chips();
    }

    /// Sends whichever chip counts changed.
    pub(super) fn flush_chips(&mut self) {
        for event in self.chips.changes() {
            self.emit(event);
        }
    }

    pub(super) fn flush_stalls(&mut self) {
        if let Some(event) = self.chips.stalls_change() {
            self.emit(event);
        }
    }

    pub(super) fn flush_restarts(&mut self) {
        if let Some(event) = self.chips.restarts_change() {
            self.emit(event);
        }
    }

    pub(super) fn flush_warnings(&mut self) {
        if let Some(event) = self.chips.warnings_change() {
            self.emit(event);
        }
    }

    pub(super) fn emit_chips(&self) {
        for event in self.chips.events() {
            self.emit(event);
        }
    }
}
