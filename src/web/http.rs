//! The HTTP plumbing under the Web UI: responses, request bodies, media with byte ranges and the
//! static Svelte export. It knows nothing about Posts, streamers or files.

use serde_json::{json, Value};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};
use tiny_http::{Header, Request, Response, StatusCode};

const SECURITY_HEADERS: [(&str, &str); 3] =
    [("X-Frame-Options", "DENY"), ("Content-Security-Policy", "frame-ancestors 'none'"), ("Referrer-Policy", "no-referrer")];

pub(super) fn header_of(req: &Request, name: &str) -> Option<String> {
    req.headers().iter().find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name)).map(|h| h.value.as_str().to_string())
}

pub(super) fn send(req: Request, status: u16, body: Vec<u8>, content_type: &str, extra: &[(&str, String)]) {
    let mut resp = Response::from_data(body).with_status_code(status);
    let fixed = [("Content-Type", content_type), ("Cache-Control", "no-store"), ("X-Content-Type-Options", "nosniff")];
    for (k, v) in fixed.into_iter().chain(SECURITY_HEADERS).chain(extra.iter().map(|(k, v)| (*k, v.as_str()))) {
        if let Ok(h) = Header::from_bytes(k.as_bytes(), v.as_bytes()) {
            resp.add_header(h);
        }
    }
    let _ = req.respond(resp);
}

pub(super) fn send_json(req: Request, status: u16, value: Value) {
    send(req, status, value.to_string().into_bytes(), "application/json", &[]);
}

pub(super) fn send_json_with(req: Request, status: u16, value: Value, extra: &[(&str, String)]) {
    send(req, status, value.to_string().into_bytes(), "application/json", extra);
}

pub(super) fn json_error(req: Request, status: u16, message: &str) {
    send_json(req, status, json!({ "ok": false, "error": message }));
}

pub(super) fn require_auth(req: Request) {
    send(req, 401, Vec::new(), "text/plain", &[("WWW-Authenticate", "Basic realm=\"jj-dlp\"".to_string())]);
}

fn safe_rel_path(raw_path: &str) -> Option<PathBuf> {
    let decoded = percent_decode(raw_path);
    if decoded.contains('\0') || decoded.contains('\\') {
        return None;
    }
    let rel = decoded.trim_start_matches('/');
    let mut out = PathBuf::new();
    for comp in Path::new(rel).components() {
        match comp {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(out)
}

fn resolve_static_target(root: &Path, req_path: &str) -> Option<(PathBuf, u16)> {
    let canon_root = root.canonicalize().ok()?;
    let rel = safe_rel_path(req_path)?;
    if rel.as_os_str().is_empty() {
        let index = root.join("index.html");
        let canon = index.canonicalize().ok()?;
        return (canon.starts_with(&canon_root) && canon.is_file()).then_some((canon, 200));
    }

    let direct = root.join(&rel);
    let mut html_candidate = direct.clone().into_os_string();
    html_candidate.push(".html");
    let candidates = [direct.clone(), PathBuf::from(html_candidate), direct.join("index.html")];

    for cand in candidates {
        if cand.is_file() {
            if let Ok(canon) = cand.canonicalize() {
                if canon.starts_with(&canon_root) {
                    return Some((canon, 200));
                }
            }
        }
    }

    if !req_path.starts_with("/_next/") {
        let not_found = root.join("404.html");
        if not_found.is_file() {
            if let Ok(canon) = not_found.canonicalize() {
                if canon.starts_with(&canon_root) {
                    return Some((canon, 404));
                }
            }
        }
    }
    None
}

pub(super) fn serve_next_static(req: Request, req_path: &str, extra: &[(&str, String)]) {
    let Some(root) = super::web_dir() else {
        if req_path == "/" || req_path == "/index.html" {
            let html = r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>jj-dlp Web UI</title><style>body{font-family:system-ui,sans-serif;background:#0b0f17;color:#e5edf7;margin:0;padding:24px;line-height:1.5}main{max-width:560px;margin:40px auto;background:#131a26;border:1px solid #263248;border-radius:14px;padding:20px}code{background:#090d14;padding:2px 6px;border-radius:6px}</style></head><body><main><h2>jj-dlp Svelte Web UI API is running</h2><p>Static web bundle not found on this PC yet.</p><p>Build the Svelte app with <code>npm run build</code> and copy the generated <code>out/</code> folder contents into <code>bin/web-gui/</code> next to the <code>jj-dlp</code> executable, then refresh this page.</p></main></body></html>"#;
            return send(req, 200, html.as_bytes().to_vec(), "text/html; charset=utf-8", extra);
        }
        return send(req, 404, b"static web bundle not found".to_vec(), "text/plain", &[]);
    };

    let Some((target, status)) = resolve_static_target(&root, req_path) else {
        return send(req, 404, b"not found".to_vec(), "text/plain", &[]);
    };
    let Ok(file) = File::open(&target) else {
        return send(req, 404, b"not found".to_vec(), "text/plain", &[]);
    };

    let mime = mime_for_path(&target);
    let cache = if req_path.starts_with("/_next/static/") {
        "private, max-age=31536000, immutable"
    } else if mime.starts_with("text/html") {
        "no-store"
    } else {
        "private, max-age=3600"
    };

    let mut resp = Response::from_file(file).with_status_code(status);
    let fixed = [
        ("Content-Type", mime),
        ("Cache-Control", cache),
        ("X-Content-Type-Options", "nosniff"),
    ];
    for (k, v) in fixed.into_iter().chain(SECURITY_HEADERS).chain(extra.iter().map(|(k, v)| (*k, v.as_str()))) {
        if let Ok(h) = Header::from_bytes(k.as_bytes(), v.as_bytes()) {
            resp.add_header(h);
        }
    }
    let _ = req.respond(resp);
}

/// Reads a JSON body of at most `max` bytes, or the status and message to reject it with.
pub(super) fn read_json_body(req: &mut Request, body_len: Option<usize>, max: usize) -> Result<Value, (u16, &'static str)> {
    let len = match body_len {
        Some(n) if n > max => return Err((413, "request body too large")),
        Some(n) if n > 0 => n,
        _ => return Err((400, "missing request body")),
    };
    let mut raw = Vec::with_capacity(len);
    if req.as_reader().take(max as u64).read_to_end(&mut raw).is_err() {
        return Err((400, "unreadable request body"));
    }
    serde_json::from_slice::<Value>(&raw).map_err(|_| (400, "invalid JSON"))
}

pub(super) fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(b) = u8::from_str_radix(hex, 16) {
                    out.push(b);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub(super) fn mime_for_path(path: &Path) -> &'static str {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "webmanifest" => "application/manifest+json; charset=utf-8",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "txt" | "map" => "text/plain; charset=utf-8",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mkv" => "video/x-matroska",
        "ts" | "m2ts" | "mts" => "video/mp2t",
        "flv" => "video/x-flv",
        "avi" => "video/x-msvideo",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "aac" => "audio/aac",
        "ogg" | "opus" => "audio/ogg",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "avif" => "image/avif",
        _ => "application/octet-stream",
    }
}

fn parse_range(header: &str, total: u64) -> Option<(u64, u64)> {
    let spec = header.strip_prefix("bytes=")?.split(',').next()?.trim();
    let (start_s, end_s) = spec.split_once('-')?;
    if start_s.is_empty() {
        let suffix = end_s.parse::<u64>().ok()?.min(total);
        if suffix == 0 {
            return None;
        }
        Some((total - suffix, total - 1))
    } else {
        let start = start_s.parse::<u64>().ok()?;
        if start >= total {
            return None;
        }
        let end = if end_s.is_empty() { total - 1 } else { end_s.parse::<u64>().ok()?.min(total - 1) };
        (start <= end).then_some((start, end))
    }
}

pub(super) fn serve_file(req: Request, path: &Path, content_type: &str, range_header: Option<&str>) {
    let Ok(mut file) = File::open(path) else {
        return send(req, 404, b"file unavailable".to_vec(), "text/plain", &[]);
    };
    let Ok(meta) = file.metadata() else {
        return send(req, 500, b"cannot read file metadata".to_vec(), "text/plain", &[]);
    };
    let total = meta.len();
    if let Some(range) = range_header.and_then(|h| parse_range(h, total)) {
        let (start, end) = range;
        let len = end - start + 1;
        if file.seek(SeekFrom::Start(start)).is_err() {
            return send(req, 500, b"seek failed".to_vec(), "text/plain", &[]);
        }
        let mut headers = Vec::new();
        for (k, v) in [
            ("Content-Type", content_type.to_string()),
            ("Accept-Ranges", "bytes".to_string()),
            ("Content-Range", format!("bytes {start}-{end}/{total}")),
            ("Content-Length", len.to_string()),
            ("X-Content-Type-Options", "nosniff".to_string()),
            ("Cache-Control", "private, max-age=30".to_string()),
        ] {
            if let Ok(h) = Header::from_bytes(k.as_bytes(), v.as_bytes()) {
                headers.push(h);
            }
        }
        for (k, v) in SECURITY_HEADERS {
            if let Ok(h) = Header::from_bytes(k.as_bytes(), v.as_bytes()) {
                headers.push(h);
            }
        }
        let resp = Response::new(StatusCode(206), headers, file.take(len), Some(len as usize), None);
        let _ = req.respond(resp);
        return;
    }

    let mut resp = Response::from_file(file).with_status_code(200);
    for (k, v) in [
        ("Content-Type", content_type.to_string()),
        ("Accept-Ranges", "bytes".to_string()),
        ("X-Content-Type-Options", "nosniff".to_string()),
        ("Cache-Control", "private, max-age=30".to_string()),
    ] {
        if let Ok(h) = Header::from_bytes(k.as_bytes(), v.as_bytes()) {
            resp.add_header(h);
        }
    }
    for (k, v) in SECURITY_HEADERS {
        if let Ok(h) = Header::from_bytes(k.as_bytes(), v.as_bytes()) {
            resp.add_header(h);
        }
    }
    let _ = req.respond(resp);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn byte_range_parsing() {
        assert_eq!(parse_range("bytes=0-99", 1000), Some((0, 99)));
        assert_eq!(parse_range("bytes=500-", 1000), Some((500, 999)));
        assert_eq!(parse_range("bytes=-100", 1000), Some((900, 999)));
        assert_eq!(parse_range("bytes=1000-1200", 1000), None);
    }
}
