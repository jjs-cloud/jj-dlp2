//! Reading what the checker programs print.

use super::*;

pub(super) fn parse_output(kind: CheckOutput, stdout: &str) -> Vec<LiveEntry> {
    match kind {
        CheckOutput::Json => stdout.lines().filter_map(parse_json_line).collect(),
        CheckOutput::Simulate => stdout.lines().filter_map(parse_simulate_line).collect(),
    }
}

pub(super) fn parse_json_line(line: &str) -> Option<LiveEntry> {
    let line = line.trim();
    if !line.starts_with('{') {
        return None;
    }
    let v: Value = serde_json::from_str(line).ok()?;
    let get = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let live = v.get("is_live").and_then(Value::as_bool).unwrap_or(false)
        || v.get("live_status").and_then(Value::as_str) == Some("is_live");
    if !live {
        return None;
    }
    let webpage_url = get("webpage_url");
    Some(LiveEntry {
        candidates: vec![get("original_url"), webpage_url.clone(), get("channel_url"), get("uploader_url")],
        webpage_url,
        quality: json_quality(&v),
    })
}

/// The selected format's resolution and frame rate: `width`/`height`, else the `resolution` text.
pub(super) fn json_quality(v: &Value) -> Option<Quality> {
    let num = |k: &str| v.get(k).and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok());
    let (w, h) = match (num("width"), num("height")) {
        (Some(w), Some(h)) => (w, h),
        _ => parse_resolution(v.get("resolution")?.as_str()?)?,
    };
    (w > 0 && h > 0).then(|| Quality::new(w, h, v.get("fps").and_then(Value::as_f64)))
}

/// Parses `WIDTHxHEIGHT`.
pub(super) fn parse_resolution(text: &str) -> Option<(u32, u32)> {
    let (w, h) = text.trim().split_once('x')?;
    Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
}

/// Expects `original_url|webpage_url`.
pub(super) fn parse_simulate_line(line: &str) -> Option<LiveEntry> {
    let mut parts = line.trim().splitn(2, '|');
    let original = parts.next()?.trim();
    let webpage = parts.next()?.trim();
    if original.is_empty() && webpage.is_empty() {
        return None;
    }
    Some(LiveEntry {
        candidates: vec![original.to_string(), webpage.to_string()],
        webpage_url: webpage.to_string(),
        quality: None,
    })
}

/// True when an error line names the streamer behind `url`, by its address or its last path segment.
pub fn error_names(line: &str, url: &str) -> bool {
    let low = line.to_lowercase();
    let norm = norm_url(url);
    let name = norm.split('?').next().unwrap_or("").rsplit('/').next().unwrap_or("").trim_start_matches('@');
    low.contains(&norm) || (name.len() >= 3 && low.contains(name))
}

/// Lowercases and strips scheme, `www.`, fragments, trailing slashes and `/live`-style suffixes.
pub fn norm_url(u: &str) -> String {
    let mut s = u.trim().to_lowercase();
    for p in ["https://", "http://"] {
        if let Some(r) = s.strip_prefix(p) {
            s = r.to_string();
            break;
        }
    }
    for p in ["www.", "m."] {
        if let Some(r) = s.strip_prefix(p) {
            s = r.to_string();
            break;
        }
    }
    if let Some(i) = s.find('#') {
        s.truncate(i);
    }
    loop {
        let before = s.len();
        s = s.trim_end_matches('/').to_string();
        for suffix in ["/live", "/streams"] {
            if let Some(r) = s.strip_suffix(suffix) {
                s = r.to_string();
            }
        }
        if s.len() == before {
            return s;
        }
    }
}
