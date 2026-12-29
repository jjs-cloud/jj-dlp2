//! The Livestreams site model: what a new site is made of, the built-in presets and stream URL rules.

pub mod plugins;
mod presets;

pub use presets::{key_for_name, new_site, preset_for_name, Preset, DEFAULT_SITE_COLOR};

use crate::api::{Site, Streamer};

/// Builds a stream URL by replacing `{username}` in the template; a leading `@` is dropped.
pub fn build_url(template: &str, username: &str) -> String {
    template.trim().replace("{username}", username.trim().trim_start_matches('@'))
}

/// The username in `url` when it was built from `template`; `None` when it does not match.
pub fn username_in(template: &str, url: &str) -> Option<String> {
    let (pre, post) = template.trim().split_once("{username}")?;
    let name = url.strip_prefix(pre)?.strip_suffix(post)?;
    (!name.is_empty() && !name.contains(|c: char| c == '/' || c.is_whitespace())).then(|| name.to_string())
}

/// `url` rebuilt from the `new` template when it was built from `old`; `None` when it does not match or would not change.
pub fn retarget_url(old: &str, new: &str, url: &str) -> Option<String> {
    if old.trim() == new.trim() || !new.contains("{username}") {
        return None;
    }
    let next = build_url(new, &username_in(old, url)?);
    (next != url).then_some(next)
}

/// Rewrites the URLs of the site's streamers built from the `old` template; returns (name, old URL, new URL) for each.
pub fn retarget_streamers(streamers: &mut [Streamer], site: &Site, old: &str) -> Vec<(String, String, String)> {
    let mut changed = Vec::new();
    for s in streamers.iter_mut().filter(|s| s.site_id == site.id) {
        if let Some(url) = retarget_url(old, &site.url_template, &s.url) {
            changed.push((s.name.clone(), std::mem::replace(&mut s.url, url.clone()), url));
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_url_fills_username() {
        assert_eq!(build_url("https://tiktok.com/@{username}/live", "@name"), "https://tiktok.com/@name/live");
        assert_eq!(build_url("https://kick.com/{username}", " name "), "https://kick.com/name");
    }

    #[test]
    fn retarget_url_follows_a_changed_template_and_skips_other_urls() {
        let (old, new) = ("https://www.youtube.com/@{username}/shorts", "https://www.youtube.com/@{username}");
        assert_eq!(retarget_url(old, new, "https://www.youtube.com/@ash/shorts").as_deref(), Some("https://www.youtube.com/@ash"));
        assert_eq!(retarget_url(old, new, "https://www.youtube.com/@ash/videos"), None);
        assert_eq!(retarget_url(old, new, "https://www.youtube.com/@ash/shorts/"), None);
        assert_eq!(retarget_url(old, old, "https://www.youtube.com/@ash/shorts"), None);
        assert_eq!(retarget_url(old, "https://www.youtube.com/fixed", "https://www.youtube.com/@ash/shorts"), None);
    }
}
