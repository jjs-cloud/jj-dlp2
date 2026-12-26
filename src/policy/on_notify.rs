//! Notifications and the warning, stall and restart chips.

use super::*;

impl Policy {
    /// The streamer and site when notifications of `kind` are on for the streamer.
    pub(super) fn notify_target(&self, id: StreamerId, kind: Kind) -> Option<(Streamer, Site)> {
        if self.settings.notifications.disable_notifications {
            return None;
        }
        let st = self.settings.streamers.iter().find(|s| s.id == id)?;
        let site = self.site_of(id)?;
        let kind_on = match kind {
            Kind::Live => site.alerts.notify_live,
            Kind::Stalled => site.alerts.notify_stalled,
            Kind::Restarted => site.alerts.notify_restarted,
            Kind::Interrupt => site.alerts.notify_interrupts,
            Kind::Error => site.alerts.notify_errors,
        };
        (st.options.notify.unwrap_or(site.alerts.notify) && kind_on).then(|| (st.clone(), site.clone()))
    }

    /// Notifies about a streamer unless it is off or cooling down; a live notification says why it isn't recording, or waits for confirmed growth.
    pub(super) fn notify_event(&mut self, id: StreamerId, kind: Kind, restarts: u32) {
        let Some((st, site)) = self.notify_target(id, kind) else { return };
        let now = Instant::now();
        let cooldown = Duration::from_secs(site.notify_cooldown_or_default().saturating_mul(60));
        if !self.gate.ready(id, kind, cooldown, now) {
            return;
        }
        let mut live = LiveStatus::Unconfirmed;
        let mut evicted = Vec::new();
        if kind == Kind::Live {
            if let Decision::NotRecording(reason) = self.decision_for(&st) {
                live = LiveStatus::NotRecording(reason);
                if reason.defers_notice() {
                    self.gate.defer(id);
                }
            } else {
                evicted = self.evicted_by(id);
                if site.alerts.notify_confirmed {
                    self.evictions.notes.insert(id, evicted);
                    self.gate.hold(id);
                    return;
                }
            }
        }
        self.send_notification(&st, &site, kind, restarts, live, &evicted, now);
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn send_notification(&mut self, st: &Streamer, site: &Site, kind: Kind, restarts: u32, live: LiveStatus, evicted: &[String], now: Instant) {
        let targets = Targets {
            desktop_timeout_secs: site.alerts.notify_desktop.then(|| site.notify_timeout_or_default()),
            ntfy_topic: if site.alerts.notify_ntfy { notify::effective_topic(&site.alerts.ntfy_topic, &self.settings.notifications.ntfy_topic) } else { None },
        };
        if targets.is_empty() {
            return;
        }
        self.gate.mark_sent(st.id, kind, now);
        let msg = match kind {
            Kind::Live => Message {
                title: format!("{} is live", st.name),
                body: notify::live_body(live, &site.name, evicted),
                click: Some(st.url.clone()),
            },
            Kind::Stalled => Message {
                title: format!("{}: recording stalled", st.name),
                body: format!("{}: the recording file is missing or has stopped growing", site.name),
                click: Some(st.url.clone()),
            },
            Kind::Restarted => Message {
                title: format!("{}: recording restarted", st.name),
                body: format!("{}: restarted {restarts} time(s)", site.name),
                click: Some(st.url.clone()),
            },
            Kind::Interrupt => Message {
                title: format!("{}: recording interrupted", st.name),
                body: format!("{}: the recorder output matched an interrupt pattern", site.name),
                click: Some(st.url.clone()),
            },
            Kind::Error => Message {
                title: format!("{}: recording error", st.name),
                body: format!("{}: the recorder output matched an error pattern", site.name),
                click: Some(st.url.clone()),
            },
        };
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
        let now = Instant::now();
        let settings = &self.settings;
        self.restarts.expire(now, |id| warning_clear_minutes(settings, id));
        self.warnings.expire(now, |id| warning_clear_minutes(settings, id));
        self.stall.chips.expire(now, |id| warning_clear_minutes(settings, id));
        self.flush_restarts();
        self.flush_warnings();
        self.flush_stalls();
    }

    pub(super) fn flush_stalls(&mut self) {
        if self.stall.chips.take_dirty() {
            self.emit_stalls();
        }
    }

    pub(super) fn emit_stalls(&self) {
        self.emit(PolicyEvent::Stalls(self.stall.chips.counts()));
    }

    pub(super) fn flush_restarts(&mut self) {
        if self.restarts.take_dirty() {
            self.emit_restarts();
        }
    }

    pub(super) fn emit_restarts(&self) {
        self.emit(PolicyEvent::Restarts(self.restarts.counts()));
    }

    pub(super) fn flush_warnings(&mut self) {
        if self.warnings.take_dirty() {
            self.emit_warnings();
        }
    }

    pub(super) fn emit_warnings(&self) {
        self.emit(PolicyEvent::Warnings(self.warnings.chip_counts()));
    }
}
