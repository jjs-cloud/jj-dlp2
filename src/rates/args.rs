//! Parses yt-dlp and gallery-dl option lists and says what each option does to the request count.

use crate::engine::template;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Tool {
    YtDlp,
    GalleryDl,
}

impl Tool {
    pub fn label(self) -> &'static str {
        match self {
            Tool::YtDlp => "yt-dlp",
            Tool::GalleryDl => "gallery-dl",
        }
    }
}

/// One option as typed: its flag and value.
#[derive(Clone, Debug, PartialEq)]
pub struct Opt {
    pub flag: String,
    pub value: Option<String>,
}

impl Opt {
    /// The option as it reads in a command.
    pub fn text(&self) -> String {
        match &self.value {
            Some(v) => format!("{} {}", self.flag, v),
            None => self.flag.clone(),
        }
    }
}

/// A parsed option list.
#[derive(Clone, Debug)]
pub struct Parsed {
    pub tool: Tool,
    pub opts: Vec<Opt>,
    pub positional: Vec<String>,
}

struct Def {
    names: &'static [&'static str],
    value: bool,
    note: &'static str,
}

const fn def(names: &'static [&'static str], value: bool, note: &'static str) -> Def {
    Def { names, value, note }
}

const NONE: &str = "No effect on the number of requests.";
const LOCAL: &str = "Works on local files only: no requests.";
const DOWNLOAD_ONLY: &str = "Only applies to downloads, not to checks.";

const YTDLP: &[Def] = &[
    def(&["--flat-playlist"], false, "Lists entries without opening each video: one request per page of results instead of several per video."),
    def(&["--no-flat-playlist"], false, "Opens every entry in a list: several requests per video."),
    def(&["--lazy-playlist"], false, "Processes entries as pages arrive; stops early once the limit is reached."),
    def(&["--no-lazy-playlist"], false, "Loads the whole list before processing it: every page is requested."),
    def(&["-j", "--dump-json"], false, "Prints one JSON line per entry and downloads nothing."),
    def(&["-J", "--dump-single-json"], false, "Prints one JSON document for the whole list and downloads nothing."),
    def(&["-s", "--simulate"], false, "Extracts without downloading."),
    def(&["--skip-download"], false, "Does not download the media."),
    def(&["--no-simulate"], false, "Downloads even while printing: a checker with this downloads every entry it lists."),
    def(&["--playlist-end"], true, "Stops after this entry number, which bounds how many result pages are requested."),
    def(&["--playlist-start"], true, "Starts at this entry; earlier entries are still paged through."),
    def(&["-I", "--playlist-items"], true, "Picks entries by number; the highest number sets how many pages are requested."),
    def(&["--no-playlist"], false, "Treats a video-in-playlist URL as the single video."),
    def(&["--sleep-requests"], true, "Waits this many seconds before every request after the first, including between URLs."),
    def(&["--sleep-interval", "--min-sleep-interval", "--max-sleep-interval", "--sleep-subtitles"], true, DOWNLOAD_ONLY),
    def(&["-R", "--retries", "--fragment-retries", "--file-access-retries"], true, DOWNLOAD_ONLY),
    def(&["--extractor-retries"], true, "Repeats a failed extraction this many times; each retry repeats its requests."),
    def(&["--wait-for-video"], true, "Keeps polling until a scheduled video starts: the check blocks and keeps sending requests."),
    def(&["--live-from-start"], false, "For live streams, asks for the fragment lists from the beginning."),
    def(&["--cookies-from-browser"], true, "Reads cookies from the browser's local files: no requests, but takes a second or more at the start of each process."),
    def(&["--cookies"], true, LOCAL),
    def(&["--user-agent", "--add-header", "--referer", "--impersonate"], true, NONE),
    def(&["--no-warnings", "--ignore-errors", "-i", "--no-abort-on-error", "-q", "--quiet", "--no-progress", "-v", "--verbose", "--no-colors", "--newline", "--no-part", "--no-mtime"], false, NONE),
    def(&["--print"], true, "Prints a field of each entry and implies --simulate."),
    def(&["-g", "--get-url"], false, "Prints the media URL, which needs the full video information."),
    def(&["--match-filter"], true, "Filters entries after listing; may need extra requests if a field is missing from a flat listing."),
    def(&["--dateafter", "--datebefore", "--date"], true, "Filters by upload date; a flat listing often lacks dates, which can force opening every video."),
    def(&["--break-on-existing", "--break-on-reject"], false, "Stops at the first already-known entry: no extra requests."),
    def(&["--download-archive"], true, LOCAL),
    def(&["--no-download-archive"], false, LOCAL),
    def(&["--max-downloads"], true, "Stops after this many downloads."),
    def(&["--extractor-args"], true, "Extractor-specific settings; some change which API clients run and so the request count."),
    def(&["--write-thumbnail", "--write-all-thumbnails", "--write-info-json", "--write-subs", "--write-auto-subs", "--write-comments", "--write-description", "--embed-thumbnail", "--embed-subs"], false, "Writes extra files: extra requests for every video."),
    def(&["-f", "--format", "-S", "--format-sort"], true, "Selects formats; the format list is still requested."),
    def(&["-o", "--output", "-P", "--paths", "--downloader", "--downloader-args", "--fixup", "--merge-output-format", "--replace-in-metadata", "--parse-metadata"], true, DOWNLOAD_ONLY),
    def(&["--proxy", "--socket-timeout", "--source-address"], true, NONE),
    def(&["-4", "--force-ipv4", "-6", "--force-ipv6", "--no-check-certificates"], false, NONE),
];

const GDL: &[Def] = &[
    def(&["--range", "--file-range", "--image-range"], true, "Limits files: the run stops after the last file in the range. Works on every site."),
    def(&["--post-range"], true, "Limits posts, but only on sites that report one post at a time. Where a whole profile is reported as one post it does nothing."),
    def(&["--child-range", "--chapter-range"], true, "Limits sub-items such as albums inside a profile."),
    def(&["-o", "--option"], true, "Sets an extractor option (KEY=VALUE); see the line for each key."),
    def(&["-j", "--dump-json"], false, "Prints the listing as JSON, all at once at the end, and downloads nothing."),
    def(&["-J", "--resolve-json"], false, "Like --dump-json, but also follows links into other extractors."),
    def(&["-s", "--simulate"], false, "Runs without downloading files."),
    def(&["--no-download"], false, "Does not download files."),
    def(&["-g", "--get-urls"], false, "Prints file URLs and downloads nothing."),
    def(&["-G", "--resolve-urls"], false, "Prints file URLs, following links into other extractors."),
    def(&["--cookies-from-browser"], true, "Reads cookies from the browser's local files: no requests."),
    def(&["-C", "--cookies"], true, LOCAL),
    def(&["--sleep-request"], true, "Waits this long before every request after the first. Replaces the site's built-in wait."),
    def(&["--sleep-extractor"], true, "Waits before starting each URL."),
    def(&["--sleep"], true, "Waits before each file download."),
    def(&["-R", "--retries", "--http-timeout"], true, "Repeats failed requests."),
    def(&["-A", "--abort"], true, "Stops after this many already-downloaded files; needs --download-archive."),
    def(&["--download-archive"], true, LOCAL),
    def(&["--filter", "--chapter-filter"], true, "Skips items after they were listed: it does not reduce requests."),
    def(&["--no-skip"], false, "Downloads files that already exist."),
    def(&["-v", "--verbose", "-q", "--quiet"], false, NONE),
    def(&["-d", "--destination", "-D", "--directory", "-f", "--filename"], true, DOWNLOAD_ONLY),
    def(&["--filesize-max", "--filesize-min"], true, DOWNLOAD_ONLY),
    def(&["--exec"], true, LOCAL),
    def(&["-u", "--username", "-p", "--password", "--proxy", "-a", "--user-agent"], true, NONE),
];

fn defs(tool: Tool) -> &'static [Def] {
    match tool {
        Tool::YtDlp => YTDLP,
        Tool::GalleryDl => GDL,
    }
}

fn find(tool: Tool, flag: &str) -> Option<&'static Def> {
    defs(tool).iter().find(|d| d.names.contains(&flag))
}

/// What a known option does; `None` when the app does not know it.
pub fn meaning(tool: Tool, flag: &str) -> Option<&'static str> {
    find(tool, flag).map(|d| d.note)
}

/// What a gallery-dl `-o KEY=VALUE` key does.
pub fn gdl_key_meaning(key: &str) -> Option<&'static str> {
    Some(match key {
        "include" => "Chooses which parts of an Instagram profile are listed (posts, reels, tagged, stories, highlights, ...); each part adds its own requests.",
        "pinned" => "Instagram: false skips pinned posts after they were fetched; they still use page space.",
        "max-posts" => "Instagram: stops after this many posts from the feed.",
        "videos" | "previews" | "audio" => "Changes which media is picked from a post; no extra listing requests.",
        "retweets" => "X: true also lists the reposts timeline, which is a second set of requests.",
        "replies" => "X: false skips the replies timeline; true (the default) adds a second timeline to a profile URL.",
        "quoted" | "conversations" => "X: true opens extra tweets for each quote or conversation: extra requests per tweet.",
        "text-tweets" => "X: true counts tweets without media, so ranges end sooner; false skips them while still reading their pages.",
        "limit" => "X: tweets per page; fewer per page means more requests.",
        "cards" => "X: how link cards are handled; ytdl hands them to yt-dlp.",
        "ratelimit" => "X: what to do when rate-limited.",
        "sleep-request" => "Waits before every request; replaces the site's built-in wait.",
        _ => return None,
    })
}

fn is_target(token: &str) -> bool {
    token.contains("{url") || token.contains("://") || token.starts_with("tiktokuser:")
}

/// Splits a command string into options and targets.
pub fn parse_str(tool: Tool, text: &str) -> Parsed {
    parse(tool, &template::tokenize(text))
}

/// Splits tokens into options (with their values) and targets.
pub fn parse(tool: Tool, tokens: &[String]) -> Parsed {
    let mut opts = Vec::new();
    let mut positional = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let tok = &tokens[i];
        let is_flag = tok.starts_with('-') && tok.len() > 1 && !is_target(tok);
        if !is_flag {
            positional.push(tok.clone());
            i += 1;
            continue;
        }
        let (flag, inline) = match tok.split_once('=') {
            Some((f, v)) if tok.starts_with("--") => (f.to_string(), Some(v.to_string())),
            _ => (tok.clone(), None),
        };
        let known = find(tool, &flag);
        let takes = known.is_some_and(|d| d.value);
        let value = if inline.is_some() {
            inline
        } else if takes {
            i += 1;
            tokens.get(i).cloned()
        } else if known.is_none() {
            match tokens.get(i + 1) {
                Some(next) if !next.starts_with('-') && !is_target(next) => {
                    i += 1;
                    Some(next.clone())
                }
                _ => None,
            }
        } else {
            None
        };
        opts.push(Opt { flag, value });
        i += 1;
    }
    Parsed { tool, opts, positional }
}

impl Parsed {
    pub fn has(&self, names: &[&str]) -> bool {
        self.opts.iter().any(|o| names.contains(&o.flag.as_str()))
    }

    /// The value of the last option named in `names`.
    pub fn value(&self, names: &[&str]) -> Option<&str> {
        self.opts.iter().rev().find(|o| names.contains(&o.flag.as_str())).and_then(|o| o.value.as_deref())
    }

    /// The last gallery-dl `-o key=value` for `key`.
    pub fn option(&self, key: &str) -> Option<String> {
        self.opts
            .iter()
            .rev()
            .filter(|o| o.flag == "-o" || o.flag == "--option")
            .filter_map(|o| o.value.as_deref())
            .find_map(|v| v.split_once('=').filter(|(k, _)| k.trim() == key).map(|(_, val)| val.trim().to_string()))
    }

    /// The first target that looks like a URL.
    pub fn first_url(&self) -> Option<&str> {
        self.positional.iter().map(String::as_str).find(|p| p.contains("://")).or_else(|| self.positional.first().map(String::as_str))
    }

    /// True when the command lists instead of downloading.
    pub fn lists_only(&self) -> bool {
        match self.tool {
            Tool::YtDlp => self.has(&["-j", "--dump-json", "-J", "--dump-single-json", "-s", "--simulate", "--skip-download", "--print", "-g", "--get-url"]) && !self.has(&["--no-simulate"]),
            Tool::GalleryDl => self.has(&["-j", "--dump-json", "-J", "--resolve-json", "-s", "--simulate", "--no-download", "-g", "--get-urls", "-G", "--resolve-urls"]),
        }
    }

    /// The highest entry number yt-dlp will list, from `--playlist-end` and `--playlist-items`.
    pub fn ytdlp_end(&self) -> Option<u32> {
        let end = self.value(&["--playlist-end"]).and_then(|v| v.trim().parse::<u32>().ok()).filter(|n| *n > 0);
        let items = self.value(&["-I", "--playlist-items"]).and_then(ytdlp_items_upper);
        match (end, items) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    pub fn file_range(&self) -> Option<u32> {
        self.value(&["--range", "--file-range", "--image-range"]).and_then(gdl_range_upper)
    }

    pub fn post_range(&self) -> Option<u32> {
        self.value(&["--post-range"]).and_then(gdl_range_upper)
    }

    pub fn has_file_range(&self) -> bool {
        self.has(&["--range", "--file-range", "--image-range"])
    }

    pub fn has_post_range(&self) -> bool {
        self.has(&["--post-range"])
    }

    /// The explicit wait between requests in seconds (the longest end of a range).
    pub fn sleep_secs(&self) -> Option<(f64, f64)> {
        let raw = match self.tool {
            Tool::YtDlp => self.value(&["--sleep-requests"]),
            Tool::GalleryDl => self.value(&["--sleep-request"]),
        }
        .map(str::to_string)
        .or_else(|| if self.tool == Tool::GalleryDl { self.option("sleep-request") } else { None })?;
        let (lo, hi) = match raw.split_once('-') {
            Some((a, b)) => (a.trim().parse::<f64>().ok()?, b.trim().parse::<f64>().ok()?),
            None => {
                let v = raw.trim().parse::<f64>().ok()?;
                (v, v)
            }
        };
        Some((lo.max(0.0), hi.max(lo).max(0.0)))
    }
}

/// The highest index of a gallery-dl range such as `1-5`, `3`, `-5` or `1:6`; `None` when open-ended.
pub fn gdl_range_upper(spec: &str) -> Option<u32> {
    let mut best = 0u32;
    for part in spec.split(',') {
        let part = part.trim();
        if part.is_empty() {
            return None;
        }
        let upper = if part.contains(':') {
            let stop = part.split(':').nth(1)?.trim();
            if stop.is_empty() { return None } else { stop.parse::<u32>().ok()?.checked_sub(1)? }
        } else if let Some((_, right)) = part.split_once('-') {
            let right = right.trim();
            if right.is_empty() { return None } else { right.parse::<u32>().ok()? }
        } else {
            part.parse::<u32>().ok()?
        };
        best = best.max(upper);
    }
    (best > 0).then_some(best)
}

/// The highest index of a yt-dlp item spec such as `1:5`, `1-5` or `3`; `None` when open-ended or counted from the end.
pub fn ytdlp_items_upper(spec: &str) -> Option<u32> {
    let mut best = 0u32;
    for part in spec.split(',') {
        let part = part.trim();
        if part.is_empty() || part.starts_with('-') {
            return None;
        }
        let upper = if part.contains(':') {
            let stop = part.split(':').nth(1)?.trim();
            if stop.is_empty() { return None } else { stop.parse::<u32>().ok()? }
        } else if let Some((_, right)) = part.split_once('-') {
            let right = right.trim();
            if right.is_empty() { return None } else { right.parse::<u32>().ok()? }
        } else {
            part.parse::<u32>().ok()?
        };
        best = best.max(upper);
    }
    (best > 0).then_some(best)
}

/// Joins tokens back into a command string, quoting tokens that need it.
pub fn join(tokens: &[String]) -> String {
    tokens
        .iter()
        .map(|t| if t.is_empty() || t.chars().any(|c| c.is_whitespace() || c == '"' || c == '\'') { format!("\"{}\"", t.replace('"', "\\\"")) } else { t.clone() })
        .collect::<Vec<_>>()
        .join(" ")
}

/// `text` with `new` inserted before the last `{url}` or `{urls}` target (appended when there is none).
pub fn insert_before_target(text: &str, new: &str) -> String {
    let mut tokens = template::tokenize(text);
    let at = tokens.iter().rposition(|t| t.contains("{url")).unwrap_or(tokens.len());
    for (k, piece) in template::tokenize(new).into_iter().enumerate() {
        tokens.insert(at + k, piece);
    }
    join(&tokens)
}

/// `text` with every token equal to `from` replaced by `to`.
pub fn replace_token(text: &str, from: &str, to: &str) -> String {
    let tokens: Vec<String> = template::tokenize(text).into_iter().map(|t| if t == from { to.to_string() } else { t }).collect();
    join(&tokens)
}

/// `text` without the options in `names`; `takes_value` removes the value after each too.
pub fn remove_option(text: &str, names: &[&str], takes_value: bool) -> String {
    let tokens = template::tokenize(text);
    let mut out = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let t = &tokens[i];
        let bare = t.split_once('=').map_or(t.as_str(), |(f, _)| f);
        if names.contains(&bare) {
            if takes_value && !t.contains('=') {
                i += 1;
            }
        } else {
            out.push(t.clone());
        }
        i += 1;
    }
    join(&out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gallery_ranges() {
        assert_eq!(gdl_range_upper("1-5"), Some(5));
        assert_eq!(gdl_range_upper("3"), Some(3));
        assert_eq!(gdl_range_upper("-4"), Some(4));
        assert_eq!(gdl_range_upper("1:6"), Some(5));
        assert_eq!(gdl_range_upper("2-"), None);
        assert_eq!(gdl_range_upper("1-3,7-9"), Some(9));
    }

    #[test]
    fn ytdlp_item_specs() {
        assert_eq!(ytdlp_items_upper("1:5"), Some(5));
        assert_eq!(ytdlp_items_upper("1-3,7"), Some(7));
        assert_eq!(ytdlp_items_upper("-5::2"), None);
        assert_eq!(ytdlp_items_upper("2:"), None);
    }

    #[test]
    fn parses_gallery_options() {
        let p = parse_str(Tool::GalleryDl, "--cookies-from-browser firefox --resolve-json --option include=posts --option pinned=false --post-range 1-5 {url}");
        assert_eq!(p.post_range(), Some(5));
        assert_eq!(p.option("include").as_deref(), Some("posts"));
        assert_eq!(p.option("pinned").as_deref(), Some("false"));
        assert_eq!(p.positional, vec!["{url}".to_string()]);
        assert!(p.lists_only());
    }

    #[test]
    fn parses_ytdlp_options() {
        let p = parse_str(Tool::YtDlp, "--no-warnings --flat-playlist --dump-json --playlist-end 5 --sleep-requests 1.5 {url}");
        assert_eq!(p.ytdlp_end(), Some(5));
        assert_eq!(p.sleep_secs(), Some((1.5, 1.5)));
        assert!(p.lists_only());
        assert_eq!(p.first_url(), Some("{url}"));
    }

    #[test]
    fn edits_keep_quoting() {
        let s = "--user-agent \"Mozilla 5.0\" --dump-json {url}";
        assert_eq!(insert_before_target(s, "--flat-playlist"), "--user-agent \"Mozilla 5.0\" --dump-json --flat-playlist {url}");
        assert_eq!(remove_option("--sleep-request 2 --dump-json {url}", &["--sleep-request"], true), "--dump-json {url}");
        assert_eq!(replace_token("--post-range 1-5 {url}", "--post-range", "--range"), "--range 1-5 {url}");
    }
}
