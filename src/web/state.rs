//! The live view of settings, statuses and log lines that the web page reads.

use crate::api::{Event, Settings, SiteId, StreamerId, StreamerStatus};
use crate::policy::PolicyEvent;
use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, MutexGuard};

/// Most log lines kept for the page.
pub const LOG_LINES: usize = 100;

pub struct SiteInfo {
    pub id: SiteId,
    pub name: String,
    pub url_template: String,
}

pub struct StreamerInfo {
    pub id: StreamerId,
    pub site_id: SiteId,
    pub name: String,
    pub url: String,
    pub enabled: bool,
}

#[derive(Default)]
pub struct Snapshot {
    pub sites: Vec<SiteInfo>,
    pub streamers: Vec<StreamerInfo>,
    pub statuses: HashMap<StreamerId, StreamerStatus>,
    pub live_since: HashMap<StreamerId, u64>,
    pub log: VecDeque<String>,
}

impl Snapshot {
    fn set_settings(&mut self, s: &Settings) {
        self.sites = s
            .sites
            .iter()
            .map(|x| SiteInfo { id: x.id, name: x.name.clone(), url_template: x.url_template.clone() })
            .collect();
        self.streamers = s
            .streamers
            .iter()
            .map(|x| StreamerInfo { id: x.id, site_id: x.site_id, name: x.name.clone(), url: x.url.clone(), enabled: x.enabled })
            .collect();
    }

    /// Appends a log line; `stamp` prefixes the current time (history lines already carry one).
    fn push_log(&mut self, line: &str, stamp: bool) {
        if stamp {
            self.log.push_back(format!("{}  {line}", crate::engine::logfile::stamp()));
        } else {
            self.log.push_back(line.to_string());
        }
        while self.log.len() > LOG_LINES {
            self.log.pop_front();
        }
    }
}

/// The snapshot behind a lock, shared by the policy thread and the web threads.
#[derive(Default)]
pub struct Shared(Mutex<Snapshot>);

impl Shared {
    pub fn lock(&self) -> MutexGuard<'_, Snapshot> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Replaces the sites and streamers.
    pub fn set_settings(&self, s: &Settings) {
        self.lock().set_settings(s);
    }

    /// Applies one policy event to the snapshot.
    pub fn observe(&self, ev: &PolicyEvent) {
        match ev {
            PolicyEvent::Settings(s) => self.lock().set_settings(s),
            PolicyEvent::Engine(Event::StreamerStatus { id, status }) => {
                self.lock().statuses.insert(*id, *status);
            }
            PolicyEvent::Engine(Event::Log(line)) | PolicyEvent::Log(line) => self.lock().push_log(line, true),
            PolicyEvent::LogHistory(lines) => {
                let mut g = self.lock();
                for line in lines {
                    g.push_log(line, false);
                }
            }
            PolicyEvent::LiveSince(map) => self.lock().live_since = map.clone(),
            _ => {}
        }
    }
}
