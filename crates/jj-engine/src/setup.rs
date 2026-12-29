//! Setup checks and the notices they raise.

use super::*;

impl Engine {
    /// Runs the setup checks; `needs` is read from its saved source when not given.
    pub(super) fn start_preflight(&self, manual: bool, needs: Option<Vec<ToolNeeds>>) {
        let sites = self.settings.sites.clone();
        let source = self.tool_needs;
        let rules = self.checks.rules;
        let tx = self.internal_tx.clone();
        tokio::spawn(async move {
            let needs = match needs {
                Some(n) => n,
                None => tokio::task::spawn_blocking(source).await.unwrap_or_default(),
            };
            let report = preflight::run(sites, needs, rules).await;
            let _ = tx.send(Internal::Preflight { report, manual });
        });
    }

    /// Logs and publishes setup notices when they change (or always after a manual re-check).
    pub(super) fn on_preflight(&mut self, report: preflight::Report, manual: bool) {
        let preflight::Report { notices, plugins } = report;
        let changed = notices != self.notices;
        if plugins != self.plugin_lines || manual {
            for line in &plugins {
                self.log(line.clone());
            }
        }
        self.plugin_lines = plugins;
        if changed {
            for n in &notices {
                let command = n.command.as_ref().map(|c| format!(" Run: {c}")).unwrap_or_default();
                self.log(format!("setup: {}. {}{command}", n.title, n.steps));
            }
        }
        if manual && notices.is_empty() {
            self.log("setup re-check: no problems found");
        }
        self.notices = notices;
        if changed || manual {
            self.publish_notices();
        }
    }

    /// Sends the setup notices together with the plugin warnings found while checking.
    pub(super) fn publish_notices(&self) {
        let mut ids: Vec<&SiteId> = self.plugin_notices.keys().collect();
        ids.sort();
        let mut all = self.notices.clone();
        all.extend(ids.into_iter().map(|id| self.plugin_notices[id].clone()));
        self.emit(Event::Preflight(all));
    }

    /// Logs a livestream plugin's state when it changes and keeps a notice while an installed plugin is not loading.
    pub(super) fn on_plugin_seen(&mut self, site_id: SiteId, seen: plugins::Seen) {
        if seen == plugins::Seen::Unknown {
            return;
        }
        let Some(plugin) = self.settings.sites.iter().find(|s| s.id == site_id).and_then(self.checks.rules.live_plugin) else { return };
        if let Some(line) = self.plugin_states.note(plugin, seen) {
            let name = self.site_name(site_id);
            self.log(format!("[{name}] {line}"));
        }
        let wanted = seen == plugins::Seen::Absent && plugins::installed(plugin);
        let changed = if wanted {
            let steps = format!("{} is installed but yt-dlp did not load it, so {}. Check that it matches this yt-dlp version.", plugin.name, plugin.fallback);
            let notice = Notice { title: format!("Plugin {} is not loading", plugin.name), steps, command: None };
            self.plugin_notices.insert(site_id, notice.clone()) != Some(notice)
        } else {
            self.plugin_notices.remove(&site_id).is_some()
        };
        if changed {
            self.publish_notices();
        }
    }
}
