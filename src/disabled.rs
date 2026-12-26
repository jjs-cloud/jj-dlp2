//! The switched-off sites, read at launch from `disabled_sites.json` in the config folder and changed from Settings > General.

use crate::api::{Settings, Site, SiteKey};
use crate::settings::config_dir;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{OnceLock, RwLock};

/// Name of the file in the config folder.
const FILE_NAME: &str = "disabled_sites.json";

/// Which sites are switched off; `true` switches a site off, a site missing from a section uses its default.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DisabledSites {
    /// Livestreams sites by key.
    pub livestreams: BTreeMap<String, bool>,
    /// Posts sites by key.
    pub posts: BTreeMap<String, bool>,
}

/// Whether a Livestreams site starts switched off.
pub fn live_default(_key: SiteKey) -> bool {
    false
}

/// Whether a Posts site starts switched off.
pub fn posts_default(key: SiteKey) -> bool {
    key == SiteKey::Instagram
}

impl DisabledSites {
    /// Every built-in site listed, with its default.
    fn defaults() -> Self {
        Self {
            livestreams: SiteKey::LIVE.iter().map(|&k| (k.slug().to_string(), live_default(k))).collect(),
            posts: SiteKey::POSTS.iter().map(|&k| (k.slug().to_string(), posts_default(k))).collect(),
        }
    }

    pub fn live(&self, key: SiteKey) -> bool {
        self.livestreams.get(key.slug()).copied().unwrap_or_else(|| live_default(key))
    }

    pub fn posts(&self, key: SiteKey) -> bool {
        self.posts.get(key.slug()).copied().unwrap_or_else(|| posts_default(key))
    }

    /// Switches a Livestreams site off or on.
    pub fn set_live(&mut self, key: SiteKey, off: bool) {
        self.livestreams.insert(key.slug().to_string(), off);
    }

    /// Switches a Posts site off or on.
    pub fn set_posts(&mut self, key: SiteKey, off: bool) {
        self.posts.insert(key.slug().to_string(), off);
    }
}

fn path() -> PathBuf {
    config_dir().join(FILE_NAME)
}

/// Reads the file, creating it with the defaults when it is missing; a file that cannot be read uses the defaults and is left alone.
fn load() -> DisabledSites {
    let path = path();
    match std::fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_else(|e| {
            eprintln!("{}: {e}; using the default switched-off sites", path.display());
            DisabledSites::defaults()
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let defaults = DisabledSites::defaults();
            if let Ok(json) = serde_json::to_string_pretty(&defaults) {
                let _ = std::fs::create_dir_all(config_dir());
                let _ = std::fs::write(&path, json + "\n");
            }
            defaults
        }
        Err(e) => {
            eprintln!("{}: {e}; using the default switched-off sites", path.display());
            DisabledSites::defaults()
        }
    }
}

static STATE: OnceLock<RwLock<DisabledSites>> = OnceLock::new();

fn state() -> &'static RwLock<DisabledSites> {
    STATE.get_or_init(|| RwLock::new(load()))
}

fn read() -> DisabledSites {
    state().read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Writes the file; tests never touch disk.
fn save(d: &DisabledSites) -> std::io::Result<()> {
    if cfg!(test) {
        return Ok(());
    }
    let json = serde_json::to_string_pretty(d).map_err(std::io::Error::other)?;
    std::fs::create_dir_all(config_dir())?;
    std::fs::write(path(), json + "\n")
}

/// Reads or creates the file now; call once the config folder is set.
pub fn init() {
    if !cfg!(test) {
        state();
    }
}

/// True when the Livestreams site with this key is switched off; tests keep all sites on.
pub fn live(key: SiteKey) -> bool {
    !cfg!(test) && state().read().unwrap_or_else(|e| e.into_inner()).live(key)
}

/// True when the Posts site with this key is switched off; tests keep all sites on.
pub fn posts(key: SiteKey) -> bool {
    !cfg!(test) && state().read().unwrap_or_else(|e| e.into_inner()).posts(key)
}

/// A copy of the current switches.
pub fn snapshot() -> DisabledSites {
    read()
}

/// Saves `new` and makes it the current switches; nothing changes when the save fails.
pub fn replace(new: DisabledSites) -> std::io::Result<()> {
    save(&new)?;
    *state().write().unwrap_or_else(|e| e.into_inner()) = new;
    Ok(())
}

/// Switches a Livestreams site off or on and saves the file; the switch holds even when the save fails.
pub fn set_live(key: SiteKey, off: bool) -> std::io::Result<()> {
    let mut g = state().write().unwrap_or_else(|e| e.into_inner());
    g.set_live(key, off);
    save(&g)
}

/// Switches a Posts site off or on and saves the file; the switch holds even when the save fails.
pub fn set_posts(key: SiteKey, off: bool) -> std::io::Result<()> {
    let mut g = state().write().unwrap_or_else(|e| e.into_inner());
    g.set_posts(key, off);
    save(&g)
}

/// Whether a saved livestream site is switched off.
pub trait SiteSwitch {
    /// True when this is a built-in site switched off in `disabled_sites.json`.
    fn is_disabled(&self) -> bool;
}

impl SiteSwitch for Site {
    fn is_disabled(&self) -> bool {
        self.key().is_some_and(live)
    }
}

/// Hides the switched-off livestream sites from a copy of the settings.
pub trait SettingsSwitch {
    /// Removes the switched-off livestream sites and their streamers.
    fn strip_disabled(&mut self);
    /// A copy without the switched-off livestream sites and their streamers.
    fn without_disabled(&self) -> Settings;
}

impl SettingsSwitch for Settings {
    fn strip_disabled(&mut self) {
        self.sites.retain(|s| !s.is_disabled());
        let sites = &self.sites;
        self.streamers.retain(|st| sites.iter().any(|s| s.id == st.site_id));
    }

    fn without_disabled(&self) -> Settings {
        let mut s = self.clone();
        s.strip_disabled();
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_list_every_site_with_only_instagram_off() {
        let d = DisabledSites::defaults();
        // The key lists must stay in step with the presets that create the built-in sites.
        let live: Vec<SiteKey> = crate::sites::Preset::NAMED.iter().filter_map(|p| p.site_key()).collect();
        let posts: Vec<SiteKey> = crate::posts::Preset::NAMED.iter().filter_map(|p| p.site_key()).collect();
        assert!(live.len() == SiteKey::LIVE.len() && live.iter().all(|k| SiteKey::LIVE.contains(k)));
        assert!(posts.len() == SiteKey::POSTS.len() && posts.iter().all(|k| SiteKey::POSTS.contains(k)));
        assert!(!d.live(SiteKey::Chaturbate));
        assert!(d.livestreams.values().all(|off| !off));
        assert!(d.posts(SiteKey::Instagram));
        assert!(d.posts.iter().filter(|(_, off)| **off).count() == 1);
    }

    #[test]
    fn a_site_missing_from_the_file_uses_its_default() {
        let d = DisabledSites::default();
        assert!(d.posts(SiteKey::Instagram));
        assert!(!d.posts(SiteKey::Snapchat));
        assert!(!d.live(SiteKey::Chaturbate));
        assert!(!d.live(SiteKey::Kick));
        let on: DisabledSites = serde_json::from_str(r#"{"posts":{"instagram":false},"livestreams":{"chaturbate":false,"kick":true}}"#).unwrap();
        assert!(!on.posts(SiteKey::Instagram));
        assert!(!on.live(SiteKey::Chaturbate));
        assert!(on.live(SiteKey::Kick));
    }

    #[test]
    fn setters_switch_a_site_off_and_on() {
        let mut d = DisabledSites::default();
        d.set_live(SiteKey::Kick, true);
        d.set_posts(SiteKey::Instagram, false);
        assert!(d.live(SiteKey::Kick));
        assert!(!d.posts(SiteKey::Instagram));
    }
}
