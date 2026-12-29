//! Recording control: the loaded settings, the live state of the streamers and every decision about
//! recording them. It reaches the engine and the front ends, and nothing else in the policy layer:
//! not Posts, the updater or the web server.
//!
//! It owns the settings because every decision here reads them; `Policy` edits them through it.

use super::*;

mod on_background;
mod on_engine;
mod on_notify;
mod on_parts;
mod on_recording;

pub(super) struct Recording {
    pub(super) settings: Settings,
    pub(super) engine: EngineClient,
    pub(super) events: UnboundedSender<PolicyEvent>,
    pub(super) live: LiveTracker,
    pub(super) files: FileTracker,
    pub(super) chips: Chips,
    pub(super) recorders: RecorderTracking,
    pub(super) notifier: Notifier,
    pub(super) jobs: JobChannels,
    /// Latest status the engine reported for each streamer.
    pub(super) statuses: HashMap<StreamerId, StreamerStatus>,
    /// Live streamers whose recording is held back by an intro delay.
    pub(super) waiting: HashSet<StreamerId>,
    /// Set once the engine has been told to shut down, so no new recordings are prepared.
    pub(super) shutting_down: bool,
    pub(super) evictions: Evictions,
    pub(super) parts: PartsState,
    /// Arms against each recording's probed quality and finds higher qualities worth restarting for.
    pub(super) quality: QualityTracker,
    /// Arms and schedules the quick re-check after a confirmed recording ends.
    pub(super) quick: QuickChecks,
}

impl Recording {
    pub(super) fn new(settings: Settings, engine: EngineClient, events: UnboundedSender<PolicyEvent>, jobs: JobChannels) -> Self {
        let live = LiveTracker::load(&settings, now_secs());
        Self {
            settings,
            engine,
            events,
            live,
            files: FileTracker::default(),
            chips: Chips::default(),
            recorders: RecorderTracking::default(),
            notifier: Notifier::default(),
            jobs,
            statuses: HashMap::new(),
            waiting: HashSet::new(),
            shutting_down: false,
            evictions: Evictions::default(),
            parts: PartsState::default(),
            quality: QualityTracker::default(),
            quick: QuickChecks::default(),
        }
    }

    /// The site a streamer belongs to.
    pub(super) fn site_of(&self, streamer_id: StreamerId) -> Option<&Site> {
        let site_id = self.settings.streamers.iter().find(|s| s.id == streamer_id)?.site_id;
        self.settings.sites.iter().find(|s| s.id == site_id)
    }

    /// A streamer's name, or blank when it is unknown.
    pub(super) fn streamer_name(&self, id: StreamerId) -> String {
        self.settings.streamers.iter().find(|s| s.id == id).map(|s| s.name.clone()).unwrap_or_default()
    }

    pub(super) fn emit(&self, ev: PolicyEvent) {
        if let PolicyEvent::Log(line) | PolicyEvent::Engine(Event::Log(line)) = &ev {
            uilog::append(line);
        }
        let _ = self.events.send(ev);
    }

    pub(super) fn emit_settings(&self) {
        self.emit(PolicyEvent::Settings(self.settings.without_disabled()));
    }

    pub(super) fn log(&self, msg: impl Into<String>) {
        self.emit(PolicyEvent::Log(msg.into()));
    }

    /// Writes an enabled/disabled marker to a streamer's log files for each toggled stream with a running recorder.
    pub(super) fn mark_log_toggles(&self, id: StreamerId, old: &StreamerOptions, new: &StreamerOptions) {
        let Some(streamer) = self.settings.streamers.iter().find(|s| s.id == id) else { return };
        let Some(site) = self.settings.sites.iter().find(|s| s.id == streamer.site_id) else { return };
        let pids: Vec<u32> = self.recorders.pids_of(id);
        let streams = [("stdout", old.log_stdout, new.log_stdout), ("stderr", old.log_stderr, new.log_stderr)];
        for (kind, _, now) in streams.into_iter().filter(|(_, was, now)| was != now) {
            let path = logfile::stream_path(&site.name, &streamer.name, kind);
            for pid in &pids {
                let text = if now { format!("logging enabled (pid {pid})") } else { "logging disabled".to_string() };
                logfile::line(&path, &text);
            }
        }
    }

    /// Writes the config files; returns false (and logs) if the write failed.
    pub(super) fn save(&self) -> bool {
        match settings::save(&self.settings) {
            Ok(()) => true,
            Err(e) => {
                self.log(format!("failed to save settings: {e}"));
                false
            }
        }
    }

    /// Switches a streamer on or off in memory, releasing its recording state when switched off; false if it is unknown.
    pub(super) fn apply_enabled(&mut self, id: StreamerId, enabled: bool) -> bool {
        let Some(s) = self.settings.streamers.iter_mut().find(|s| s.id == id) else {
            return false;
        };
        s.enabled = enabled;
        if !enabled {
            self.notifier.gate.take_held(id);
        } else if self.live.unskip(id) {
            self.flush_live();
        }
        true
    }

    /// Saves the config files, tells the engine to reload them, pushes a snapshot and re-applies recording decisions.
    pub(super) fn commit(&mut self) {
        if self.save() {
            self.engine.send(Command::Reload(Box::new(self.settings.clone())));
            self.sync_overrides();
        }
        self.emit_settings();
        self.reconcile_all();
    }

}

/// The streamer's site auto-clear time for warnings, in minutes; 0 when the site is unknown.
fn warning_clear_minutes(settings: &Settings, id: StreamerId) -> u64 {
    let site_id = settings.streamers.iter().find(|s| s.id == id).map(|s| s.site_id);
    site_id.and_then(|sid| settings.sites.iter().find(|s| s.id == sid)).map_or(0, |s| s.warning_clear_or_default())
}

/// The site's output folder, or the global one when the site has none.
pub(super) fn output_dir(settings: &Settings, site_id: SiteId) -> &str {
    let site_dir = settings.sites.iter().find(|s| s.id == site_id).map_or("", |s| s.recording.output_dir.as_str());
    layout::base_dir(site_dir, &settings.default_output_dir)
}
