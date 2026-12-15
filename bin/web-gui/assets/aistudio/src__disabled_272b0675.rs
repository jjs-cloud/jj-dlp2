//! The switched-off sites, read at launch from `disabled_sites.json` in the config folder.

use crate::api::SiteKey;
use crate::settings::config_dir;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::OnceLock;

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
fn live_default(key: SiteKey) -> bool {
    key == SiteKey::Chaturbate
}

/// Whether a Posts site starts switched off.
fn posts_default(key: SiteKey) -> bool {
    key == SiteKey::Instagram
}

impl DisabledSites {
    /// Every built-in site listed, with its default.
    fn defaults() -> Self {
        let live = crate::policy::Preset::NAMED.iter().filter_map(|p| p.site_key());
        let posts = crate::policy::posts::Preset::NAMED.iter().filter_map(|p| p.site_key());
        Self {
            livestreams: live.map(|k| (k.slug().to_string(), live_default(k))).collect(),
            posts: posts.map(|k| (k.slug().to_string(), posts_default(k))).collect(),
        }
    }

    fn live(&self, key: SiteKey) -> bool {
        self.livestreams.get(key.slug()).copied().unwrap_or_else(|| live_default(key))
    }

    fn posts(&self, key: SiteKey) -> bool {
        self.posts.get(key.slug()).copied().unwrap_or_else(|| posts_default(key))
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

static STATE: OnceLock<DisabledSites> = OnceLock::new();

fn state() -> &'static DisabledSites {
    STATE.get_or_init(load)
}

/// Reads or creates the file now; call once the config folder is set.
pub fn init() {
    if !cfg!(test) {
        state();
    }
}

/// True when the Livestreams site with this key is switched off; tests keep all sites on.
pub fn live(key: SiteKey) -> bool {
    !cfg!(test) && state().live(key)
}

/// True when the Posts site with this key is switched off; tests keep all sites on.
pub fn posts(key: SiteKey) -> bool {
    !cfg!(test) && state().posts(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_list_every_site_with_only_chaturbate_and_instagram_off() {
        let d = DisabledSites::defaults();
        assert_eq!(d.livestreams.len(), crate::policy::Preset::NAMED.len());
        assert_eq!(d.posts.len(), crate::policy::posts::Preset::NAMED.len());
        assert!(d.live(SiteKey::Chaturbate));
        assert!(d.livestreams.iter().filter(|(_, off)| **off).count() == 1);
        assert!(d.posts(SiteKey::Instagram));
        assert!(d.posts.iter().filter(|(_, off)| **off).count() == 1);
    }

    #[test]
    fn a_site_missing_from_the_file_uses_its_default() {
        let d = DisabledSites::default();
        assert!(d.posts(SiteKey::Instagram));
        assert!(!d.posts(SiteKey::Snapchat));
        assert!(d.live(SiteKey::Chaturbate));
        assert!(!d.live(SiteKey::Kick));
        let on: DisabledSites = serde_json::from_str(r#"{"posts":{"instagram":false},"livestreams":{"chaturbate":false,"kick":true}}"#).unwrap();
        assert!(!on.posts(SiteKey::Instagram));
        assert!(!on.live(SiteKey::Chaturbate));
        assert!(on.live(SiteKey::Kick));
    }
}
