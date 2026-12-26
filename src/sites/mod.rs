//! The Livestreams site model: what a new site is made of, the built-in presets and stream URL rules.

mod presets;

pub use presets::{key_for_name, new_site, preset_for_name, Preset, DEFAULT_SITE_COLOR};

use crate::api::{CheckEvery, CheckPriority, FolderLayout, Site, SiteId, StreamChecker, Streamer};

/// Fields supplied when creating a site; the policy layer assigns the id.
#[derive(Debug, Clone, PartialEq)]
pub struct NewSite {
    pub name: String,
    pub exe_path: String,
    pub check_every: CheckEvery,
    pub check_every_live: Option<u64>,
    pub checker_args: String,
    pub recorder_args: String,
    pub url_template: String,
    pub new_priority: CheckPriority,
    pub output_dir: String,
    pub folder_layout: FolderLayout,
    pub log_checker_stdout: bool,
    pub log_checker_stderr: bool,
    pub end_after_minutes: Option<u64>,
    pub file_exists_grace_secs: Option<u64>,
    pub growth_grace_secs: Option<u64>,
    pub stall_window_secs: Option<u64>,
    pub file_check_interval_secs: Option<u64>,
    pub warning_clear_minutes: Option<u64>,
    pub restart_threshold: Option<u32>,
    pub forward_output: bool,
    pub interrupt_patterns: String,
    pub error_patterns: String,
    pub warn_interrupts: bool,
    pub warn_errors: bool,
    pub color: Option<String>,
    pub notify: bool,
    pub notify_desktop: bool,
    pub notify_ntfy: bool,
    pub ntfy_topic: String,
    pub notify_cooldown_minutes: Option<u64>,
    pub notify_timeout_secs: Option<u64>,
    pub notify_confirmed: bool,
    pub notify_stalled: bool,
    pub notify_restarted: bool,
    pub notify_on_launch: bool,
    pub notify_live: bool,
    pub warnings_enabled: bool,
    pub flash_stalled: bool,
    pub flash_restarts: bool,
    pub flash_interrupts: bool,
    pub flash_errors: bool,
    pub notify_interrupts: bool,
    pub notify_errors: bool,
    pub warn_stalled: bool,
    pub warn_restarts: bool,
    pub split_enabled: bool,
    pub split_minutes: Option<u64>,
    pub auto_suffix: bool,
    pub paused: bool,
    pub upgrade_quality: bool,
    pub quick_check: bool,
    pub quick_check_secs: Option<u64>,
    pub restart_stalled: bool,
    pub stream_checker: StreamChecker,
    pub gallery_dl_exe: String,
    pub gallery_dl_args: String,
    pub video_player: String,
    pub image_player: String,
}

impl NewSite {
    /// The stored site with the given id.
    pub fn into_site(self, id: SiteId) -> Site {
        Site {
            id,
            name: self.name,
            site_key: String::new(),
            tools: crate::api::SiteTools {
                exe_path: self.exe_path,
                check_every: self.check_every,
                check_every_live: self.check_every_live,
                checker_args: self.checker_args,
                recorder_args: self.recorder_args,
                stream_checker: self.stream_checker,
            },
            url_template: self.url_template,
            new_priority: self.new_priority,
            output_dir: self.output_dir,
            folder_layout: self.folder_layout,
            log_checker_stdout: self.log_checker_stdout,
            log_checker_stderr: self.log_checker_stderr,
            end_after_minutes: self.end_after_minutes,
            health: crate::api::SiteHealth {
                file_exists_grace_secs: self.file_exists_grace_secs,
                growth_grace_secs: self.growth_grace_secs,
                stall_window_secs: self.stall_window_secs,
                file_check_interval_secs: self.file_check_interval_secs,
                restart_threshold: self.restart_threshold,
                restart_stalled: self.restart_stalled,
            },
            warnings: crate::api::SiteWarnings {
                warning_clear_minutes: self.warning_clear_minutes,
                interrupt_patterns: self.interrupt_patterns,
                error_patterns: self.error_patterns,
                warn_interrupts: self.warn_interrupts,
                warn_errors: self.warn_errors,
                warnings_enabled: self.warnings_enabled,
                flash_stalled: self.flash_stalled,
                flash_restarts: self.flash_restarts,
                flash_interrupts: self.flash_interrupts,
                flash_errors: self.flash_errors,
                warn_stalled: self.warn_stalled,
                warn_restarts: self.warn_restarts,
            },
            forward_output: self.forward_output,
            color: self.color,
            alerts: crate::api::SiteAlerts {
                notify: self.notify,
                notify_desktop: self.notify_desktop,
                notify_ntfy: self.notify_ntfy,
                ntfy_topic: self.ntfy_topic,
                notify_cooldown_minutes: self.notify_cooldown_minutes,
                notify_timeout_secs: self.notify_timeout_secs,
                notify_confirmed: self.notify_confirmed,
                notify_stalled: self.notify_stalled,
                notify_restarted: self.notify_restarted,
                notify_on_launch: self.notify_on_launch,
                notify_live: self.notify_live,
                notify_interrupts: self.notify_interrupts,
                notify_errors: self.notify_errors,
            },
            split: crate::api::SiteSplit {
                split_enabled: self.split_enabled,
                split_minutes: self.split_minutes,
                auto_suffix: self.auto_suffix,
            },
            paused: self.paused,
            upgrade_quality: self.upgrade_quality,
            quick_check: self.quick_check,
            quick_check_secs: self.quick_check_secs,
            gallery_dl_exe: self.gallery_dl_exe,
            gallery_dl_args: self.gallery_dl_args,
            players: crate::api::SitePlayers { video_player: self.video_player, image_player: self.image_player },
        }
    }
}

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
