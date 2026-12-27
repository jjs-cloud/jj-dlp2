//! One-time changes to stored settings, run at launch.
//!
//! There are three separate things here and elsewhere:
//! - data older files lack is filled in at every launch (`resets/backfill.rs`);
//! - a new default for existing users is an entry in `resets/table.rs`, applied once;
//! - a reset the user asks for is handled by the screen that offers it, not here.

use crate::disabled;
use crate::policy::update;
use crate::posts;
use crate::prefs;
pub use crate::reset_rules::*;
use crate::settings;
mod appliers;
mod backfill;
mod table;
use appliers::{reset_disabled, reset_posts, reset_settings, reset_update};
use backfill::backfill_site_keys;
use table::{CONFIG_REV, RESETS};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Serialize, Deserialize)]
struct RevFile {
    config_rev: u32,
}

fn rev_path() -> PathBuf {
    settings::config_dir().join("config_rev.json")
}

fn read_rev() -> Option<u32> {
    let text = std::fs::read_to_string(rev_path()).ok()?;
    serde_json::from_str::<RevFile>(&text).ok().map(|f| f.config_rev)
}

fn write_rev(rev: u32) -> std::io::Result<()> {
    std::fs::create_dir_all(settings::config_dir())?;
    let json = serde_json::to_string_pretty(&RevFile { config_rev: rev }).map_err(std::io::Error::other)?;
    std::fs::write(rev_path(), json)
}

static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Returns and clears the log lines left by `run`.
pub fn take_log() -> Vec<String> {
    std::mem::take(&mut *LOG.lock().unwrap())
}

fn failed(log: &mut Vec<String>, ok: &mut bool, what: &str, e: std::io::Error) {
    log.push(format!("config reset: cannot save {what} ({e}); will retry next launch"));
    *ok = false;
}

/// Applies the pending resets and returns their log lines plus whether every write succeeded.
fn apply(pending: &[&Reset]) -> (Vec<String>, bool) {
    let (mut log, mut ok) = (Vec::new(), true);
    if let Ok(mut s) = settings::try_load() {
        let before = s.clone();
        let lines = reset_settings(&mut s, pending);
        let saved = if s != before { settings::save(&s) } else { Ok(()) };
        match saved {
            Ok(()) => log.extend(lines),
            Err(e) => failed(&mut log, &mut ok, "settings", e),
        }
    }
    if let Some(mut cfg) = posts::read_config_quiet() {
        let before = cfg.clone();
        let lines = reset_posts(&mut cfg, pending);
        let saved = if cfg != before { posts::write_config_now(&cfg) } else { Ok(()) };
        match saved {
            Ok(()) => log.extend(lines),
            Err(e) => failed(&mut log, &mut ok, "posts.json", e),
        }
    }
    let mut cfg = update::load_config();
    let before = cfg;
    let lines = reset_update(&mut cfg, pending);
    let saved = if cfg != before { update::save_config(&cfg) } else { Ok(()) };
    match saved {
        Ok(()) => log.extend(lines),
        Err(e) => failed(&mut log, &mut ok, "update.json", e),
    }
    let mut sites = disabled::snapshot();
    let before = sites.clone();
    let lines = reset_disabled(&mut sites, pending);
    let saved = if sites != before { disabled::replace(sites) } else { Ok(()) };
    match saved {
        Ok(()) => log.extend(lines),
        Err(e) => failed(&mut log, &mut ok, "disabled_sites.json", e),
    }
    match prefs::apply_resets(pending) {
        Ok(lines) => log.extend(lines),
        Err(e) => failed(&mut log, &mut ok, "gui.json", e),
    }
    (log, ok)
}

/// Applies resets added since the stored config rev, then stamps the current rev; returns log lines.
fn run_pending() -> Vec<String> {
    let from = match read_rev() {
        Some(rev) => rev,
        None if settings::any_config_exists() => 0,
        None => {
            let _ = write_rev(CONFIG_REV);
            return Vec::new();
        }
    };
    if from >= CONFIG_REV {
        return Vec::new();
    }
    let pending: Vec<&Reset> = RESETS.iter().filter(|r| r.rev > from && r.rev <= CONFIG_REV).collect();
    let (mut log, mut ok) = apply(&pending);
    if ok {
        if let Err(e) = write_rev(CONFIG_REV) {
            failed(&mut log, &mut ok, "config_rev.json", e);
        }
    }
    log
}

/// Keys built-in sites at every launch, then applies the pending resets; call once at startup.
pub fn run() {
    let mut log = backfill_site_keys();
    log.extend(run_pending());
    LOG.lock().unwrap().extend(log);
}

#[cfg(test)]
mod tests;
