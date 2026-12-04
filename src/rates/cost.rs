//! Request-cost model: how many requests a yt-dlp or gallery-dl command makes, from its options and the site's extractor.

use super::args::{self, Parsed, Tool};
use super::hosts;
use serde::{Deserialize, Serialize};

/// Nominal extra pages shown for a listing with no limit.
const OPEN_PAGES: u32 = 40;
/// Requests per Instagram page of posts or reels.
const IG_PAGE: u32 = 12;
/// Tweets per X timeline page.
const X_PAGE: u32 = 50;
/// Videos per YouTube tab page.
const YT_PAGE: u32 = 30;
/// Posts per TikTok API page.
const TT_PAGE: u32 = 15;
/// Videos per Twitch GraphQL page.
const TW_PAGE: u32 = 100;
/// Instagram's built-in wait before each request, in seconds.
pub const IG_SLEEP: (f64, f64) = (6.0, 12.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Sev {
    Info,
    Warn,
    High,
}

impl Sev {
    pub fn label(self) -> &'static str {
        match self {
            Sev::Info => "Note",
            Sev::Warn => "Warning",
            Sev::High => "Problem",
        }
    }
}

/// What a risk is about, so a fix can be matched to it.
#[derive(Clone, Debug, PartialEq)]
pub enum RiskKind {
    Downloads,
    Unbounded,
    PostRangeIgnored,
    PostRangePartial,
    RangeLarge,
    SleepBelowDefault,
    IncludeBroad,
    ProfileTimelines,
    NotFlat,
    NoPlaylistEnd,
    PlaylistEndLarge,
    WaitForVideo,
    WriteExtras,
    RetriesHigh,
    YoutubeRootTabs,
    Unknown,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Risk {
    pub sev: Sev,
    pub kind: RiskKind,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    /// yt-dlp checking whether streams are live, one URL per streamer.
    LiveCheck,
    /// Listing the newest posts of one account or profile.
    Listing,
}

#[derive(Clone, Debug)]
pub struct CostCtx {
    pub platform: String,
    pub url: String,
    pub purpose: Purpose,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub what: String,
    pub lo: u32,
    pub hi: u32,
}

/// What one run of a command costs for one item (one streamer or one account).
#[derive(Clone, Debug, Default)]
pub struct Cost {
    pub lo: u32,
    pub hi: u32,
    pub lines: Vec<Line>,
    /// Extra requests when the item is live or has new posts.
    pub active_lo: u32,
    pub active_hi: u32,
    pub active_lines: Vec<Line>,
    /// No limit on how many pages are requested.
    pub unbounded: bool,
    /// False when the app has no extractor model for the site and is guessing.
    pub known: bool,
    pub sleep_lo: f64,
    pub sleep_hi: f64,
    pub sleep_source: String,
    pub max_posts: Option<u32>,
    pub max_files: Option<u32>,
    pub max_entries: Option<u32>,
    /// Option text and what it does here.
    pub effects: Vec<(String, String)>,
    pub risks: Vec<Risk>,
}

impl Cost {
    pub fn mid(&self) -> f64 {
        (self.lo + self.hi) as f64 / 2.0
    }

    pub fn active_mid(&self) -> f64 {
        (self.active_lo + self.active_hi) as f64 / 2.0
    }

    pub fn sleep_mid(&self) -> f64 {
        (self.sleep_lo + self.sleep_hi) / 2.0
    }

    /// Seconds one run takes when each request takes `per_request` and the waits are included.
    pub fn est_secs(&self, per_request: f64) -> f64 {
        let r = self.mid();
        r * per_request + (r - 1.0).max(0.0) * self.sleep_mid()
    }

    fn add(&mut self, what: impl Into<String>, lo: u32, hi: u32) {
        self.lo += lo;
        self.hi += hi;
        self.lines.push(Line { what: what.into(), lo, hi });
    }

    fn add_active(&mut self, what: impl Into<String>, lo: u32, hi: u32) {
        self.active_lo += lo;
        self.active_hi += hi;
        self.active_lines.push(Line { what: what.into(), lo, hi });
    }

    fn effect(&mut self, option: impl Into<String>, text: impl Into<String>) {
        self.effects.push((option.into(), text.into()));
    }

    fn risk(&mut self, sev: Sev, kind: RiskKind, text: impl Into<String>) {
        self.risks.push(Risk { sev, kind, text: text.into() });
    }

    /// The requests as text, such as "3" or "2-4".
    pub fn range_text(&self) -> String {
        range_text(self.lo, self.hi, self.unbounded)
    }

    pub fn active_text(&self) -> String {
        if self.active_hi == 0 { "none".into() } else { format!("+{}", range_text(self.active_lo, self.active_hi, false)) }
    }
}

pub fn range_text(lo: u32, hi: u32, open: bool) -> String {
    if open {
        format!("{lo}+")
    } else if lo == hi {
        lo.to_string()
    } else {
        format!("{lo}-{hi}")
    }
}

fn ceil_div(a: u32, b: u32) -> u32 {
    a.div_ceil(b.max(1))
}

/// The host of `url` without `www.` and the port, lowercase.
pub fn host_of(url: &str) -> String {
    let rest = url.split("://").nth(1).unwrap_or(url);
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.rsplit('@').next().unwrap_or(host);
    let host = host.split(':').next().unwrap_or(host).to_ascii_lowercase();
    host.strip_prefix("www.").map(str::to_string).unwrap_or(host)
}

fn host_is(host: &str, domain: &str) -> bool {
    host == domain || host.ends_with(&format!(".{domain}"))
}

/// The platform slug and label for a URL, falling back to the built-in site key.
pub fn platform_of(url: &str, site_key: &str) -> (String, String) {
    let host = host_of(url);
    let known = [
        ("instagram.com", "instagram", "Instagram"),
        ("x.com", "twitter", "X (Twitter)"),
        ("twitter.com", "twitter", "X (Twitter)"),
        ("tiktok.com", "tiktok", "TikTok"),
        ("youtube.com", "youtube", "YouTube"),
        ("youtu.be", "youtube", "YouTube"),
        ("twitch.tv", "twitch", "Twitch"),
        ("kick.com", "kick", "Kick"),
        ("chaturbate.com", "chaturbate", "Chaturbate"),
        ("snapchat.com", "snapchat", "Snapchat"),
    ];
    for (domain, slug, label) in known {
        if host_is(&host, domain) {
            return (slug.into(), label.into());
        }
    }
    let by_key = match site_key {
        "twitch" | "twitch_vods" => Some(("twitch", "Twitch")),
        "youtube" | "youtube_shorts" | "youtube_videos" => Some(("youtube", "YouTube")),
        "tiktok" => Some(("tiktok", "TikTok")),
        "kick" => Some(("kick", "Kick")),
        "chaturbate" => Some(("chaturbate", "Chaturbate")),
        "twitter_x" => Some(("twitter", "X (Twitter)")),
        "instagram" => Some(("instagram", "Instagram")),
        "snapchat" => Some(("snapchat", "Snapchat")),
        _ => None,
    };
    match by_key {
        Some((slug, label)) => (slug.into(), label.into()),
        None if !host.is_empty() => (host.clone(), host),
        None => ("custom".into(), "Custom".into()),
    }
}

/// How gallery-dl counts posts on `host`: `Some(true)` when `--post-range` cannot limit it, `Some(false)` when only some URLs can be limited.
pub fn post_range_ignored(host: &str) -> Option<bool> {
    if hosts::POST_RANGE_IGNORED.iter().any(|h| host_is(host, h)) {
        Some(true)
    } else if hosts::POST_RANGE_PARTIAL.iter().any(|h| host_is(host, h)) {
        Some(false)
    } else {
        None
    }
}

/// How `--post-range` behaves on a platform; Instagram and X were checked by hand and always count one post at a time.
fn range_class(platform: &str, host: &str) -> Option<bool> {
    if matches!(platform, "instagram" | "twitter") { None } else { post_range_ignored(host) }
}

/// Estimates the requests, waits and output a run of `p` has, for the site in `ctx`.
pub fn estimate(p: &Parsed, ctx: &CostCtx) -> Cost {
    let mut c = Cost { known: true, ..Default::default() };
    match p.tool {
        Tool::YtDlp => ytdlp(&mut c, p, ctx),
        Tool::GalleryDl => gallery(&mut c, p, ctx),
    }
    lint(&mut c, p, ctx);
    c
}

// ---------------------------------------------------------------- yt-dlp

#[derive(Clone, Copy, PartialEq)]
enum YtKind {
    Live,
    Watch,
    Playlist,
    Root,
    Tab,
}

fn yt_kind(url: &str) -> YtKind {
    let path = url.split("://").nth(1).unwrap_or(url).split(['?', '#']).next().unwrap_or("");
    let segs: Vec<&str> = path.split('/').skip(1).filter(|s| !s.is_empty()).collect();
    if path.contains("/watch") || path.contains("youtu.be") {
        return YtKind::Watch;
    }
    if segs.first() == Some(&"playlist") {
        return YtKind::Playlist;
    }
    let after = match segs.first().map(|s| *s) {
        Some(s) if s.starts_with('@') => 1,
        Some("channel" | "c" | "user") => 2,
        _ => 1,
    };
    match segs.get(after).copied() {
        None => YtKind::Root,
        Some("live") => YtKind::Live,
        Some(_) => YtKind::Tab,
    }
}

fn ytdlp(c: &mut Cost, p: &Parsed, ctx: &CostCtx) {
    if let Some((lo, hi)) = p.sleep_secs() {
        c.sleep_lo = lo;
        c.sleep_hi = hi;
        c.sleep_source = "--sleep-requests".into();
        c.effect(format!("--sleep-requests {}", fmt_num(hi)), format!("waits {} s before every request after the first, including between URLs", fmt_num(hi)));
    }
    match ctx.purpose {
        Purpose::LiveCheck => ytdlp_live(c, ctx),
        Purpose::Listing => ytdlp_list(c, p, ctx),
    }
}

fn ytdlp_live(c: &mut Cost, ctx: &CostCtx) {
    match ctx.platform.as_str() {
        "twitch" => {
            c.add("Channel status (one batched GraphQL call)", 1, 1);
            c.add_active("Access token + HLS master playlist when live", 2, 2);
        }
        "kick" => {
            c.add("Channel API call", 1, 1);
            c.add_active("HLS master playlist when live", 1, 1);
        }
        "chaturbate" => {
            c.add("Room API call", 1, 1);
            c.add_active("HLS master playlist when live (+1 if the page fallback runs)", 1, 2);
        }
        "tiktok" => {
            c.add("Profile page", 1, 1);
            c.add_active("Room info API when live", 1, 2);
        }
        "youtube" => {
            c.add("Channel /live page", 1, 2);
            c.add_active("Watch page, two player API calls and HLS manifests when live", 3, 5);
        }
        "twitter" => {
            c.add("Broadcast status call", 1, 1);
            c.add_active("Stream status + HLS playlist when live", 2, 2);
        }
        _ => {
            c.known = false;
            c.add("Status call (assumed: no model for this site)", 1, 1);
            c.add_active("Stream playlist when live (assumed)", 1, 2);
        }
    }
    c.max_entries = Some(1);
}

fn ytdlp_list(c: &mut Cost, p: &Parsed, ctx: &CostCtx) {
    let flat = p.has(&["--flat-playlist"]) && !p.has(&["--no-flat-playlist"]);
    let end = p.ytdlp_end();
    let n = end.unwrap_or(0);
    if flat {
        c.effect("--flat-playlist", "entries are listed without opening each video");
    } else {
        c.effect("(no --flat-playlist)", "every listed video is opened: several requests per video");
    }
    if let Some(e) = end {
        c.effect(format!("--playlist-end {e}"), format!("stops after {e} entries"));
    }
    c.unbounded = end.is_none();
    match ctx.platform.as_str() {
        "youtube" => {
            let kind = yt_kind(&ctx.url);
            match kind {
                YtKind::Root => {
                    c.add("Channel tabs: Videos, Streams and Shorts, one page each", 1, 3);
                    c.effect("channel URL without a tab", "yt-dlp also opens the Streams and Shorts tabs");
                }
                _ => c.add("Tab page", 1, 1),
            }
            let pages = if end.is_some() { ceil_div(n, YT_PAGE).max(1) } else { OPEN_PAGES };
            if pages > 1 {
                c.add(format!("More pages ({YT_PAGE} videos per page)"), if end.is_some() { pages - 1 } else { 0 }, pages - 1);
            } else if end.is_some() {
                c.effect("page size", format!("{n} entries fit in the first page of {YT_PAGE}"));
            }
            if !flat {
                let each = if end.is_some() { n.max(1) } else { OPEN_PAGES * YT_PAGE };
                c.add("Full extraction of each video (watch page, player API, manifests)", each * 4, each * 6);
            }
            c.max_entries = end.map(|e| if kind == YtKind::Root { e * 3 } else { e });
        }
        "tiktok" => {
            c.add("Profile page (finds the user id)", 1, 1);
            let pages = if end.is_some() { ceil_div(n, TT_PAGE).max(1) } else { OPEN_PAGES };
            c.add(format!("Posts API pages ({TT_PAGE} per page)"), if end.is_some() { pages } else { 1 }, pages);
            c.add("Empty 7-day windows when the account has not posted (+1 each)", 0, if end.is_some() { 8 } else { 0 });
            if !flat {
                let each = if end.is_some() { n.max(1) } else { OPEN_PAGES * TT_PAGE };
                c.add("Full extraction of each video", each * 2, each * 3);
            }
            c.max_entries = end;
        }
        "twitch" => {
            let pages = if end.is_some() { ceil_div(n, TW_PAGE).max(1) } else { OPEN_PAGES };
            c.add(format!("Videos GraphQL pages ({TW_PAGE} per page)"), if end.is_some() { pages } else { 1 }, pages);
            if !flat {
                let each = if end.is_some() { n.max(1) } else { OPEN_PAGES * TW_PAGE };
                c.add("Full extraction of each video", each * 2, each * 4);
            }
            c.max_entries = end;
        }
        _ => {
            c.known = false;
            let pages = if end.is_some() { ceil_div(n, 25).max(1) } else { OPEN_PAGES };
            c.add("Listing pages (assumed: no model for this site)", 1, pages);
            if !flat {
                let each = if end.is_some() { n.max(1) } else { OPEN_PAGES * 25 };
                c.add("Full extraction of each entry (assumed)", each * 2, each * 6);
            }
            c.max_entries = end;
        }
    }
}

// ---------------------------------------------------------------- gallery-dl

fn gallery(c: &mut Cost, p: &Parsed, ctx: &CostCtx) {
    let host = host_of(&ctx.url);
    let ignored = range_class(&ctx.platform, &host);
    let post_end = p.post_range().filter(|_| ignored != Some(true));
    let file_end = p.file_range();
    let max_posts_opt = p.option("max-posts").and_then(|v| v.parse::<u32>().ok()).filter(|n| *n > 0);
    let bound = [post_end, file_end, max_posts_opt].into_iter().flatten().min();
    c.max_posts = post_end.into_iter().chain(max_posts_opt).min();
    c.max_files = file_end;
    c.max_entries = file_end;
    c.unbounded = bound.is_none();
    if let Some(v) = p.value(&["--post-range"]) {
        match ignored {
            Some(true) => c.effect(format!("--post-range {v}"), format!("does nothing on {host}: the whole profile is reported as one post. Use --range to limit files")),
            _ => c.effect(format!("--post-range {v}"), format!("stops after {} posts", post_end.map_or("?".to_string(), |n| n.to_string()))),
        }
    }
    if let Some(v) = p.value(&["--range", "--file-range", "--image-range"]) {
        c.effect(format!("--range {v}"), format!("stops after {} files", file_end.map_or("?".to_string(), |n| n.to_string())));
    }
    if let Some((lo, hi)) = p.sleep_secs() {
        c.sleep_lo = lo;
        c.sleep_hi = hi;
        c.sleep_source = "--sleep-request".into();
        c.effect(format!("--sleep-request {}", fmt_num(hi)), "replaces the site's built-in wait before every request".to_string());
    }
    match ctx.platform.as_str() {
        "instagram" => gallery_instagram(c, p, ctx, bound),
        "twitter" => gallery_twitter(c, p, ctx, bound),
        "snapchat" => {
            c.add("Profile page (stories and spotlights are read from it)", 1, 1);
            c.effect("requests", "always one request; only the amount of output depends on your range options");
        }
        _ => {
            c.known = false;
            let hi = match bound {
                Some(n) => 1 + ceil_div(n, 20),
                None => OPEN_PAGES,
            };
            c.add("Listing requests (assumed: no model for this site)", 1, hi);
        }
    }
}

/// Which Instagram parts the command lists.
fn ig_parts(p: &Parsed, url: &str) -> Vec<String> {
    let path = url.split("://").nth(1).unwrap_or(url).split(['?', '#']).next().unwrap_or("");
    let segs: Vec<&str> = path.split('/').skip(1).filter(|s| !s.is_empty()).collect();
    let tabs = ["posts", "reels", "tagged", "reposts", "highlights", "info", "avatar", "stories"];
    if segs.first() == Some(&"stories") {
        return vec!["stories".into()];
    }
    if let Some(tab) = segs.get(1).filter(|s| tabs.contains(*s)) {
        return vec![tab.to_string()];
    }
    let include = p.option("include").unwrap_or_else(|| "posts".into());
    if matches!(include.trim(), "all" | "everything") {
        return tabs.iter().map(|s| s.to_string()).collect();
    }
    include.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}

fn gallery_instagram(c: &mut Cost, p: &Parsed, ctx: &CostCtx, bound: Option<u32>) {
    let parts = ig_parts(p, &ctx.url);
    let skip_pinned = p.option("pinned").is_some_and(|v| v == "false");
    let spare = if skip_pinned { 3 } else { 0 };
    c.add("User lookup (profile page + user id), once per process", 2, 2);
    if c.sleep_source.is_empty() {
        c.sleep_lo = IG_SLEEP.0;
        c.sleep_hi = IG_SLEEP.1;
        c.sleep_source = "built into gallery-dl for Instagram".into();
    }
    if let Some(inc) = p.option("include") {
        c.effect(format!("-o include={inc}"), format!("lists: {}", parts.join(", ")));
    }
    if skip_pinned {
        c.effect("-o pinned=false", "pinned posts are fetched, then skipped; they use up to 3 slots of the first page");
    }
    for part in &parts {
        match part.as_str() {
            "posts" | "photos" => {
                let (lo, hi) = bound.map_or((1, OPEN_PAGES), |n| (ceil_div(n, IG_PAGE).max(1), ceil_div(n + spare, IG_PAGE).max(1)));
                c.add(format!("Feed pages ({IG_PAGE} posts per page)"), lo, hi);
                if let Some(n) = bound {
                    c.effect(format!("{n} posts"), format!("{} feed page(s): up to {IG_PAGE} posts come in each", hi));
                }
            }
            "reels" => {
                let (lo, hi) = bound.map_or((1, OPEN_PAGES), |n| (ceil_div(n, IG_PAGE).max(1), ceil_div(n + spare, IG_PAGE).max(1)));
                c.add(format!("Reels pages ({IG_PAGE} per page)"), lo, hi);
                let (mlo, mhi) = bound.map_or((1, OPEN_PAGES * IG_PAGE), |n| (n, n + spare));
                c.add("One media request for every reel that is read", mlo, mhi);
            }
            "tagged" | "reposts" => {
                let (lo, hi) = bound.map_or((1, OPEN_PAGES), |n| (ceil_div(n, IG_PAGE).max(1), ceil_div(n + spare, IG_PAGE).max(1)));
                c.add(format!("{} pages ({IG_PAGE} per page)", capitalize(part)), lo, hi);
            }
            "stories" => c.add("Stories tray and stories", 1, 2),
            "highlights" => c.add("Highlights tray + one request per highlight (assumes up to 10)", 1, 11),
            "info" | "avatar" => c.add(format!("{} (uses the user lookup)", capitalize(part)), 0, 1),
            other => c.add(format!("Unknown include '{other}'"), 0, 1),
        }
    }
    c.unbounded = bound.is_none() && parts.iter().any(|x| matches!(x.as_str(), "posts" | "photos" | "reels" | "tagged" | "reposts"));
}

fn gallery_twitter(c: &mut Cost, p: &Parsed, ctx: &CostCtx, bound: Option<u32>) {
    let path = ctx.url.split("://").nth(1).unwrap_or(&ctx.url).split(['?', '#']).next().unwrap_or("");
    let segs: Vec<&str> = path.split('/').skip(1).filter(|s| !s.is_empty()).collect();
    let tab = segs.get(1).copied();
    let replies_on = p.option("replies").map_or(true, |v| v != "false");
    let retweets_on = p.option("retweets").is_some_and(|v| v == "true");
    let text_tweets = p.option("text-tweets").is_some_and(|v| v == "true");
    let per_page = p.option("limit").and_then(|v| v.parse::<u32>().ok()).filter(|n| *n > 0).unwrap_or(X_PAGE);
    let mut timelines: Vec<&str> = Vec::new();
    match tab {
        None => {
            timelines.push("tweets");
            if retweets_on {
                timelines.push("reposts");
            }
            if replies_on {
                timelines.push("replies");
            }
            c.effect("profile URL without a tab", format!("lists {} timeline(s): {}", timelines.len(), timelines.join(", ")));
        }
        Some("tweets" | "timeline") => timelines.push("tweets"),
        Some("with_replies") => timelines.push("replies"),
        Some("media") => timelines.push("media"),
        Some(other) => timelines.push(other),
    }
    c.add("User lookup (UserByScreenName), once per process", 1, 1);
    c.effect("built-in wait", "none: gallery-dl waits only after X answers with a rate limit");
    for name in timelines {
        let (lo, hi) = match bound {
            Some(n) if text_tweets || name == "media" => (ceil_div(n, per_page).max(1), ceil_div(n, per_page).max(1)),
            Some(n) => (1, ceil_div(n * 5, per_page).max(1)),
            None => (1, OPEN_PAGES + 24),
        };
        c.add(format!("{} timeline pages ({per_page} tweets per page)", capitalize(name)), lo, hi);
    }
    if bound.is_some() && !text_tweets {
        c.effect("range counts media tweets", "tweets without media are skipped but still read, so a quiet profile can need more pages");
    }
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(f) => f.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn fmt_num(v: f64) -> String {
    if (v - v.round()).abs() < f64::EPSILON { format!("{}", v as i64) } else { format!("{v}") }
}

// ---------------------------------------------------------------- risks

fn lint(c: &mut Cost, p: &Parsed, ctx: &CostCtx) {
    match p.tool {
        Tool::YtDlp => lint_ytdlp(c, p, ctx),
        Tool::GalleryDl => lint_gallery(c, p, ctx),
    }
    let tool = p.tool;
    for o in &p.opts {
        let known = match tool {
            Tool::GalleryDl if o.flag == "-o" || o.flag == "--option" => o.value.as_deref().and_then(|v| v.split_once('=')).is_some_and(|(k, _)| args::gdl_key_meaning(k.trim()).is_some()),
            _ => args::meaning(tool, &o.flag).is_some(),
        };
        if !known {
            c.risk(Sev::Info, RiskKind::Unknown, format!("{} is not in the app's option catalog, so its effect on requests is not counted.", o.text()));
        }
    }
}

fn lint_ytdlp(c: &mut Cost, p: &Parsed, ctx: &CostCtx) {
    if !p.lists_only() {
        c.risk(Sev::High, RiskKind::Downloads, "No --dump-json, --simulate or --skip-download, or --no-simulate is set: this command downloads every entry it finds.");
    }
    if p.has(&["--wait-for-video"]) {
        c.risk(Sev::High, RiskKind::WaitForVideo, "--wait-for-video keeps the check running and polling until a video starts.");
    }
    if p.has(&["--write-thumbnail", "--write-all-thumbnails", "--write-info-json", "--write-subs", "--write-auto-subs", "--write-comments", "--write-description"]) {
        c.risk(Sev::Warn, RiskKind::WriteExtras, "A --write-* option adds requests for every video.");
    }
    if p.value(&["--extractor-retries"]).and_then(|v| v.parse::<u32>().ok()).is_some_and(|n| n > 5) {
        c.risk(Sev::Warn, RiskKind::RetriesHigh, "--extractor-retries above 5 repeats a failing check many times.");
    }
    if ctx.purpose == Purpose::Listing {
        let flat = p.has(&["--flat-playlist"]) && !p.has(&["--no-flat-playlist"]);
        let end = p.ytdlp_end();
        if !flat {
            c.risk(Sev::High, RiskKind::NotFlat, "No --flat-playlist: every listed video is fully opened, several requests each.");
        }
        match end {
            None => c.risk(Sev::High, RiskKind::NoPlaylistEnd, "No --playlist-end: the whole channel is listed, page after page."),
            Some(n) if n > 100 => c.risk(Sev::High, RiskKind::PlaylistEndLarge, format!("--playlist-end {n} lists {n} entries every check.")),
            Some(n) if n > 30 => c.risk(Sev::Warn, RiskKind::PlaylistEndLarge, format!("--playlist-end {n} needs {} pages every check.", ceil_div(n, 30))),
            _ => {}
        }
        if ctx.platform == "youtube" && yt_kind(&ctx.url) == YtKind::Root {
            c.risk(Sev::Warn, RiskKind::YoutubeRootTabs, "A channel URL without /videos also opens the Streams and Shorts tabs: three times the requests.");
        }
    }
}

fn lint_gallery(c: &mut Cost, p: &Parsed, ctx: &CostCtx) {
    let host = host_of(&ctx.url);
    if !p.lists_only() {
        c.risk(Sev::High, RiskKind::Downloads, "No --dump-json, --resolve-json, --simulate or --no-download: this command downloads every file it finds.");
    }
    let ignored = range_class(&ctx.platform, &host);
    let has_limit = p.has_file_range() || (p.has_post_range() && ignored != Some(true)) || p.has(&["--child-range", "--chapter-range"]) || p.option("max-posts").is_some();
    if p.has_post_range() && !p.has_file_range() {
        match ignored {
            Some(true) => c.risk(Sev::High, RiskKind::PostRangeIgnored, format!("--post-range does nothing on {host}: the whole profile counts as one post, so everything is listed. Use --range instead.")),
            Some(false) => c.risk(Sev::Warn, RiskKind::PostRangePartial, format!("--post-range only limits some {host} URLs. Use --range to be sure the number of files is capped.")),
            None => {}
        }
    }
    if !has_limit {
        c.risk(Sev::High, RiskKind::Unbounded, "No --range or --post-range: the whole profile is listed.");
    }
    for upper in [p.file_range(), p.post_range()].into_iter().flatten() {
        if upper > 200 {
            c.risk(Sev::High, RiskKind::RangeLarge, format!("A range up to {upper} lists that many items every check."));
        } else if upper > 50 {
            c.risk(Sev::Warn, RiskKind::RangeLarge, format!("A range up to {upper} lists that many items every check."));
        }
    }
    if ctx.platform == "instagram" {
        if let Some((_, hi)) = p.sleep_secs() {
            if hi < IG_SLEEP.0 {
                c.risk(Sev::High, RiskKind::SleepBelowDefault, format!("--sleep-request {} replaces gallery-dl's built-in 6-12 s wait for Instagram with a much shorter one.", fmt_num(hi)));
            }
        }
        let parts = ig_parts(p, &ctx.url);
        if parts.iter().any(|x| matches!(x.as_str(), "reels" | "tagged" | "reposts" | "stories" | "highlights")) {
            c.risk(Sev::Warn, RiskKind::IncludeBroad, format!("include lists {}: each extra part adds its own requests (reels add one per reel).", parts.join(", ")));
        }
    }
    if ctx.platform == "twitter" {
        let path = ctx.url.split("://").nth(1).unwrap_or(&ctx.url);
        let segs = path.split('/').skip(1).filter(|s| !s.is_empty()).count();
        if segs <= 1 && p.option("replies").map_or(true, |v| v != "false") {
            c.risk(Sev::Warn, RiskKind::ProfileTimelines, "A profile URL without /tweets also reads the replies timeline: double the requests.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gdl(text: &str, url: &str) -> Cost {
        let (platform, _) = platform_of(url, "");
        estimate(&args::parse_str(Tool::GalleryDl, text), &CostCtx { platform, url: url.into(), purpose: Purpose::Listing })
    }

    #[test]
    fn instagram_posts_cost_three_requests_for_five_or_three_posts() {
        let a = gdl("--resolve-json --option include=posts --option pinned=false --post-range 1-5 {url}", "https://www.instagram.com/x/");
        let b = gdl("--resolve-json --option include=posts --option pinned=false --post-range 1-3 {url}", "https://www.instagram.com/x/");
        assert_eq!((a.lo, a.hi), (3, 3));
        assert_eq!((b.lo, b.hi), (3, 3));
        assert!(!a.unbounded);
    }

    #[test]
    fn instagram_reels_add_media_requests() {
        let c = gdl("--resolve-json --option include=posts,reels --option pinned=false --post-range 1-5 {url}", "https://www.instagram.com/x/");
        assert_eq!((c.lo, c.hi), (2 + 1 + 1 + 5, 2 + 1 + 1 + 8));
        assert!(c.risks.iter().any(|r| r.kind == RiskKind::IncludeBroad));
    }

    #[test]
    fn snapchat_post_range_is_flagged_and_range_is_not() {
        let bad = gdl("--dump-json --post-range 1-1 {url}", "https://www.snapchat.com/@x");
        assert!(bad.risks.iter().any(|r| r.kind == RiskKind::PostRangeIgnored));
        assert!(bad.risks.iter().any(|r| r.kind == RiskKind::Unbounded));
        let good = gdl("--dump-json --range 1-1 {url}", "https://www.snapchat.com/@x");
        assert!(!good.risks.iter().any(|r| r.sev == Sev::High));
        assert_eq!(good.max_files, Some(1));
    }

    #[test]
    fn missing_dump_flag_means_downloads() {
        let c = gdl("--range 1-5 {url}", "https://www.snapchat.com/@x");
        assert!(c.risks.iter().any(|r| r.kind == RiskKind::Downloads));
    }

    #[test]
    fn youtube_channel_root_costs_three_tabs() {
        let p = args::parse_str(Tool::YtDlp, "--no-warnings --flat-playlist --dump-json --playlist-end 1 {url}");
        let root = estimate(&p, &CostCtx { platform: "youtube".into(), url: "https://www.youtube.com/@x".into(), purpose: Purpose::Listing });
        let tab = estimate(&p, &CostCtx { platform: "youtube".into(), url: "https://www.youtube.com/@x/videos".into(), purpose: Purpose::Listing });
        assert_eq!((root.lo, root.hi), (1, 3));
        assert_eq!((tab.lo, tab.hi), (1, 1));
        assert!(root.risks.iter().any(|r| r.kind == RiskKind::YoutubeRootTabs));
    }

    #[test]
    fn unflat_unbounded_listing_is_a_problem() {
        let p = args::parse_str(Tool::YtDlp, "--dump-json {url}");
        let c = estimate(&p, &CostCtx { platform: "tiktok".into(), url: "https://www.tiktok.com/@x".into(), purpose: Purpose::Listing });
        assert!(c.risks.iter().any(|r| r.kind == RiskKind::NotFlat));
        assert!(c.risks.iter().any(|r| r.kind == RiskKind::NoPlaylistEnd));
        assert!(c.unbounded);
    }

    #[test]
    fn twitter_profile_url_has_two_timelines() {
        let profile = gdl("--dump-json --post-range 1-5 {url}", "https://x.com/someone");
        let tweets = gdl("--dump-json --post-range 1-5 {url}", "https://x.com/someone/tweets");
        assert_eq!(profile.lines.len(), 3);
        assert_eq!(tweets.lines.len(), 2);
        assert!(profile.risks.iter().any(|r| r.kind == RiskKind::ProfileTimelines));
    }

    #[test]
    fn platforms_come_from_hosts() {
        assert_eq!(platform_of("https://www.youtube.com/@a", "").0, "youtube");
        assert_eq!(platform_of("https://twitch.tv/a", "twitch").0, "twitch");
        assert_eq!(platform_of("https://example.org/a", "").0, "example.org");
    }
}
