//! The live state of streamers and sites as the policy layer reports it. Every front end keeps one and
//! feeds it the event stream, so they all read the events the same way.

use super::{PolicyEvent, Warnings};
use crate::api::{CheckPriority, Event, Quality, Settings, SiteId, StreamerId, StreamerStatus};
use std::collections::{HashMap, HashSet};

/// The latest check of a site.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SiteCheck {
    pub at: u64,
    pub ok: bool,
    pub problem: Option<String>,
}

#[derive(Debug, Default)]
pub struct Board {
    pub statuses: HashMap<StreamerId, StreamerStatus>,
    /// Streamers a checker is on right now.
    pub checking: HashSet<StreamerId>,
    /// The group that has the website's turn, for each priority check group that is waiting for it.
    pub waiting: HashMap<(SiteId, CheckPriority), String>,
    pub checks: HashMap<SiteId, SiteCheck>,
    pub issues: HashMap<StreamerId, String>,
    pub live_since: HashMap<StreamerId, u64>,
    pub last_live: HashMap<StreamerId, u64>,
    pub skipping: HashSet<StreamerId>,
    pub resolutions: HashMap<StreamerId, Quality>,
    pub restarts: HashMap<StreamerId, u32>,
    pub stalls: HashMap<StreamerId, u32>,
    pub warnings: HashMap<StreamerId, Warnings>,
}

impl Board {
    /// Takes in what `ev` says about a streamer or a site; other events are ignored.
    pub fn apply(&mut self, ev: &PolicyEvent) {
        match ev {
            PolicyEvent::Settings(s) => self.prune(s),
            PolicyEvent::LiveSince(map) => self.live_since = map.clone(),
            PolicyEvent::LastLive(map) => self.last_live = map.clone(),
            PolicyEvent::Skipping(set) => self.skipping = set.clone(),
            PolicyEvent::Resolution(id, quality) => match quality {
                Some(q) => {
                    self.resolutions.insert(*id, *q);
                }
                None => {
                    self.resolutions.remove(id);
                }
            },
            PolicyEvent::Restarts(map) => self.restarts = map.clone(),
            PolicyEvent::Stalls(map) => self.stalls = map.clone(),
            PolicyEvent::Warnings(map) => self.warnings = map.clone(),
            PolicyEvent::Engine(Event::StreamerStatus { id, status }) => {
                self.statuses.insert(*id, *status);
            }
            PolicyEvent::Engine(Event::SiteChecked { id, at, ok, problem }) => {
                self.checks.insert(*id, SiteCheck { at: *at, ok: *ok, problem: problem.clone() });
            }
            PolicyEvent::Engine(Event::StreamerIssue { id, issue }) => match issue {
                Some(text) => {
                    self.issues.insert(*id, text.clone());
                }
                None => {
                    self.issues.remove(id);
                }
            },
            PolicyEvent::Engine(Event::Checking(ids)) => self.checking = ids.iter().copied().collect(),
            PolicyEvent::Engine(Event::Waiting(groups)) => {
                self.waiting = groups.iter().map(|g| ((g.site_id, g.priority), g.holder.clone())).collect();
            }
            _ => {}
        }
    }

    /// Forgets the sites and streamers that are no longer in `s`.
    fn prune(&mut self, s: &Settings) {
        let streamers: HashSet<StreamerId> = s.streamers.iter().map(|x| x.id).collect();
        let sites: HashSet<SiteId> = s.sites.iter().map(|x| x.id).collect();
        self.statuses.retain(|id, _| streamers.contains(id));
        self.checking.retain(|id| streamers.contains(id));
        self.issues.retain(|id, _| streamers.contains(id));
        self.waiting.retain(|(site, _), _| sites.contains(site));
        self.checks.retain(|id, _| sites.contains(id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_issue_is_set_and_then_cleared() {
        let mut board = Board::default();
        board.apply(&PolicyEvent::Engine(Event::StreamerIssue { id: 3, issue: Some("blocked".into()) }));
        assert_eq!(board.issues.get(&3).map(String::as_str), Some("blocked"));
        board.apply(&PolicyEvent::Engine(Event::StreamerIssue { id: 3, issue: None }));
        assert!(board.issues.is_empty());
    }

    #[test]
    fn settings_drop_what_they_no_longer_hold() {
        let mut board = Board::default();
        board.apply(&PolicyEvent::Engine(Event::SiteChecked { id: 9, at: 1, ok: true, problem: None }));
        board.apply(&PolicyEvent::Engine(Event::Checking(vec![4])));
        let mut settings = crate::settings::default_settings();
        settings.sites.clear();
        settings.streamers.clear();
        board.apply(&PolicyEvent::Settings(settings));
        assert!(board.checks.is_empty() && board.checking.is_empty());
    }

    #[test]
    fn a_resolution_is_removed_with_none() {
        let mut board = Board::default();
        board.apply(&PolicyEvent::Resolution(2, Some(Quality::new(1280, 720, None))));
        assert!(board.resolutions.contains_key(&2));
        board.apply(&PolicyEvent::Resolution(2, None));
        assert!(board.resolutions.is_empty());
    }
}
