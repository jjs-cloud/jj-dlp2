//! The Livestreams status JSON and actions for the Svelte Web UI.

use super::server::{bad, parse_priority, ActionError, Ctx};
use super::state::{Shared, SiteInfo, Snapshot, StreamerInfo};
use crate::api::{now_secs, CheckPriority, StreamerOptions};
use crate::policy::PolicyCommand;
use serde_json::{json, Value};

/// True when warning chips picked by `on` show for the site; false while all warnings are disabled.
fn warn_shown(snap: &Snapshot, site: Option<&SiteInfo>, on: impl Fn(&SiteInfo) -> bool) -> bool {
    !snap.disable_warnings && site.is_none_or(|x| x.warnings_enabled && on(x))
}

/// True when the streamer's checks are stopped by its own, its site's or its enabled switch.
fn checking_paused(st: &StreamerInfo, site: Option<&SiteInfo>) -> bool {
    !st.enabled || st.options.pause_checking || site.is_some_and(|x| x.paused)
}

fn streamer_json(snap: &Snapshot, st: &StreamerInfo) -> Value {
    let site = snap.sites.iter().find(|x| x.id == st.site_id);
    let status = snap.board.statuses.get(&st.id).copied().unwrap_or_default();
    let last_live = snap.board.last_live.get(&st.id).copied();
    let stalls = if warn_shown(snap, site, |x| x.warn_stalled) { snap.board.stalls.get(&st.id).copied().unwrap_or(0) } else { 0 };
    let restarts = {
        let count = snap.board.restarts.get(&st.id).copied().unwrap_or(0);
        let threshold = site.map_or(1, |x| x.restart_threshold);
        if warn_shown(snap, site, |x| x.warn_restarts) && count >= threshold { count } else { 0 }
    };
    let warns = snap.board.warnings.get(&st.id).copied().unwrap_or_default();
    let interrupts = if warn_shown(snap, site, |x| x.warn_interrupts) { warns.interrupts } else { 0 };
    let errors = if warn_shown(snap, site, |x| x.warn_errors) { warns.errors } else { 0 };
    let skipping = snap.board.skipping.contains(&st.id);
    let skip_ends_at = match (last_live, site) {
        (Some(last), Some(site)) if skipping && !status.live => Some(last + site.end_after_minutes.saturating_mul(60)),
        _ => None,
    };
    let waiting_on = if status.live || st.options.pause_checking {
        None
    } else {
        snap.board.waiting.get(&(st.site_id, st.options.priority)).cloned()
    };
    let resolution = snap.board.resolutions.get(&st.id).map(|q| match q.fps_rounded() {
        Some(fps) => format!("{} x {} \u{b7} {fps} fps", q.width, q.height),
        None => format!("{} x {}", q.width, q.height),
    });
    json!({
        "id": st.id,
        "site_id": st.site_id,
        "name": st.name,
        "url": st.url,
        "enabled": st.enabled,
        "live": status.live,
        "recording": status.recording,
        "checking_paused": checking_paused(st, site),
        "scheduled": st.options.schedule.enabled,
        "logging": st.options.log_stdout || st.options.log_stderr,
        "priority": st.options.priority.to_string(),
        "pause_checking": st.options.pause_checking,
        "live_since": snap.board.live_since.get(&st.id).filter(|_| status.live).copied(),
        "last_live": last_live.filter(|_| !status.live),
        "resolution": resolution,
        "skipping": skipping,
        "skip_ends_at": skip_ends_at,
        "waiting_on": waiting_on,
        "issue": snap.board.issues.get(&st.id),
        "stalls": stalls,
        "restarts": restarts,
        "interrupts": interrupts,
        "errors": errors,
    })
}

fn site_json(snap: &Snapshot, site: &SiteInfo) -> Value {
    let site_id = site.id;
    let members = || snap.streamers.iter().filter(move |s| s.site_id == site_id);
    let check = snap.board.checks.get(&site.id).map(|c| {
        let shortest = members()
            .filter(|s| !s.options.pause_checking)
            .map(|s| site.intervals[s.options.priority.rank()])
            .min()
            .unwrap_or(site.intervals[CheckPriority::Normal.rank()]);
        json!({
            "ok": c.ok,
            "problem": c.problem,
            "at": c.at,
            "next_at": c.at + shortest,
            "checking": members().any(|s| snap.board.checking.contains(&s.id)),
        })
    });
    let intervals: serde_json::Map<String, Value> =
        CheckPriority::ALL.iter().map(|p| (p.to_string(), json!(site.intervals[p.rank()]))).collect();
    json!({
        "id": site.id,
        "name": site.name,
        "color": site.color,
        "paused": site.paused,
        "logging": site.logging,
        "can_add": !site.url_template.trim().is_empty(),
        "intervals": intervals,
        "check": check,
    })
}

/// The full Livestreams snapshot in the shape the Svelte GUI reads.
pub(super) fn live_status_json(shared: &Shared) -> Value {
    let snap = shared.lock();
    let now = now_secs();
    let streamers: Vec<Value> = snap.streamers.iter().map(|st| streamer_json(&snap, st)).collect();
    let any_warning = streamers.iter().any(|v| {
        ["stalls", "restarts", "interrupts", "errors"].iter().any(|k| v.get(*k).and_then(Value::as_u64).unwrap_or(0) > 0)
    });
    let problems: Vec<String> = snap
        .sites
        .iter()
        .filter_map(|site| {
            let c = snap.board.checks.get(&site.id)?;
            match &c.problem {
                Some(p) => Some(format!("{}: {p}", site.name)),
                None if !c.ok => Some(format!("{}: last check failed", site.name)),
                None => None,
            }
        })
        .collect();
    json!({
        "generated_at": now,
        "any_warning": any_warning,
        "problems": problems,
        "sites": snap.sites.iter().map(|s| site_json(&snap, s)).collect::<Vec<_>>(),
        "streamers": streamers,
    })
}

/// Validates and dispatches a Livestreams action from the Svelte GUI to the policy layer.
pub(super) fn live_action(ctx: &Ctx, payload: &Value, ip: &str) -> Result<String, ActionError> {
    let action = payload.get("action").and_then(Value::as_str).unwrap_or("");
    let get_u64 = |k: &str| payload.get(k).and_then(Value::as_u64);
    let streamer = |id: u64| -> Result<(String, StreamerOptions), ActionError> {
        let snap = ctx.shared.lock();
        let found = snap.streamers.iter().find(|s| s.id == id).map(|s| (s.name.clone(), s.options.clone()));
        found.ok_or_else(|| bad(404, "unknown streamer"))
    };
    let message = match action {
        "add" | "enable" | "disable" | "remove" => return streamer_action(ctx, payload, ip),
        "set_priority" => {
            let id = get_u64("streamer_id").ok_or_else(|| bad(400, "missing streamer"))?;
            let priority = payload.get("priority").and_then(Value::as_str).and_then(parse_priority).ok_or_else(|| bad(400, "invalid priority"))?;
            let (name, options) = streamer(id)?;
            ctx.client.send(PolicyCommand::SetStreamerOptions { id, options: StreamerOptions { priority, ..options } });
            format!("Set {name} to {priority} check frequency")
        }
        "set_pause_checking" => {
            let id = get_u64("streamer_id").ok_or_else(|| bad(400, "missing streamer"))?;
            let paused = payload.get("paused").and_then(Value::as_bool).ok_or_else(|| bad(400, "missing paused flag"))?;
            let (name, options) = streamer(id)?;
            ctx.client.send(PolicyCommand::SetStreamerOptions { id, options: StreamerOptions { pause_checking: paused, ..options } });
            if paused { format!("Paused checking {name}") } else { format!("Resumed checking {name}") }
        }
        "swap_sites" => {
            let a = get_u64("a").ok_or_else(|| bad(400, "missing site"))?;
            let b = get_u64("b").ok_or_else(|| bad(400, "missing site"))?;
            {
                let snap = ctx.shared.lock();
                if a == b || ![a, b].iter().all(|id| snap.sites.iter().any(|s| s.id == *id)) {
                    return Err(bad(404, "unknown site"));
                }
            }
            ctx.client.send(PolicyCommand::SwapSites(a, b));
            "Reordered sites".to_string()
        }
        "clear_warnings" => {
            ctx.client.send(PolicyCommand::ClearWarnings);
            "Cleared warnings".to_string()
        }
        _ => return Err(bad(400, "unknown livestreams action")),
    };
    ctx.client.send(PolicyCommand::WebLog(format!("[WebUI {ip}] {message}")));
    Ok(message)
}

const MAX_USERNAME: usize = 100;

/// Only letters, digits and `_ - . @`, so the name cannot alter the stream URL.
fn valid_username(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_USERNAME
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '@'))
}

/// Checks an add, enable, disable or remove request and sends it to the policy layer.
fn streamer_action(ctx: &Ctx, payload: &Value, ip: &str) -> Result<String, ActionError> {
    let action = payload.get("action").and_then(Value::as_str).unwrap_or("");
    let message = match action {
        "add" => {
            let username = payload.get("username").and_then(Value::as_str).unwrap_or("").trim().to_string();
            if !valid_username(&username) {
                return Err(bad(400, "invalid username"));
            }
            let site_id = payload.get("site_id").and_then(Value::as_u64).ok_or_else(|| bad(400, "missing site"))?;
            {
                let snap = ctx.shared.lock();
                let site = snap.sites.iter().find(|s| s.id == site_id).ok_or_else(|| bad(404, "unknown site"))?;
                if site.url_template.trim().is_empty() {
                    return Err(bad(400, format!("set a URL template for {} in the app first", site.name)));
                }
                let url = crate::sites::build_url(&site.url_template, &username.to_lowercase());
                if let Some(existing) = snap.streamers.iter().find(|s| s.site_id == site_id && s.url == url) {
                    let hint = if existing.enabled { "" } else { " (disabled; use Enable)" };
                    return Err(bad(409, format!("{} is already in the list{hint}", existing.name)));
                }
            }
            ctx.client.send(PolicyCommand::AddStreamer { site_id, name: String::new(), username: username.clone() });
            format!("Added {username}")
        }
        "enable" | "disable" | "remove" => {
            let id = payload.get("streamer_id").and_then(Value::as_u64).ok_or_else(|| bad(400, "missing streamer"))?;
            let name = ctx
                .shared
                .lock()
                .streamers
                .iter()
                .find(|s| s.id == id)
                .map(|s| s.name.clone())
                .ok_or_else(|| bad(404, "unknown streamer"))?;
            let (cmd, done) = match action {
                "enable" => (PolicyCommand::SetStreamerEnabled { id, enabled: true }, "Enabled"),
                "disable" => (PolicyCommand::SetStreamerEnabled { id, enabled: false }, "Disabled"),
                _ => (PolicyCommand::RemoveStreamer(id), "Removed"),
            };
            ctx.client.send(cmd);
            format!("{done} {name}")
        }
        _ => return Err(bad(400, "action must be one of: add, enable, disable, remove")),
    };
    ctx.client.send(PolicyCommand::WebLog(format!("[WebUI {ip}] {message}")));
    Ok(message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn username_rules() {
        assert!(valid_username("some_one-1.x"));
        assert!(valid_username("@name"));
        assert!(!valid_username(""));
        assert!(!valid_username("a/b"));
        assert!(!valid_username("a b"));
        assert!(!valid_username("a?b=c"));
        assert!(!valid_username(&"a".repeat(101)));
    }
}
