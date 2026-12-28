//! Edits to the saved sites, streamers and their order.
//!
//! Plain functions on `Settings`: saving, reloading the engine and re-deciding what to record stay with
//! the caller.

use crate::api::{Settings, Site, SiteId, Streamer, StreamerId, StreamerOptions};
use crate::sites::{build_url, key_for_name, new_site, retarget_streamers, Preset};
use std::collections::HashSet;

fn alloc_id(s: &mut Settings) -> u64 {
    let id = s.next_id;
    s.next_id += 1;
    id
}

/// Uses the last meaningful path segment of a URL as a display name.
fn derive_name(url: &str) -> String {
    let trimmed = url.trim_end_matches('/');
    let mut segs: Vec<&str> = trimmed.split('/').collect();
    while segs.len() > 3 && matches!(segs.last(), Some(&"live") | Some(&"streams")) {
        segs.pop();
    }
    let last = segs.last().copied().unwrap_or(url);
    last.trim_start_matches('@').split(['?', '#']).next().unwrap_or(last).to_string()
}

/// Adds `site` under the next free id, keyed when it is named like a built-in site.
pub(crate) fn add_site(s: &mut Settings, site: Site) {
    let id = alloc_id(s);
    let mut site = site.with_id(id);
    site.site_key = key_for_name(&site.name);
    s.sites.push(site);
}

/// Replaces the site with `site`'s id and moves its streamers to a changed URL template; false when it is unknown.
pub(crate) fn update_site(s: &mut Settings, site: Site) -> bool {
    let Some(slot) = s.sites.iter_mut().find(|x| x.id == site.id) else { return false };
    let site_key = if slot.site_key.is_empty() { key_for_name(&site.name) } else { slot.site_key.clone() };
    let old_template = slot.url_template.clone();
    *slot = Site { site_key, ..site };
    retarget_streamers(&mut s.streamers, slot, &old_template);
    true
}

/// Removes a custom site with all its streamers; built-in and unknown sites are kept and give false.
pub(crate) fn remove_site(s: &mut Settings, id: SiteId) -> bool {
    if !s.sites.iter().any(|x| x.id == id && x.key().is_none()) {
        return false;
    }
    s.streamers.retain(|x| x.site_id != id);
    s.sites.retain(|x| x.id != id);
    true
}

/// Swaps two sites in the saved list; false when either is unknown.
pub(crate) fn swap_sites(s: &mut Settings, a: SiteId, b: SiteId) -> bool {
    let (Some(i), Some(j)) = (s.sites.iter().position(|x| x.id == a), s.sites.iter().position(|x| x.id == b)) else {
        return false;
    };
    s.sites.swap(i, j);
    true
}

/// The id of the built-in site of `preset`, adding the site first when it is missing; true when it was added.
pub(crate) fn preset_site(s: &mut Settings, preset: Preset) -> (SiteId, bool) {
    let key = preset.site_key().map(|k| k.slug()).unwrap_or_default();
    if let Some(found) = s.sites.iter().find(|x| !key.is_empty() && x.site_key == key) {
        return (found.id, false);
    }
    let id = alloc_id(s);
    s.sites.push(Site { site_key: key.to_string(), ..new_site(preset).with_id(id) });
    (id, true)
}

/// Why a streamer was not added. `Display` gives the log line; it is empty when there is nothing to say.
#[derive(Debug, PartialEq)]
pub(crate) enum NotAdded {
    UnknownSite,
    BlankUsername,
    NoUrlTemplate { site: String },
    AlreadyMonitored { url: String },
}

impl std::fmt::Display for NotAdded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NotAdded::UnknownSite | NotAdded::BlankUsername => Ok(()),
            NotAdded::NoUrlTemplate { site } => write!(f, "Set a URL template for {site} before adding streamers"),
            NotAdded::AlreadyMonitored { url } => write!(f, "{url} is already monitored"),
        }
    }
}

/// Adds an enabled streamer to a site and returns its name; a blank `name` uses the one in its URL.
pub(crate) fn add_streamer(s: &mut Settings, site_id: SiteId, name: &str, username: &str) -> Result<String, NotAdded> {
    let username = username.to_lowercase();
    let Some(site) = s.sites.iter().find(|x| x.id == site_id) else {
        return Err(NotAdded::UnknownSite);
    };
    if username.trim().trim_start_matches('@').is_empty() {
        return Err(NotAdded::BlankUsername);
    }
    if site.url_template.trim().is_empty() {
        return Err(NotAdded::NoUrlTemplate { site: site.name.clone() });
    }
    let url = build_url(&site.url_template, &username);
    let priority = site.checking.new_priority;
    if s.streamers.iter().any(|x| x.site_id == site_id && x.url == url) {
        return Err(NotAdded::AlreadyMonitored { url });
    }
    let name = if name.trim().is_empty() { derive_name(&url) } else { name.trim().to_string() };
    let id = alloc_id(s);
    let options = StreamerOptions { priority, log_stdout: s.log_new, log_stderr: s.log_new, ..StreamerOptions::default() };
    s.streamers.push(Streamer { id, site_id, name: name.clone(), url, enabled: true, options, schedule_runs: Default::default() });
    Ok(name)
}

/// Removes a streamer and returns its name; `None` when it is unknown.
pub(crate) fn remove_streamer(s: &mut Settings, id: StreamerId) -> Option<String> {
    let at = s.streamers.iter().position(|x| x.id == id)?;
    Some(s.streamers.remove(at).name)
}

/// Saves a streamer's options, keeping its always-record flag (owned by the priority order).
/// Returns the old and new options; `None` when it is unknown.
pub(crate) fn set_options(s: &mut Settings, id: StreamerId, options: StreamerOptions) -> Option<(StreamerOptions, StreamerOptions)> {
    let streamer = s.streamers.iter_mut().find(|x| x.id == id)?;
    let options = StreamerOptions { always_record: streamer.options.always_record, ..options };
    let old = std::mem::replace(&mut streamer.options, options.clone());
    Some((old, options))
}

/// Renames a streamer; a blank name uses the one in its URL. False when it is unknown.
pub(crate) fn set_name(s: &mut Settings, id: StreamerId, name: &str) -> bool {
    let Some(streamer) = s.streamers.iter_mut().find(|x| x.id == id) else { return false };
    let name = name.trim();
    streamer.name = if name.is_empty() { derive_name(&streamer.url) } else { name.to_string() };
    true
}

/// Saves the priority order (highest first), the always-record streamers and the recording limit.
pub(crate) fn set_priority(s: &mut Settings, order: &[StreamerId], always: &HashSet<StreamerId>, max: Option<u32>) {
    let rank = |id: StreamerId| order.iter().position(|o| *o == id).unwrap_or(usize::MAX);
    s.streamers.sort_by_key(|x| rank(x.id));
    for streamer in &mut s.streamers {
        streamer.options.always_record = always.contains(&streamer.id);
    }
    s.max_recordings = max.filter(|m| *m > 0);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> Settings {
        let mut s = crate::settings::default_settings();
        s.sites.clear();
        s.streamers.clear();
        add_site(&mut s, Site { name: "Mine".into(), url_template: "https://x.test/{username}".into(), ..new_site(Preset::Blank) });
        s
    }

    #[test]
    fn derive_name_uses_last_segment() {
        assert_eq!(derive_name("https://www.youtube.com/@someone/live"), "someone");
        assert_eq!(derive_name("https://www.twitch.tv/name/"), "name");
    }

    #[test]
    fn a_streamer_is_added_once() {
        let mut s = settings();
        let site = s.sites[0].id;
        assert_eq!(add_streamer(&mut s, site, "", "@Ash"), Ok("ash".to_string()));
        assert_eq!(
            add_streamer(&mut s, site, "", "ash"),
            Err(NotAdded::AlreadyMonitored { url: "https://x.test/ash".to_string() })
        );
        assert_eq!(add_streamer(&mut s, site, "", " @ "), Err(NotAdded::BlankUsername));
        assert_eq!(s.streamers.len(), 1);
    }

    #[test]
    fn removing_a_custom_site_takes_its_streamers() {
        let mut s = settings();
        let site = s.sites[0].id;
        assert!(add_streamer(&mut s, site, "", "ash").is_ok());
        assert!(remove_site(&mut s, site));
        assert!(s.sites.is_empty() && s.streamers.is_empty());
        assert!(!remove_site(&mut s, site));
    }

    #[test]
    fn a_changed_template_moves_the_streamers() {
        let mut s = settings();
        let id = s.sites[0].id;
        assert!(add_streamer(&mut s, id, "", "ash").is_ok());
        let site = Site { url_template: "https://y.test/{username}".into(), ..s.sites[0].clone() };
        assert!(update_site(&mut s, site));
        assert_eq!(s.streamers[0].url, "https://y.test/ash");
    }

    #[test]
    fn a_preset_site_is_added_once() {
        let mut s = settings();
        let (first, created) = preset_site(&mut s, Preset::Twitch);
        assert!(created);
        assert_eq!(preset_site(&mut s, Preset::Twitch), (first, false));
    }
}
