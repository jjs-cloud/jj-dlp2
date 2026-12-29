//! Site-specific knowledge the engine needs, described so that the layers above can supply it.

use crate::*;

/// A plugin jj-dlp ships for yt-dlp or gallery-dl.
#[derive(Debug, PartialEq, Eq, Hash)]
pub struct Plugin {
    pub name: &'static str,
    /// The text the plugin writes to stderr, once per process, when it is used.
    pub marker: &'static str,
    /// What happens instead when the plugin is not loaded.
    pub fallback: &'static str,
    /// The program it plugs into, whose bundled folder holds `folder`.
    pub tool: &'static str,
    /// The plugins folder the plugin is installed in.
    pub folder: &'static str,
    /// The folder or file to copy into `folder`.
    pub item: &'static str,
    /// The path of the plugin's code file below `folder`.
    pub code: &'static [&'static str],
}

/// How to find the live broadcasts a streamer posts links to, for sites checked through a gallery-dl listing.
pub trait BroadcastListing: Sync {
    /// The profile page gallery-dl lists for a streamer URL, and the author its posts must have.
    fn profile(&self, streamer_url: &str) -> Result<(String, String), String>;
    /// The broadcast links in the author's posts of gallery-dl's `--dump-json` output, newest post first.
    fn links(&self, json: &str, author: &str) -> Result<Vec<String>, String>;
    /// The broadcast id in a link.
    fn id_of<'a>(&self, link: &'a str) -> Option<&'a str>;
    /// The ids of the broadcasts that yt-dlp's error lines report as over.
    fn ended_ids(&self, stderr: &[String]) -> Vec<String>;
}

/// Finds no broadcasts.
pub struct NoListing;

impl BroadcastListing for NoListing {
    fn profile(&self, _: &str) -> Result<(String, String), String> {
        Err("this build cannot list broadcasts".into())
    }

    fn links(&self, _: &str, _: &str) -> Result<Vec<String>, String> {
        Ok(Vec::new())
    }

    fn id_of<'a>(&self, _: &'a str) -> Option<&'a str> {
        None
    }

    fn ended_ids(&self, _: &[String]) -> Vec<String> {
        Vec::new()
    }
}

/// The site rules the engine is started with.
#[derive(Clone, Copy)]
pub struct SiteRules {
    /// The plugin a site's checker is expected to load.
    pub live_plugin: fn(&Site) -> Option<&'static Plugin>,
    pub broadcasts: &'static dyn BroadcastListing,
}

impl SiteRules {
    /// No site needs anything special.
    pub const NONE: SiteRules = SiteRules { live_plugin: |_| None, broadcasts: &NoListing };
}
