//! The command lines built from a Posts site's argument templates.

use super::*;

/// What the wildcards of a yt-dlp argument template stand for; blank where one does not apply.
#[derive(Default)]
pub(super) struct Wild<'a> {
    pub(super) url: &'a str,
    pub(super) dir: &'a str,
    pub(super) sec_uid: &'a str,
    pub(super) device_id: &'a str,
}

/// Replaces `{url}` and `{dir}` in each argument; the URL is appended if `{url}` is absent.
pub(super) fn expand(template: &str, url: &str, dir: &str) -> Vec<String> {
    expand_tokens(tokenize(template), &Wild { url, dir, ..Default::default() })
}

/// Replaces `{url}`, `{dir}`, `{secUid}`, `{deviceID}` and `{yt_dlp_dir}` in each argument; the URL is appended if there is no `{url}` or `{secUid}`.
pub(super) fn expand_tokens(tokens: Vec<String>, w: &Wild) -> Vec<String> {
    let has = |key: &str| tokens.iter().any(|t| t.contains(key));
    let append_url = !has("{url}") && !has("{secUid}");
    let yt_dlp_dir = if has("{yt_dlp_dir}") { crate::engine::exepath::bundled_dir("yt-dlp") } else { String::new() };
    let mut args: Vec<String> = tokens
        .iter()
        .map(|t| t.replace("{url}", w.url).replace("{dir}", w.dir).replace("{secUid}", w.sec_uid).replace("{deviceID}", w.device_id).replace("{yt_dlp_dir}", &yt_dlp_dir))
        .collect();
    if append_url {
        args.push(w.url.to_string());
    }
    args
}

/// Checker arguments for a profile or single post URL.
pub fn checker_cmd(site: &PostSite, url: &str) -> Vec<String> {
    expand_tokens(tokenize(site.checker_or_default()), &Wild { url, device_id: &site.device_id, ..Default::default() })
}

/// Checker arguments for one account; `{secUid}` is its TikTok id, or `@name` when the id is not known yet.
pub fn account_checker_cmd(site: &PostSite, acct: &Account) -> Vec<String> {
    let sec_uid = acct.channel_id.as_deref().map(str::trim).filter(|id| !id.is_empty()).map_or_else(|| format!("@{}", acct.name), str::to_string);
    expand_tokens(tokenize(site.checker_or_default()), &Wild { url: &acct.url, sec_uid: &sec_uid, device_id: &site.device_id, ..Default::default() })
}

/// Replaces `{url}` with the account's profile URL and `{gallery_dl_dir}` with the folder of the bundled gallery-dl executable.
pub(super) fn expand_gallery(template: &str, url: &str) -> Vec<String> {
    let profile = crate::posts::gallerydl::profile_url(url);
    let dir = if template.contains("{gallery_dl_dir}") { crate::engine::exepath::bundled_dir("gallery-dl") } else { String::new() };
    tokenize(template).into_iter().map(|t| t.replace("{url}", &profile).replace("{gallery_dl_dir}", &dir)).collect()
}

/// gallery-dl arguments that list the posts of a profile URL.
pub fn gallery_cmd(site: &PostSite, url: &str) -> Vec<String> {
    expand_gallery(site.gallery_dl_args_or_default(), url)
}

/// gallery-dl arguments of the fast check; `None` while it is off or has no arguments.
pub fn gallery_fast_cmd(site: &PostSite, url: &str) -> Option<Vec<String>> {
    let args = site.gallery_dl_fast_args.trim();
    (site.gallery_dl_fast && !args.is_empty()).then(|| expand_gallery(args, url))
}

/// gallery-dl arguments that download one post into `dir` as `{stem}_N.ext`, capped at `max_mb`.
pub fn gallery_download_cmd(site: &PostSite, url: &str, dir: &str, stem: &str, max_mb: Option<u64>) -> Vec<String> {
    let mut args = expand(site.gallery_dl_download_or_default(), url, dir);
    args.extend(["-D".to_string(), dir.to_string(), "-f".to_string(), format!("{stem}_{{num}}.{{extension}}")]);
    if let Some(mb) = max_mb {
        args.extend(["--filesize-max".to_string(), format!("{mb}M")]);
    }
    args
}

/// The `--user-agent` value in the site's checker arguments, if it has one.
pub fn checker_user_agent(site: &PostSite) -> Option<String> {
    let args = checker_cmd(site, "");
    let pos = args.iter().position(|a| a == "--user-agent");
    pos.and_then(|i| args.get(i + 1).cloned()).or_else(|| args.iter().find_map(|a| a.strip_prefix("--user-agent=").map(str::to_string)))
}

/// Download arguments for one post into `dir`, plus options that write the final file path and the post time and duration to `sidecar` and cap the size at `max_mb`.
pub fn download_cmd(site: &PostSite, url: &str, dir: &str, sidecar: &Path, max_mb: Option<u64>) -> Vec<String> {
    let mut args = expand_tokens(tokenize(site.download_or_default()), &Wild { url, dir, device_id: &site.device_id, ..Default::default() });
    if let Some(mb) = max_mb {
        args.extend(["--max-filesize".to_string(), format!("{mb}M")]);
    }
    let sidecar = sidecar.to_string_lossy().replace('%', "%%");
    for template in ["after_move:filepath", "after_move:%(.{timestamp,upload_date,duration})j"] {
        args.extend(["--print-to-file".to_string(), template.to_string(), sidecar.clone()]);
    }
    args
}

/// Paths in yt-dlp output or a sidecar file, last line first.
pub fn path_lines(text: &str) -> impl Iterator<Item = PathBuf> + '_ {
    text.lines().map(str::trim).rev().filter(|l| !l.is_empty()).map(PathBuf::from)
}

/// Arguments that print the stream playlist URL of one post.
pub fn m3u8_cmd(site: &PostSite, url: &str) -> Vec<String> {
    expand(site.m3u8_or_default(), url, "")
}
