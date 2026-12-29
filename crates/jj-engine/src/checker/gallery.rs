//! The stream check made with gallery-dl.

use super::*;

/// Checks a gallery-dl site: each streamer's newest posts are listed for broadcast links, and yt-dlp checks those links.
pub(super) async fn run_gallery_check(snap: &SiteSnapshot, checks: &Checks, slot: Slot, internal: &UnboundedSender<Internal>) -> Result<CheckReport, String> {
    let Some(kind) = CheckOutput::detect(snap.site.checker_or_default()) else {
        return Ok(CheckReport { entries: Vec::new(), problem: Some(diagnose::missing_output_flag()), errors: Vec::new(), stall: None, plugin: plugins::Seen::Unknown });
    };
    let mut lines: Vec<String> = Vec::new();
    let (mut entries, mut success, mut code) = (Vec::new(), true, Some(0));
    let mut round_urls = snap.urls.clone();
    let mut stall = None;
    // A second round lists the profiles whose tracked broadcast just ended, so a new broadcast is found in the same check.
    for _ in 0..2 {
        let mut plan: Vec<(String, String, Vec<String>, bool)> = Vec::new();
        for url in &round_urls {
            let key = links::key(url);
            let (links, tracked) = match checks.links.live_url(&key) {
                Some(live) => (vec![live], true),
                None => {
                    report_progress(internal, snap, slot, Some(url));
                    match list_broadcasts(snap, checks, slot, url, internal).await {
                        Ok(listed) => (checks.links.unfinished(&key, listed, checks.rules.broadcasts), false),
                        Err(e) => {
                            lines.push(format!("ERROR: [gallery-dl] {url}: {e}"));
                            continue;
                        }
                    }
                }
            };
            if !links.is_empty() {
                plan.push((url.clone(), key, links, tracked));
            }
        }
        if plan.is_empty() {
            break;
        }
        let mut all: Vec<String> = Vec::new();
        for link in plan.iter().flat_map(|p| p.2.iter()) {
            if !all.contains(link) {
                all.push(link.clone());
            }
        }
        let shown: Vec<String> = all.iter().map(|link| plan.iter().find(|p| p.2.contains(link)).map_or_else(|| link.clone(), |p| p.0.clone())).collect();
        let run = exec_ytdlp(snap, slot, &all, &shown, kind, internal).await?;
        let mut ended = checks.rules.broadcasts.ended_ids(&run.stderr);
        ended.extend(run.finished.iter().cloned());
        round_urls = Vec::new();
        for (url, key, links, tracked) in &plan {
            if run.stall.as_ref().is_some_and(|s| s.unchecked.contains(url)) {
                continue;
            }
            let live = run
                .entries
                .iter()
                .filter(|e| e.matches(url))
                .find_map(|e| links.iter().find(|l| checks.rules.broadcasts.id_of(l).is_some_and(|id| e.webpage_url.contains(id))));
            let mut over: Vec<String> = links.iter().filter_map(|l| checks.rules.broadcasts.id_of(l)).filter(|id| ended.iter().any(|e| e == id)).map(str::to_string).collect();
            if live.is_none() && run.success {
                over.extend(checks.links.live_url(key).and_then(|prev| checks.rules.broadcasts.id_of(&prev).map(str::to_string)));
            }
            checks.links.record(key, live.map(String::as_str), &over);
            if *tracked && live.is_none() {
                round_urls.push(url.clone());
            }
        }
        entries.extend(run.entries.into_iter().filter(|e| snap.urls.iter().any(|u| e.matches(u))));
        lines.extend(run.stderr);
        success &= run.success;
        if !run.success {
            code = run.code;
        }
        if run.stall.is_some() {
            stall = run.stall;
            break;
        }
        if round_urls.is_empty() {
            break;
        }
    }
    Ok(report_of(entries, &lines, success, code, stall))
}
