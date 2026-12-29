//! Reading what the listing and download programs print.

use super::*;

/// Parses one line of yt-dlp `--dump-json` output; `None` when it has no id or URL.
pub fn parse_entry(line: &str) -> Option<Entry> {
    json_objects(line).iter().find_map(entry_of)
}

/// Builds an entry from one JSON object; `None` when it has no id or URL.
pub(super) fn entry_of(v: &Value) -> Option<Entry> {
    let text = |k: &str| v.get(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
    let id = match v.get("id")? {
        Value::String(s) if !s.is_empty() => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => return None,
    };
    let url = text("webpage_url").or_else(|| text("url").filter(|u| u.starts_with("http")))?.to_string();
    let title = text("title").or_else(|| text("description")).unwrap_or("").lines().next().unwrap_or("").trim().to_string();
    let (posted_at, duration) = time_fields(v);
    Some(Entry { id, url, title, posted_at, duration, image_urls: Vec::new(), video_url: None, num: 0, photo: false })
}

/// Post time and duration in seconds from a yt-dlp JSON object.
pub(super) fn time_fields(v: &Value) -> (Option<u64>, Option<u64>) {
    let posted_at = v
        .get("timestamp")
        .and_then(Value::as_f64)
        .filter(|t| *t > 0.0)
        .map(|t| t as u64)
        .or_else(|| v.get("upload_date").and_then(Value::as_str).and_then(date_to_secs));
    let duration = v.get("duration").and_then(Value::as_f64).filter(|d| *d > 0.0).map(|d| d.round() as u64);
    (posted_at, duration)
}

/// Post time and duration from the JSON line `download_cmd` writes to its sidecar.
pub fn parse_meta(text: &str) -> (Option<u64>, Option<u64>) {
    text.lines()
        .map(str::trim)
        .filter(|l| l.starts_with('{'))
        .find_map(|l| serde_json::from_str::<Value>(l).ok())
        .map_or((None, None), |v| time_fields(&v))
}

/// Unix seconds of midnight UTC for a `YYYYMMDD` date.
pub(super) fn date_to_secs(s: &str) -> Option<u64> {
    if s.len() != 8 || !s.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let (y, m, d) = (s[0..4].parse().ok()?, s[4..6].parse().ok()?, s[6..8].parse().ok()?);
    let secs = chrono::NaiveDate::from_ymd_opt(y, m, d)?.and_hms_opt(0, 0, 0)?.and_utc().timestamp();
    u64::try_from(secs).ok()
}
