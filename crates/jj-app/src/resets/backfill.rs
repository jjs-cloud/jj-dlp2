//! Fills in data that older settings files lack. Unlike a default change, this is not tied to a revision.

use super::failed;
use crate::api::Site;
use crate::posts::{self, PostSite};
use crate::settings;
use crate::sites::key_for_name;

/// Sets `site_key` on Livestreams sites that have none and are named like a built-in site; returns log lines.
pub(super) fn backfill_live(sites: &mut [Site]) -> Vec<String> {
    let mut log = Vec::new();
    for site in sites.iter_mut().filter(|s| s.site_key.is_empty()) {
        let key = key_for_name(&site.name);
        if !key.is_empty() {
            log.push(format!("site '{}' site_key set: {key}", site.name));
            site.site_key = key;
        }
    }
    log
}

/// Sets `site_key` on Posts sites that have none and are named like a built-in site; returns log lines.
pub(super) fn backfill_posts(sites: &mut [PostSite]) -> Vec<String> {
    let mut log = Vec::new();
    for site in sites.iter_mut().filter(|s| s.site_key.is_empty()) {
        let key = posts::key_for_name(&site.name);
        if !key.is_empty() {
            log.push(format!("posts site '{}' site_key set: {key}", site.name));
            site.site_key = key;
        }
    }
    log
}

/// Keys every unkeyed site named like a built-in site and saves only if something changed; returns log lines.
pub(super) fn backfill_site_keys() -> Vec<String> {
    let (mut log, mut ok) = (Vec::new(), true);
    if let Ok(mut s) = settings::try_load() {
        let lines = backfill_live(&mut s.sites);
        if !lines.is_empty() {
            match settings::save(&s) {
                Ok(()) => log.extend(lines),
                Err(e) => failed(&mut log, &mut ok, "sites.json", e),
            }
        }
    }
    if let Some(mut cfg) = posts::read_config_quiet() {
        let lines = backfill_posts(&mut cfg.sites);
        if !lines.is_empty() {
            match posts::write_config_now(&cfg) {
                Ok(()) => log.extend(lines),
                Err(e) => failed(&mut log, &mut ok, "posts.json", e),
            }
        }
    }
    log
}
