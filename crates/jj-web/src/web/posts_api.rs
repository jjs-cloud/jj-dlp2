//! The Posts part of the web API: what the page reads and the actions it may ask for.

use super::server::{bad, parse_priority, ActionError, Ctx};
use super::state::{Shared, Snapshot};
use crate::api::{now_secs, CheckPriority, SiteKey};
use crate::logwords::{split_stamp, Matcher};
use crate::posts::{Post, PostState, PostsCommand, Preset};
use crate::policy::PolicyCommand;
use crate::prefs;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// The saved file of a post, if it exists.
pub(super) fn post_file(shared: &Shared, id: &str) -> Option<PathBuf> {
    let snap = shared.lock();
    snap.posts.posts.iter().find(|post| post.id == id).and_then(|post| post.file.clone()).map(PathBuf::from).filter(|f| f.is_file())
}

fn post_state_str(s: PostState) -> &'static str {
    match s {
        PostState::Remote => "Remote",
        PostState::Queued => "Queued",
        PostState::Downloading => "Downloading",
        PostState::Ready => "Ready",
        PostState::Failed => "Failed",
        PostState::Removed => "Removed",
    }
}

/// The URL when it is http(s), else an empty string.
fn http_url_or_empty(url: &str) -> &str {
    let url = url.trim();
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        url
    } else {
        ""
    }
}

/// One post as the web page reads it.
fn post_json(snap: &Snapshot, p: &Post) -> Value {
    let site = snap.posts.cfg.site(p.site_id);
    let has_media = p.file.as_ref().is_some_and(|f| Path::new(f).is_file());
    let has_thumb = p.has_thumb && p.thumb_path().is_file();
    json!({
        "id": p.id,
        "site_id": p.site_id,
        "site_name": site.map_or("Site", |s| s.name.as_str()),
        "site_key": site.map_or("", |s| s.site_key.as_str()),
        "account": p.account,
        "title": p.title,
        "url": http_url_or_empty(&p.url),
        "posted_at": p.posted_at,
        "duration": p.duration,
        "found_at": p.found_at,
        "has_thumb": has_thumb,
        "has_media": has_media,
        "state": post_state_str(p.state),
        "error": p.error,
        "attempts": p.attempts,
        "viewed": p.viewed,
        "opened_at": p.opened_at,
        "starred": p.starred,
        "photo": p.photo,
        "num": p.num,
        "hq": p.hq,
        "hq_want": p.hq_want,
        "wait_until": p.wait_until,
    })
}

/// The dismissed posts, sent only when the page asks for them.
pub(super) fn posts_dismissed_json(shared: &Shared) -> Value {
    let snap = shared.lock();
    let posts: Vec<Value> = snap
        .posts
        .posts
        .iter()
        .filter(|p| p.state == PostState::Removed)
        .map(|p| {
            let mut v = post_json(&snap, p);
            v["dismissed_at"] = json!(p.dismissed_since());
            v["can_restore"] = json!(p.can_restore());
            v
        })
        .collect();
    json!({ "posts": posts })
}

/// Full Posts status snapshot in the shape the Svelte GUI consumes.
pub(super) fn posts_status_json(shared: &Shared) -> Value {
    // The saved color words of the desktop app; read before the snapshot is locked.
    let log_match = Matcher::new(&prefs::load_log_words());
    let snap = shared.lock();
    let now = now_secs();
    let mut live_sites = snap.posts.cfg.sites.iter().filter(|s| s.has_enabled_accounts()).peekable();
    let all_paused = live_sites.peek().is_some() && live_sites.all(|s| s.paused);

    let sites: Vec<Value> = snap
        .posts.cfg
        .sites
        .iter()
        .map(|site| {
            let accounts: Vec<Value> = site
                .accounts
                .iter()
                .map(|a| {
                    let key = (site.id, a.name.clone());
                    json!({
                        "name": a.name,
                        "url": http_url_or_empty(&a.url),
                        "enabled": a.enabled,
                        "baselined": a.baselined,
                        "priority": a.priority.to_string(),
                        "tikwm": a.tikwm,
                        "checking": snap.posts.checking_accounts.contains(&key),
                        "waiting_holder": snap.posts.waiting.get(&key),
                        "error": snap.posts.errors.get(&key),
                    })
                })
                .collect();
            json!({
                "id": site.id,
                "name": site.name,
                "site_key": site.site_key,
                "paused": site.paused,
                "use_tikwm": site.use_tikwm,
                "checking": snap.posts.checking.contains(&site.id),
                "next_check_at": snap.posts.next_checks.get(&site.id),
                "intervals": {
                    "Highest": site.interval_for(CheckPriority::Highest),
                    "High": site.interval_for(CheckPriority::High),
                    "Normal": site.interval_for(CheckPriority::Normal),
                    "Low": site.interval_for(CheckPriority::Low),
                    "Lowest": site.interval_for(CheckPriority::Lowest),
                },
                "accounts": accounts,
            })
        })
        .collect();

    let mut add_options = Vec::new();
    let mut seen_site_ids = HashSet::new();
    for preset in Preset::NAMED.into_iter().filter(|p| !p.is_disabled()) {
        let name = preset.label();
        let slug = preset.site_key().map(|k| k.slug()).unwrap_or("");
        if let Some(site) = snap.posts.cfg.sites.iter().find(|s| s.name.trim().eq_ignore_ascii_case(name)) {
            seen_site_ids.insert(site.id);
            add_options.push(json!({
                "kind": "site",
                "site_id": site.id,
                "name": site.name,
                "site_key": if site.site_key.is_empty() { slug } else { &site.site_key },
            }));
        } else {
            add_options.push(json!({
                "kind": "preset",
                "preset": slug,
                "name": name,
                "site_key": slug,
            }));
        }
    }
    for site in &snap.posts.cfg.sites {
        if !seen_site_ids.contains(&site.id) {
            add_options.push(json!({
                "kind": "site",
                "site_id": site.id,
                "name": site.name,
                "site_key": site.site_key,
            }));
        }
    }

    let posts: Vec<Value> = snap.posts.posts.iter().filter(|p| p.state != PostState::Removed).map(|p| post_json(&snap, p)).collect();
    let mut counts: std::collections::BTreeMap<(crate::posts::SiteId, &str), usize> = std::collections::BTreeMap::new();
    for p in snap.posts.posts.iter().filter(|p| p.state == PostState::Removed) {
        *counts.entry((p.site_id, p.account.as_str())).or_default() += 1;
    }
    let dismissed: Vec<Value> = counts.into_iter().map(|((site_id, account), count)| json!({ "site_id": site_id, "account": account, "count": count })).collect();

    json!({
        "generated_at": now,
        "all_paused": all_paused,
        "sites": sites,
        "add_options": add_options,
        "posts": posts,
        "dismissed": dismissed,
        "notices": snap.posts_notices.iter().collect::<Vec<_>>(),
        "log": snap.log.iter().rev().collect::<Vec<_>>(),
        "log_levels": snap.log.iter().rev().map(|line| log_match.level(split_stamp(line).1).name()).collect::<Vec<_>>(),
    })
}

/// Validates and dispatches an action from the Svelte Posts Web GUI to the policy layer.
pub(super) fn posts_action(ctx: &Ctx, payload: &Value, ip: &str) -> Result<String, ActionError> {
    let action = payload.get("action").and_then(Value::as_str).unwrap_or("");
    let get_str = |k: &str| payload.get(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    let get_id = || get_str("id").ok_or_else(|| bad(400, "missing post id"));
    let get_ids = || -> Result<Vec<String>, ActionError> {
        payload
            .get("ids")
            .and_then(Value::as_array)
            .map(|arr| arr.iter().filter_map(Value::as_str).map(str::to_string).collect())
            .ok_or_else(|| bad(400, "missing ids array"))
    };

    // Named before the command is sent, because a delete clears the post's file name.
    let target = get_str("id").map(|id| {
        ctx.shared.lock().posts.posts.iter().find(|p| p.id == id).map_or_else(|| id.clone(), Post::log_label)
    });
    let message = match action {
        "check_now" => {
            ctx.client.send(PolicyCommand::Posts(PostsCommand::CheckNow));
            "Checking all active accounts".to_string()
        }
        "set_paused" => {
            let paused = payload.get("paused").and_then(Value::as_bool).ok_or_else(|| bad(400, "missing paused flag"))?;
            ctx.client.send(PolicyCommand::Posts(PostsCommand::SetPaused(paused)));
            if paused { "Paused all post monitoring".to_string() } else { "Resumed post monitoring".to_string() }
        }
        "check_account" => {
            let site_id = payload.get("site_id").and_then(Value::as_u64).ok_or_else(|| bad(400, "missing site_id"))?;
            let name = get_str("name").ok_or_else(|| bad(400, "missing account name"))?;
            ctx.client.send(PolicyCommand::Posts(PostsCommand::CheckAccount { site_id, name: name.clone() }));
            format!("Checking @{name}")
        }
        "add_account" => {
            let input = get_str("input").ok_or_else(|| bad(400, "missing account username or URL"))?;
            if let Some(site_id) = payload.get("site_id").and_then(Value::as_u64) {
                ctx.client.send(PolicyCommand::Posts(PostsCommand::AddAccount { site_id, input: input.clone() }));
                format!("Requested add {input}")
            } else if let Some(preset_raw) = get_str("preset") {
                let preset = SiteKey::from_slug(&preset_raw)
                    .map(Preset::from_key)
                    .unwrap_or_else(|| Preset::from_name(&preset_raw));
                if matches!(preset, Preset::Blank) {
                    return Err(bad(400, "unknown site preset"));
                }
                ctx.client.send(PolicyCommand::Posts(PostsCommand::AddAccountToPreset { preset, input: input.clone() }));
                format!("Requested add {input} to {}", preset.label())
            } else {
                return Err(bad(400, "missing site_id or preset"));
            }
        }
        "remove_account" => {
            let site_id = payload.get("site_id").and_then(Value::as_u64).ok_or_else(|| bad(400, "missing site_id"))?;
            let name = get_str("name").ok_or_else(|| bad(400, "missing account name"))?;
            ctx.client.send(PolicyCommand::Posts(PostsCommand::RemoveAccount { site_id, name: name.clone() }));
            format!("Removed @{name}")
        }
        "set_account_settings" => {
            let site_id = payload.get("site_id").and_then(Value::as_u64).ok_or_else(|| bad(400, "missing site_id"))?;
            let name = get_str("name").ok_or_else(|| bad(400, "missing account name"))?;
            let priority_s = get_str("priority").ok_or_else(|| bad(400, "missing priority"))?;
            let priority = parse_priority(&priority_s).ok_or_else(|| bad(400, "invalid priority"))?;
            let tikwm = payload.get("tikwm").and_then(Value::as_bool);
            ctx.client.send(PolicyCommand::Posts(PostsCommand::SetAccountSettings { site_id, name: name.clone(), priority, tikwm }));
            format!("Updated @{name} settings")
        }
        "set_viewed" => {
            let viewed = payload.get("viewed").and_then(Value::as_bool).ok_or_else(|| bad(400, "missing viewed flag"))?;
            let ids = get_ids()?;
            let count = ids.len();
            ctx.client.send(PolicyCommand::Posts(PostsCommand::SetViewed { ids, viewed }));
            if viewed { format!("Marked {count} viewed") } else { format!("Marked {count} unviewed") }
        }
        "set_opened" => {
            let ids = get_ids()?;
            ctx.client.send(PolicyCommand::Posts(PostsCommand::SetOpened(ids)));
            "Marked opened".to_string()
        }
        "set_starred" => {
            let id = get_id()?;
            let starred = payload.get("starred").and_then(Value::as_bool).ok_or_else(|| bad(400, "missing starred flag"))?;
            ctx.client.send(PolicyCommand::Posts(PostsCommand::SetStarred { id, starred }));
            if starred { "Starred post".to_string() } else { "Unstarred post".to_string() }
        }
        "download" => {
            let id = get_id()?;
            ctx.client.send(PolicyCommand::Posts(PostsCommand::Download(id)));
            "Queued download".to_string()
        }
        "download_hq" => {
            let id = get_id()?;
            ctx.client.send(PolicyCommand::Posts(PostsCommand::DownloadHq(id)));
            "Queued high-quality download".to_string()
        }
        "cancel_download" => {
            let id = get_id()?;
            ctx.client.send(PolicyCommand::Posts(PostsCommand::CancelDownload(id)));
            "Cancelled download".to_string()
        }
        "delete" => {
            let id = get_id()?;
            ctx.client.send(PolicyCommand::Posts(PostsCommand::Delete(id)));
            "Moved post file to trash".to_string()
        }
        "dismiss" => {
            let id = get_id()?;
            ctx.client.send(PolicyCommand::Posts(PostsCommand::Dismiss(id)));
            "Dismissed post".to_string()
        }
        "restore_star" => {
            let id = get_id()?;
            ctx.client.send(PolicyCommand::Posts(PostsCommand::RestoreStarred(id)));
            "Restored and starred post".to_string()
        }
        "open_page" => {
            let id = get_id()?;
            ctx.client.send(PolicyCommand::Posts(PostsCommand::OpenPage(id)));
            "Opened original URL on host PC".to_string()
        }
        "open_profile" => {
            let id = get_id()?;
            ctx.client.send(PolicyCommand::Posts(PostsCommand::OpenProfile(id)));
            "Opened profile on host PC".to_string()
        }
        _ => return Err(bad(400, "unsupported posts action")),
    };
    if !matches!(action, "set_viewed" | "set_opened") {
        let line = match target {
            Some(t) => format!("[WebUI {ip}] {message}: {t}"),
            None => format!("[WebUI {ip}] {message}"),
        };
        ctx.client.send(PolicyCommand::WebLog(line));
    }
    Ok(message)
}
