//! Background work of the Posts monitor: yt-dlp calls, thumbnails and notifications.

use super::model::*;
use super::PostsMsg;
use super::gallerydl::{self, GalleryPost, Source};
use super::store::{sidecar_path, thumbs_dir};
use super::tiktokphoto::{self, ImageError, PageKind};
use super::tikwm;
use super::xprofile;
use crate::api::now_secs;
use crate::engine::exepath;
use crate::engine::logfile::{self, CmdLog};
use crate::policy::notify;
use std::path::{Path, PathBuf};
use std::collections::HashSet;
use std::io::Read;
use std::process::Stdio;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tokio::process::Command;
use tokio::sync::mpsc::UnboundedSender;

const LIST_TIMEOUT: Duration = Duration::from_secs(180);
const INFO_TIMEOUT: Duration = Duration::from_secs(90);
const M3U8_TIMEOUT: Duration = Duration::from_secs(60);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(1800);
/// Start of the error `run` returns when a command exceeds its time limit.
const TIMEOUT_PREFIX: &str = "yt-dlp timed out";
/// The error of a download whose direct link has expired, which sends its account for a fresh listing.
pub const LINK_EXPIRED: &str = "The download link has expired";
/// Log notes from resolving executables and falling back from tikwm, waiting for the monitor to log them.
static NOTES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The site a running check belongs to, read by the rates tracker.
#[derive(Clone)]
struct RateCtx {
    site_id: SiteId,
}

tokio::task_local! {
    static RATE_CTX: RateCtx;
}
const THUMB_MAX_BYTES: u64 = 8 * 1024 * 1024;
const THUMB_BOX: (u32, u32) = (360, 640);
/// Referer sent when downloading the images of TikTok photo posts.
const TIKTOK_REFERER: &str = "https://www.tiktok.com/";
/// Total image bytes accepted for one photo post when there is no size limit.
const PHOTO_MAX_BYTES: u64 = 500 * 1024 * 1024;
/// Bytes accepted for one directly downloaded video when there is no size limit.
const VIDEO_MAX_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// What one check found for one account.
#[derive(Debug, Clone)]
pub struct AccountReport {
    pub site_id: SiteId,
    pub name: String,
    pub new_posts: Vec<Post>,
    /// Ids of X posts that are skipped because they have no video to download.
    pub no_video: Vec<String>,
    pub error: Option<String>,
    /// A TikTok channel ID that is new or changed, to be stored on the account.
    pub channel_id: Option<String>,
    /// Log lines about extra work the check did, such as an extra yt-dlp call or a fast check fallback.
    pub lookups: Vec<String>,
    /// The newest post id of a finished full gallery-dl listing, to be stored on the account.
    pub latest_id: Option<String>,
    /// Posts found but left for the next check because the batch was full.
    pub backlog: usize,
    /// The current direct link of each card id seen in a refreshing listing.
    pub refreshed: Vec<(String, Option<String>)>,
}

impl AccountReport {
    /// A report of a check that found nothing yet.
    pub(super) fn blank(site: &PostSite, acct: &Account) -> Self {
        AccountReport {
            site_id: site.id,
            name: acct.name.clone(),
            new_posts: Vec::new(),
            no_video: Vec::new(),
            error: None,
            channel_id: None,
            lookups: Vec::new(),
            latest_id: None,
            backlog: 0,
            refreshed: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct CycleReport {
    pub site_ids: Vec<SiteId>,
    pub accounts: Vec<AccountReport>,
}

/// One saved photo of a photo post.
#[derive(Debug, Clone)]
pub struct PhotoFile {
    pub file: String,
    pub has_thumb: bool,
}

/// The result of one download attempt.
#[derive(Debug, Clone)]
pub struct DownloadOutcome {
    pub file: Result<String, String>,
    pub has_thumb: bool,
    /// True when the download was stopped by the size or time limit for auto-downloads.
    pub skipped: bool,
    /// Post time and duration yt-dlp reported while downloading.
    pub posted_at: Option<u64>,
    pub duration: Option<u64>,
    /// Every saved photo of a photo post, first one first; empty for other posts.
    pub photos: Vec<PhotoFile>,
    /// True when the file came from tikwm in high quality.
    pub hq: bool,
}

/// Resolves an executable path and queues its note for the Log tab.
fn resolve_and_note(raw: &str) -> String {
    let resolved = exepath::resolve(raw);
    if let (Some(note), Ok(mut notes)) = (resolved.note, NOTES.lock()) {
        notes.push(note);
    }
    resolved.exe
}

/// Takes the notes queued by executable resolution.
pub fn take_notes() -> Vec<String> {
    NOTES.lock().map(|mut n| std::mem::take(&mut *n)).unwrap_or_default()
}

/// The most useful line of yt-dlp's error output.
fn error_line(stderr: &str) -> Option<String> {
    let lines = || stderr.lines().map(str::trim).filter(|l| !l.is_empty());
    let line = lines().rev().find(|l| l.contains("ERROR")).or_else(|| lines().last())?;
    let line = line.trim_start_matches("ERROR:").trim();
    Some(line.chars().take(220).collect())
}

/// The log of an account's checker commands.
fn checker_log(site: &PostSite, acct: &Account) -> CmdLog {
    CmdLog::new(acct.log_stdout, acct.log_stderr, |k| logfile::posts_checker_path(&site.name, &acct.name, k))
}

/// The log of a site's downloader commands.
fn download_log(site: &PostSite) -> CmdLog {
    CmdLog::new(site.log_download_stdout, site.log_download_stderr, |k| logfile::posts_download_path(&site.name, k))
}

async fn run(exe: &str, args: &[String], limit: Duration, log: &CmdLog) -> Result<std::process::Output, String> {
    run_as(None, exe, args, limit, log).await
}

/// Runs a command; inside a check, a `Some` row kind also counts the requests the run made.
async fn run_as(row: Option<(crate::rates::Check, crate::rates::Tool)>, exe: &str, args: &[String], limit: Duration, log: &CmdLog) -> Result<std::process::Output, String> {
    let track = RATE_CTX.try_with(|c| c.site_id).ok().zip(row).map(|(site_id, (check, tool))| crate::rates::begin(crate::rates::Key { area: crate::rates::Area::Posts, site_id, check, tool }, 1));
    let tool = row.map_or(crate::rates::Tool::YtDlp, |r| r.1);
    let resolved = resolve_and_note(exe);
    let mut cmd = Command::new(&resolved);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    crate::engine::hide_window(&mut cmd);
    let started = Instant::now();
    match tokio::time::timeout(limit, cmd.output()).await {
        Ok(Ok(out)) => {
            let tidy = crate::rates::verbose::tidy(tool, out);
            log.output(&resolved, args, &tidy.raw, started.elapsed());
            if let Some(r) = track {
                r.finish(tidy.requests);
            }
            Ok(tidy.clean)
        }
        Ok(Err(e)) => {
            log.failure(&resolved, args, &format!("failed to start: {e}"));
            Err(format!("failed to start '{exe}': {e}"))
        }
        Err(_) => {
            log.failure(&resolved, args, &format!("timed out after {}s", limit.as_secs()));
            Err(format!("{TIMEOUT_PREFIX} after {}s", limit.as_secs()))
        }
    }
}

/// Looks up the channel ID of the TikTok account that posted the video at `url`.
pub async fn resolve_channel_id(exe: String, user_agent: Option<String>, device_id: String, url: String) -> Result<String, String> {
    let mut args = vec!["--no-warnings".to_string()];
    args.extend(user_agent.into_iter().flat_map(|ua| ["--user-agent".to_string(), ua]));
    if device_id_ok(&device_id) {
        args.extend(["--extractor-args".to_string(), format!("tiktok:device_id={}", device_id.trim())]);
    }
    args.extend(["--no-playlist", "--print", "channel_id"].map(String::from));
    args.push(url);
    let log = CmdLog::new(false, false, |_| PathBuf::new());
    let out = run(&exe, &args, INFO_TIMEOUT, &log).await?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    match stdout.lines().map(str::trim).find(|l| !l.is_empty() && *l != "NA") {
        Some(id) => Ok(id.to_string()),
        None => Err(error_line(&String::from_utf8_lossy(&out.stderr)).unwrap_or_else(|| "no channel ID was returned".into())),
    }
}

/// Checks every enabled account of the given sites once, sequentially, reporting each account's start and end on `progress`.
pub async fn check_cycle(sites: Vec<PostSite>, mut known: HashSet<String>, no_video: HashSet<String>, refresh: HashSet<(SiteId, String)>, progress: &UnboundedSender<PostsMsg>) -> CycleReport {
    let mut accounts = Vec::new();
    for site in &sites {
        for acct in site.accounts.iter().filter(|a| a.enabled) {
            let signal = |on| {
                let _ = progress.send(PostsMsg::AccountChecking { site_id: site.id, name: acct.name.clone(), on });
            };
            signal(true);
            let ctx = RateCtx { site_id: site.id };
            let refreshing = refresh.contains(&(site.id, acct.name.clone()));
            let report = RATE_CTX.scope(ctx, check_account(site, acct, &known, &no_video, refreshing)).await;
            signal(false);
            known.extend(report.new_posts.iter().map(|p| p.id.clone()));
            accounts.push(report);
        }
    }
    CycleReport { site_ids: sites.iter().map(|s| s.id).collect(), accounts }
}

async fn check_account(site: &PostSite, acct: &Account, known: &HashSet<String>, no_video: &HashSet<String>, refresh: bool) -> AccountReport {
    let fail = |e: String| AccountReport { error: Some(e), ..AccountReport::blank(site, acct) };
    if site.is_disabled() {
        return fail(format!("{} is disabled in disabled_sites.json", site.name));
    }
    match site.post_lister {
        PostLister::GalleryDl => {
            return match gallerydl::source_of(&acct.url) {
                Some(source) => check_gallery(site, acct, &source, known, no_video, refresh).await,
                None => fail("gallery-dl listing supports X, Instagram and Snapchat profile URLs only".into()),
            };
        }
        PostLister::BasicHtml => {
            if let Some(user) = xprofile::profile_user(&acct.url) {
                return check_x_account(site, acct, &user, known, no_video).await;
            }
        }
        PostLister::Off => {}
    }
    let log = checker_log(site, acct);
    let mut out = match run_as(Some((crate::rates::Check::Normal, crate::rates::Tool::YtDlp)), site.exe_or_default(), &account_checker_cmd(site, acct), LIST_TIMEOUT, &log).await {
        Ok(o) => o,
        Err(e) => return fail(e),
    };
    let mut stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let mut entries: Vec<Entry> = stdout.lines().filter_map(parse_entry).collect();
    if entries.is_empty() && plugin_missing(&String::from_utf8_lossy(&out.stderr)) {
        return fail(PLUGIN_MISSING.into());
    }
    if entries.is_empty() && String::from_utf8_lossy(&out.stderr).contains(ID_ERROR_MARKER) {
        let Some(id) = acct.channel_id.as_deref() else { return fail(ID_RESOLUTION_FAILED.into()) };
        out = match run_as(Some((crate::rates::Check::Normal, crate::rates::Tool::YtDlp)), site.exe_or_default(), &checker_cmd(site, &format!("tiktokuser:{id}")), LIST_TIMEOUT, &log).await {
            Ok(o) => o,
            Err(e) => return fail(e),
        };
        stdout = String::from_utf8_lossy(&out.stdout).into_owned();
        entries = stdout.lines().filter_map(parse_entry).collect();
    }
    let channel_id = if acct.is_tiktok() { stdout.lines().find_map(channel_id_of).filter(|id| acct.channel_id.as_deref() != Some(id)) } else { None };
    if entries.is_empty() && !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return fail(error_line(&stderr).unwrap_or_else(|| format!("yt-dlp exited with {}", out.status)));
    }
    let (mut new_posts, mut lookups) = (Vec::new(), Vec::new());
    for entry in entries.into_iter().filter(|e| !known.contains(&e.id)) {
        let (post, lookup) = make_post(site, acct, entry).await;
        new_posts.push(post);
        lookups.extend(lookup);
    }
    AccountReport { new_posts, channel_id, lookups, ..AccountReport::blank(site, acct) }
}

/// Checks an X account with the basic HTML scraper: lists its recent posts from the profile page and keeps those yt-dlp finds a video in.
async fn check_x_account(site: &PostSite, acct: &Account, user: &str, known: &HashSet<String>, no_video: &HashSet<String>) -> AccountReport {
    let mut report = AccountReport::blank(site, acct);
    let html = match xprofile::fetch_profile(acct.url.clone(), site.user_agent()).await {
        Ok(h) => h,
        Err(e) => return AccountReport { error: Some(e), ..report },
    };
    let ids = xprofile::newest(xprofile::extract_status_ids(&html, user));
    if ids.is_empty() {
        return AccountReport { error: Some("X returned no posts; the profile may be private or need a login".into()), ..report };
    }
    let ids: Vec<String> = ids.into_iter().filter(|id| !known.contains(id) && !no_video.contains(id)).collect();
    let last_error = check_x_videos(site, acct, user, ids, &mut report).await;
    if report.new_posts.is_empty() && report.no_video.is_empty() {
        report.error = last_error;
    }
    report
}

/// The card for a snap or post listed by gallery-dl, without any direct link.
fn gallery_entry(post: &GalleryPost) -> Entry {
    Entry {
        id: post.id.clone(),
        url: post.url.clone(),
        title: post.card_title(),
        thumb_url: post.thumb_url(),
        posted_at: post.posted_at,
        duration: None,
        image_urls: Vec::new(),
        video_url: None,
        num: post.num,
        photo: false,
    }
}

/// The card for a Snapchat snap; its media link is kept when the matching downloader is Direct.
fn snap_entry(site: &PostSite, post: &GalleryPost) -> Entry {
    let mut entry = gallery_entry(post);
    entry.photo = !post.has_video;
    if !post.has_video && site.photo_downloader == PhotoDownloader::Direct {
        entry.image_urls = post.photos.clone();
    }
    if post.has_video && site.video_downloader == VideoDownloader::Direct {
        entry.video_url = post.video.clone();
    }
    entry
}

/// One card per file of an X or Instagram post; Instagram cards get no thumbnail link, so the CDN is only asked for the file itself.
fn file_entries(site: &PostSite, source: &Source, post: &GalleryPost) -> Vec<Entry> {
    let instagram = matches!(source, Source::Instagram(_));
    post.files
        .iter()
        .enumerate()
        .map(|(i, file)| {
            let direct = if file.is_video { site.video_downloader == VideoDownloader::Direct } else { site.photo_downloader == PhotoDownloader::Direct };
            let thumb_url = file.link.as_deref().filter(|_| !instagram && !file.is_video).map(|l| l.replace("name=orig", "name=small"));
            Entry {
                id: photo_id(&post.id, file.num as usize),
                url: post.url.clone(),
                title: post.file_title(file, i + 1),
                thumb_url,
                posted_at: post.posted_at,
                duration: None,
                image_urls: if direct && !file.is_video { file.link.clone().into_iter().collect() } else { Vec::new() },
                video_url: file.link.clone().filter(|_| direct && file.is_video),
                num: file.num,
                photo: !file.is_video,
            }
        })
        .collect()
}

/// Checks an account with gallery-dl: the fast check runs first when on, and the full listing only when the newest post changed.
/// New posts become one card per file; X videos are first checked by yt-dlp when it is the video downloader.
/// A `refresh` check skips the fast check and also reports the current links of every listed file.
async fn check_gallery(site: &PostSite, acct: &Account, source: &Source, known: &HashSet<String>, no_video: &HashSet<String>, refresh: bool) -> AccountReport {
    let mut report = AccountReport::blank(site, acct);
    let fail = |report: AccountReport, e: String| AccountReport { error: Some(e), ..report };
    let log = checker_log(site, acct);
    if let (Some(cmd), Some(stored), false) = (gallery_fast_cmd(site, &acct.url), acct.latest_id.as_deref(), refresh) {
        let out = match run_as(Some((crate::rates::Check::FastListing, crate::rates::Tool::GalleryDl)), site.gallery_dl_exe_or_default(), &cmd, LIST_TIMEOUT, &log).await {
            Ok(o) => o,
            Err(e) => return fail(report, e.replacen(TIMEOUT_PREFIX, "gallery-dl timed out", 1)),
        };
        let stderr = String::from_utf8_lossy(&out.stderr);
        let listed = match gallerydl::parse_listing(&String::from_utf8_lossy(&out.stdout), source.user()) {
            Ok(t) => t,
            Err(e) => return fail(report, gallerydl::error_line(&stderr).unwrap_or(e)),
        };
        match gallerydl::fast_result(&listed, stored) {
            gallerydl::FastResult::Unchanged => return report,
            gallerydl::FastResult::Changed => {}
            gallerydl::FastResult::NoPost => {
                if let Some(e) = gallerydl::error_line(&stderr) {
                    return fail(report, e);
                }
                report.lookups.push(format!("Posts: {} @{}: fast check found no post of the account, running the full listing", site.name, acct.name));
            }
        }
    }
    let out = match run_as(Some((crate::rates::Check::Full, crate::rates::Tool::GalleryDl)), site.gallery_dl_exe_or_default(), &gallery_cmd(site, &acct.url), LIST_TIMEOUT, &log).await {
        Ok(o) => o,
        Err(e) => return fail(report, e.replacen(TIMEOUT_PREFIX, "gallery-dl timed out", 1)),
    };
    let stderr = String::from_utf8_lossy(&out.stderr);
    let listed = match gallerydl::parse_listing(&String::from_utf8_lossy(&out.stdout), source.user()) {
        Ok(t) => t,
        Err(e) => return fail(report, gallerydl::error_line(&stderr).unwrap_or(e)),
    };
    if listed.is_empty() {
        let error = gallerydl::error_line(&stderr).or_else(|| gallerydl::module_warning(&stderr));
        if error.is_none() && matches!(source, Source::Snapchat(_)) && out.status.success() && !out.stdout.is_empty() {
            return report;
        }
        let why = error.unwrap_or_else(|| "gallery-dl found no posts; the account may be private or Firefox is not logged in".into());
        return fail(report, why);
    }
    let latest = gallerydl::latest_id(&listed);
    if refresh {
        report.refreshed = listed.iter().flat_map(GalleryPost::links).collect();
    }
    let unknown: Vec<GalleryPost> = listed.into_iter().filter(|p| !known.contains(&p.id) && !no_video.contains(&p.id)).collect();
    let (batch, left) = gallerydl::batch(unknown, matches!(source, Source::Snapchat(_)));
    report.backlog = left;
    if left > 0 {
        report.lookups.push(format!("Posts: {} @{}: {left} more posts waiting for the next check", site.name, acct.name));
    }
    let snapchat = matches!(source, Source::Snapchat(_));
    let x_videos_by_ytdlp = matches!(source, Source::Twitter(_)) && site.video_downloader == VideoDownloader::YtDlp;
    let mut video_ids = Vec::new();
    for post in batch {
        let entries = if !post.has_media() {
            report.no_video.push(post.id.clone());
            Vec::new()
        } else if snapchat {
            vec![snap_entry(site, &post)]
        } else if x_videos_by_ytdlp && post.has_video {
            video_ids.push(post.id.clone());
            Vec::new()
        } else {
            file_entries(site, source, &post)
        };
        for entry in entries {
            let (made, lookup) = make_post(site, acct, entry).await;
            report.new_posts.push(made);
            report.lookups.extend(lookup);
        }
    }
    let last_error = check_x_videos(site, acct, source.user(), video_ids, &mut report).await;
    report.latest_id = latest.filter(|_| last_error.is_none() && left == 0);
    if report.new_posts.is_empty() && report.no_video.is_empty() {
        report.error = last_error;
    }
    report
}

/// Runs the checker on each X post: posts with a video are added to `report`, the others are noted as having none; returns the last error.
async fn check_x_videos(site: &PostSite, acct: &Account, user: &str, ids: Vec<String>, report: &mut AccountReport) -> Option<String> {
    let mut last_error = None;
    let log = checker_log(site, acct);
    for id in ids {
        let url = format!("https://x.com/{user}/status/{id}");
        let out = match run(site.exe_or_default(), &checker_cmd(site, &url), INFO_TIMEOUT, &log).await {
            Ok(o) => o,
            Err(e) => {
                last_error = Some(e);
                continue;
            }
        };
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        match stdout.lines().find_map(parse_entry) {
            Some(entry) => {
                let (post, lookup) = make_post(site, acct, Entry { id, url, ..entry }).await;
                report.new_posts.push(post);
                report.lookups.extend(lookup);
            }
            None if stderr.contains("No video could be found") => report.no_video.push(id),
            None => last_error = Some(error_line(&stderr).unwrap_or_else(|| format!("yt-dlp exited with {}", out.status))),
        }
    }
    last_error
}

/// Builds a post from a listed entry, filling missing details and fetching its thumbnail; also returns a log line when it needed an extra yt-dlp call.
async fn make_post(site: &PostSite, acct: &Account, mut entry: Entry) -> (Post, Option<String>) {
    let mut lookup = None;
    if (entry.thumb_url.is_none() || entry.title.is_empty()) && site.looks_up_missing_details() && entry.num == 0 {
        let missing = match (entry.thumb_url.is_none(), entry.title.is_empty()) {
            (true, true) => "thumbnail and title",
            (true, false) => "thumbnail",
            _ => "title",
        };
        lookup = Some(format!("Posts: {} @{}: {missing} missing for {}, running an extra yt-dlp call", site.name, acct.name, entry.id));
        if let Some(full) = fetch_info(site, &entry.url, &checker_log(site, acct)).await {
            entry.thumb_url = entry.thumb_url.or(full.thumb_url);
            entry.posted_at = entry.posted_at.or(full.posted_at);
            entry.duration = entry.duration.or(full.duration);
            if entry.title.is_empty() {
                entry.title = full.title;
            }
        }
    }
    let has_thumb = match entry.thumb_url.clone() {
        Some(url) => fetch_thumbnail(url, site.user_agent(), entry.id.clone()).await,
        None => false,
    };
    let post = Post {
        id: entry.id,
        site_id: site.id,
        account: acct.name.clone(),
        title: entry.title,
        url: entry.url,
        posted_at: entry.posted_at,
        duration: entry.duration,
        found_at: now_secs(),
        has_thumb,
        image_urls: entry.image_urls,
        video_url: entry.video_url,
        num: entry.num,
        photo: entry.photo,
        ..Default::default()
    };
    (post, lookup)
}

/// Full metadata of one post, or `None` when yt-dlp could not read it.
async fn fetch_info(site: &PostSite, url: &str, log: &CmdLog) -> Option<Entry> {
    let out = run(site.exe_or_default(), &info_cmd(site, url), INFO_TIMEOUT, log).await.ok()?;
    String::from_utf8_lossy(&out.stdout).lines().find_map(parse_entry)
}

/// Downloads a thumbnail and stores a resized JPEG; true on success.
async fn fetch_thumbnail(url: String, user_agent: Option<String>, id: String) -> bool {
    tokio::task::spawn_blocking(move || {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(10))
            .timeout_read(Duration::from_secs(20))
            .build();
        let mut req = agent.get(&url);
        if let Some(ua) = user_agent.as_deref().filter(|u| !u.trim().is_empty()) {
            req = req.set("User-Agent", ua.trim());
        }
        let Ok(resp) = req.call() else { return false };
        let mut buf = Vec::new();
        if resp.into_reader().take(THUMB_MAX_BYTES).read_to_end(&mut buf).is_err() {
            return false;
        }
        save_thumbnail(&buf, &id)
    })
    .await
    .unwrap_or(false)
}

/// Decodes image bytes, shrinks them and writes the post's thumbnail file.
fn save_thumbnail(bytes: &[u8], id: &str) -> bool {
    let Ok(img) = image::load_from_memory(bytes) else { return false };
    let rgb = image::DynamicImage::ImageRgb8(img.thumbnail(THUMB_BOX.0, THUMB_BOX.1).to_rgb8());
    let mut jpeg = std::io::Cursor::new(Vec::new());
    if rgb.write_to(&mut jpeg, image::ImageFormat::Jpeg).is_err() {
        return false;
    }
    let _ = std::fs::create_dir_all(thumbs_dir());
    std::fs::write(thumbs_dir().join(thumb_name(id)), jpeg.into_inner()).is_ok()
}

/// Grabs a frame of the video as the post's thumbnail with ffmpeg; true on success.
async fn frame_thumbnail(video: &Path, id: &str) -> bool {
    let out = thumbs_dir().join(thumb_name(id));
    let dir = thumbs_dir();
    let _ = tokio::task::spawn_blocking(move || std::fs::create_dir_all(dir)).await;
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-y", "-loglevel", "error", "-ss", "0.5", "-i"])
        .arg(video)
        .args(["-frames:v", "1", "-vf", "scale=-2:640"])
        .arg(&out)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    crate::engine::hide_window(&mut cmd);
    let ok = matches!(tokio::time::timeout(Duration::from_secs(30), cmd.status()).await, Ok(Ok(s)) if s.success());
    ok && tokio::task::spawn_blocking(move || out.is_file()).await.unwrap_or(false)
}

/// True for a yt-dlp per-format file such as `name.f137.mp4`, left behind when merging failed.
fn is_format_fragment(path: &Path) -> bool {
    let Some(seg) = path.file_stem().and_then(|s| s.to_str()).and_then(|s| s.rsplit_once('.')).and_then(|(_, seg)| seg.strip_prefix('f')) else {
        return false;
    };
    let id_like = seg.chars().next().is_some_and(|c| c.is_ascii_digit()) || ["hls", "http", "dash"].iter().any(|p| seg.starts_with(p));
    id_like && seg.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '='))
}

/// Looks for a finished download whose name contains the post id.
pub(super) fn find_by_id(dir: &Path, id: &str, depth: u32) -> Option<PathBuf> {
    const SKIP: [&str; 8] = ["part", "ytdl", "json", "jpg", "jpeg", "webp", "png", "temp"];
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if depth > 0 {
                if let Some(found) = find_by_id(&path, id, depth - 1) {
                    return Some(found);
                }
            }
            continue;
        }
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if !SKIP.contains(&ext.as_str()) && name.contains(id) && !is_format_fragment(&path) {
            return Some(path);
        }
    }
    None
}

/// True when `name` contains `id` as a whole token, not inside a longer id.
fn has_id_token(name: &str, id: &str) -> bool {
    name.match_indices(id).any(|(i, _)| {
        let before = name[..i].chars().next_back().is_none_or(|c| !c.is_alphanumeric());
        let after = name[i + id.len()..].chars().next().is_none_or(|c| !c.is_alphanumeric());
        before && after
    })
}

/// Deletes unfinished download files of a post, including a truncated media file written with `--no-part`.
fn remove_partials(dir: &Path, id: &str, depth: u32) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for path in entries.flatten().map(|e| e.path()) {
        if path.is_dir() {
            if depth > 0 {
                remove_partials(&path, id, depth - 1);
            }
            continue;
        }
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let temp = ["part", "ytdl", "temp"].contains(&ext.as_str()) && name.contains(id);
        let media = !["json", "jpg", "jpeg", "webp", "png"].contains(&ext.as_str()) && has_id_token(&name, id);
        if temp || media {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Removes the unfinished files of a cancelled download once its process has exited.
pub async fn discard_partials(folder: PathBuf, id: String) {
    tokio::time::sleep(Duration::from_secs(1)).await;
    let _ = tokio::task::spawn_blocking(move || {
        remove_partials(&folder, &id, 3);
        let _ = std::fs::remove_file(sidecar_path(&id));
    })
    .await;
}

/// The `YYYYMMDD` date of a Unix time, for file names.
fn date_stamp(secs: u64) -> String {
    let time = i64::try_from(secs).ok().and_then(|s| chrono::DateTime::from_timestamp(s, 0));
    time.map_or_else(|| "00000000".to_string(), |t| t.format("%Y%m%d").to_string())
}

/// Downloads every image in order; fails with `TooLarge` when together they are over `cap` bytes.
async fn fetch_images(urls: Vec<String>, user_agent: Option<String>, referer: Option<&'static str>, cap: u64) -> Result<Vec<Vec<u8>>, ImageError> {
    let (mut images, mut total) = (Vec::new(), 0u64);
    for url in urls {
        let bytes = tiktokphoto::fetch_image(url, user_agent.clone(), referer, cap - total).await?;
        total += bytes.len() as u64;
        images.push(bytes);
    }
    Ok(images)
}

/// Writes the images into `folder` as `account_date_id_N.ext` and makes a thumbnail for each; removes what it wrote on failure.
fn save_photos(folder: &Path, post: &Post, images: &[Vec<u8>]) -> Result<Vec<PhotoFile>, String> {
    std::fs::create_dir_all(folder).map_err(|e| format!("could not create the download folder: {e}"))?;
    let stem = format!("{}_{}_{}", safe_name(&post.account), date_stamp(post.sort_time()), safe_name(&post.id));
    let mut photos: Vec<PhotoFile> = Vec::new();
    fn undo(photos: &[PhotoFile]) {
        for p in photos {
            let _ = std::fs::remove_file(&p.file);
        }
    }
    for (i, bytes) in images.iter().enumerate() {
        let Some(ext) = tiktokphoto::image_ext(bytes) else {
            undo(&photos);
            return Err("an image was not in a known format".into());
        };
        let path = folder.join(format!("{stem}_{}.{ext}", i + 1));
        if let Err(e) = std::fs::write(&path, bytes) {
            let _ = std::fs::remove_file(&path);
            undo(&photos);
            return Err(format!("could not save {}: {e}", path.display()));
        }
        photos.push(PhotoFile { file: path.to_string_lossy().into_owned(), has_thumb: save_thumbnail(bytes, &photo_id(&post.id, i + 1)) });
    }
    Ok(photos)
}

/// Saves the images of a TikTok photo post; `None` when the post is not a photo post or its page cannot be read, so yt-dlp downloads it.
async fn download_photos(site: &PostSite, post: &Post, folder: &Path, max_mb: Option<u64>, max_secs: Option<u64>) -> Option<DownloadOutcome> {
    let (log, user_agent) = (download_log(site), site.user_agent());
    let note = |why: &str| log.failure("TikTok photos scraper", &[post.url.clone()], why);
    let page = match tiktokphoto::fetch_page(post.url.clone(), user_agent).await {
        Ok(page) => page,
        Err(e) => {
            note(&e);
            return None;
        }
    };
    let urls = match tiktokphoto::parse_page(&page, &post.id) {
        Ok(PageKind::Photos(urls)) => urls,
        Ok(PageKind::NotPhotos) => return None,
        Err(e) => {
            note(&e);
            return None;
        }
    };
    save_photo_post(site, post, folder, urls, Some(TIKTOK_REFERER), max_mb, max_secs).await
}

/// Downloads the images of a photo post and saves them into `folder`; `None` when it has no images.
async fn save_photo_post(site: &PostSite, post: &Post, folder: &Path, urls: Vec<String>, referer: Option<&'static str>, max_mb: Option<u64>, max_secs: Option<u64>) -> Option<DownloadOutcome> {
    if urls.is_empty() {
        return None;
    }
    let user_agent = site.user_agent();
    let fail = |msg: String, skipped: bool| DownloadOutcome { file: Err(msg), has_thumb: post.has_thumb, skipped, posted_at: None, duration: None, photos: Vec::new(), hq: false };
    let limit = max_secs.map_or(DOWNLOAD_TIMEOUT, Duration::from_secs);
    let cap = max_mb.map_or(PHOTO_MAX_BYTES, |mb| mb.saturating_mul(1024 * 1024));
    let images = match tokio::time::timeout(limit, fetch_images(urls, user_agent, referer, cap)).await {
        Ok(Ok(images)) => images,
        Ok(Err(ImageError::TooLarge)) if max_mb.is_some() => return Some(fail("Over the size limit for auto-downloads".into(), true)),
        Ok(Err(ImageError::TooLarge)) => return Some(fail("The images are larger than 500 MB".into(), false)),
        Ok(Err(ImageError::Failed(e))) => return Some(fail(expired_or(site, e), false)),
        Err(_) if max_secs.is_some() => return Some(fail("Over the time limit for auto-downloads".into(), true)),
        Err(_) => return Some(fail(format!("{TIMEOUT_PREFIX} after {}s", limit.as_secs()), false)),
    };
    let (dir, owned) = (folder.to_path_buf(), post.clone());
    let saved = tokio::task::spawn_blocking(move || save_photos(&dir, &owned, &images)).await;
    let photos = match saved {
        Ok(Ok(photos)) => photos,
        Ok(Err(e)) => return Some(fail(e, false)),
        Err(e) => return Some(fail(e.to_string(), false)),
    };
    let first = photos.first()?;
    let (file, has_thumb) = (first.file.clone(), first.has_thumb || post.has_thumb);
    Some(DownloadOutcome { file: Ok(file), has_thumb, skipped: false, posted_at: None, duration: None, photos, hq: false })
}

/// True for a file name with an image extension.
fn is_image_file(path: &Path) -> bool {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    ["jpg", "jpeg", "png", "webp", "gif"].contains(&ext.as_str())
}

/// The files gallery-dl saved for one post as `{stem}_N.ext`, in order of N.
fn gallery_files(dir: &Path, stem: &str) -> Vec<PathBuf> {
    let prefix = format!("{stem}_");
    let number = |p: &Path| -> u64 {
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        name[prefix.len()..].chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0)
    };
    // The number must be followed by the extension, so `{stem}_2_1.jpg` of another card is not taken.
    let numbered = |name: &str| {
        let rest = name.strip_prefix(&prefix).unwrap_or("");
        let digits = rest.chars().take_while(char::is_ascii_digit).count();
        digits > 0 && rest[digits..].starts_with('.')
    };
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.file_name().is_some_and(|n| numbered(&n.to_string_lossy())))
        .filter(|p| !["part", "json", "temp", "tmp"].contains(&p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default().as_str()))
        .collect();
    files.sort_by_key(|p| number(p.as_path()));
    files
}

/// Makes the thumbnail of a saved image or video; true on success.
async fn file_thumbnail(path: &Path, id: &str) -> bool {
    if !is_image_file(path) {
        return frame_thumbnail(path, id).await;
    }
    let (path, id) = (path.to_path_buf(), id.to_string());
    tokio::task::spawn_blocking(move || std::fs::read(path).is_ok_and(|bytes| save_thumbnail(&bytes, &id))).await.unwrap_or(false)
}

/// Downloads the video of a snap into `folder`; `None` when the post has no video link.
async fn save_video_post(site: &PostSite, post: &Post, folder: &Path, max_mb: Option<u64>, max_secs: Option<u64>) -> Option<DownloadOutcome> {
    let url = post.video_url.clone()?;
    Some(save_video(site, post, folder, url, max_mb, max_secs).await)
}

/// Downloads the video at `url` into `folder` as `account_date_id.mp4`.
async fn save_video(site: &PostSite, post: &Post, folder: &Path, url: String, max_mb: Option<u64>, max_secs: Option<u64>) -> DownloadOutcome {
    let fail = |msg: String, skipped: bool| DownloadOutcome { file: Err(msg), has_thumb: post.has_thumb, skipped, posted_at: None, duration: None, photos: Vec::new(), hq: false };
    let limit = max_secs.map_or(DOWNLOAD_TIMEOUT, Duration::from_secs);
    let cap = max_mb.map_or(VIDEO_MAX_BYTES, |mb| mb.saturating_mul(1024 * 1024));
    let dest = folder.join(format!("{}_{}_{}.mp4", safe_name(&post.account), date_stamp(post.sort_time()), safe_name(&post.id)));
    let dir = folder.to_path_buf();
    if let Ok(Err(e)) = tokio::task::spawn_blocking(move || std::fs::create_dir_all(dir)).await {
        return fail(format!("could not create the download folder: {e}"), false);
    }
    match tokio::time::timeout(limit, tiktokphoto::fetch_video(url, site.user_agent(), dest.clone(), cap, limit)).await {
        Ok(Ok(())) => {}
        Ok(Err(ImageError::TooLarge)) if max_mb.is_some() => return fail("Over the size limit for auto-downloads".into(), true),
        Ok(Err(ImageError::TooLarge)) => return fail("The video is larger than 2 GB".into(), false),
        Ok(Err(ImageError::Failed(e))) => return fail(expired_or(site, e), false),
        Err(_) if max_secs.is_some() => return fail("Over the time limit for auto-downloads".into(), true),
        Err(_) => return fail(format!("{TIMEOUT_PREFIX} after {}s", limit.as_secs()), false),
    }
    let has_thumb = post.has_thumb || frame_thumbnail(&dest, &post.id).await;
    DownloadOutcome { file: Ok(dest.to_string_lossy().into_owned()), has_thumb, skipped: false, posted_at: None, duration: None, photos: Vec::new(), hq: false }
}

/// Downloads a TikTok video in high quality through tikwm; waiting for tikwm does not count against the time limit.
async fn download_tikwm(site: &PostSite, post: &Post, folder: &Path, max_mb: Option<u64>, max_secs: Option<u64>) -> DownloadOutcome {
    let gap = Duration::from_secs(site.tikwm_gap_secs);
    match tikwm::resolve(&post.id, &site.tikwm_check_times(), gap).await {
        Ok(link) => {
            let saved = save_video(site, post, folder, link, max_mb, max_secs).await;
            DownloadOutcome { hq: saved.file.is_ok(), ..saved }
        }
        Err(e) => {
            download_log(site).failure("tikwm", &[post.url.clone()], &e);
            DownloadOutcome { file: Err(e), has_thumb: post.has_thumb, skipped: false, posted_at: None, duration: None, photos: Vec::new(), hq: false }
        }
    }
}

/// Queues a line for the Log tab.
fn note(line: String) {
    if let Ok(mut notes) = NOTES.lock() {
        notes.push(line);
    }
}

/// Downloads a post with gallery-dl: one video stays one card, anything else becomes one card per file.
async fn download_gallery(site: &PostSite, post: &Post, folder: &Path, max_mb: Option<u64>, max_secs: Option<u64>) -> DownloadOutcome {
    let fail = |msg: String, skipped: bool| DownloadOutcome { file: Err(msg), has_thumb: post.has_thumb, skipped, posted_at: None, duration: None, photos: Vec::new(), hq: false };
    let stem = format!("{}_{}_{}", safe_name(&post.account), date_stamp(post.sort_time()), safe_name(&post.id));
    let prep = folder.to_path_buf();
    let _ = tokio::task::spawn_blocking(move || std::fs::create_dir_all(prep)).await;
    let mut args = gallery_download_cmd(site, &post.url, &folder.to_string_lossy(), &stem, max_mb);
    if let Some(range) = gallerydl::file_range(post.num) {
        args.extend(["--range".to_string(), range]);
    }
    let limit = max_secs.map_or(DOWNLOAD_TIMEOUT, Duration::from_secs);
    let cleanup = |dir: PathBuf, stem: String| async move {
        let _ = tokio::task::spawn_blocking(move || {
            for file in gallery_files(&dir, &stem) {
                let _ = std::fs::remove_file(file);
            }
        })
        .await;
    };
    let out = match run(site.gallery_dl_exe_or_default(), &args, limit, &download_log(site)).await {
        Ok(o) => o,
        Err(e) => {
            cleanup(folder.to_path_buf(), stem).await;
            if max_secs.is_some() && e.starts_with(TIMEOUT_PREFIX) {
                return fail("Over the time limit for auto-downloads".into(), true);
            }
            return fail(e.replacen(TIMEOUT_PREFIX, "gallery-dl timed out", 1), false);
        }
    };
    let (dir, find_stem) = (folder.to_path_buf(), stem.clone());
    let files = tokio::task::spawn_blocking(move || gallery_files(&dir, &find_stem)).await.unwrap_or_default();
    if files.is_empty() || !out.status.success() {
        cleanup(folder.to_path_buf(), stem).await;
        let stderr = String::from_utf8_lossy(&out.stderr);
        let skipped = max_mb.is_some() && stderr.contains("larger than allowed maximum");
        let msg = if skipped {
            "Over the size limit for auto-downloads".to_string()
        } else {
            gallerydl::error_line(&stderr).unwrap_or_else(|| format!("gallery-dl exited with {} and {}", out.status, if files.is_empty() { "no file" } else { "an incomplete post" }))
        };
        return fail(msg, skipped);
    }
    if let [only] = files.as_slice() {
        if !is_image_file(only) {
            let has_thumb = post.has_thumb || frame_thumbnail(only, &post.id).await;
            return DownloadOutcome { file: Ok(only.to_string_lossy().into_owned()), has_thumb, skipped: false, posted_at: None, duration: None, photos: Vec::new(), hq: false };
        }
    }
    let mut photos = Vec::new();
    for (i, file) in files.iter().enumerate() {
        photos.push(PhotoFile { file: file.to_string_lossy().into_owned(), has_thumb: file_thumbnail(file, &photo_id(&post.id, i + 1)).await });
    }
    let first = &photos[0];
    DownloadOutcome { file: Ok(first.file.clone()), has_thumb: first.has_thumb || post.has_thumb, skipped: false, posted_at: None, duration: None, photos, hq: false }
}

/// Downloads one post, then makes sure it has a thumbnail.
pub async fn download(site: PostSite, post: Post, global_dir: String, max_mb: Option<u64>, max_secs: Option<u64>) -> DownloadOutcome {
    download_post(site, post, global_dir, max_mb, max_secs).await
}

/// True when gallery-dl downloads this card: its site lists with gallery-dl and the card has no direct link.
fn gallery_route(site: &PostSite, post: &Post) -> bool {
    if site.post_lister != PostLister::GalleryDl || !post.image_urls.is_empty() || post.video_url.is_some() {
        return false;
    }
    gallerydl::is_snap_story_url(&post.url) || post.photo || site.video_downloader != VideoDownloader::YtDlp
}

/// The expiry time in the hex `oe=` parameter of a CDN link.
fn expiry_of(url: &str) -> Option<u64> {
    let query = url.split_once('?')?.1;
    let value = query.split('&').find_map(|kv| kv.strip_prefix("oe="))?;
    u64::from_str_radix(value.split('#').next()?, 16).ok()
}

/// True when the card's direct link is past the expiry time in the link.
fn link_expired(post: &Post) -> bool {
    let link = post.video_url.as_deref().or_else(|| post.image_urls.first().map(String::as_str));
    link.and_then(expiry_of).is_some_and(|t| t <= now_secs())
}

/// The error of a download that got 403 or 410 from a listed link.
fn looks_expired(error: &str) -> bool {
    error.contains("status code 403") || error.contains("status code 410")
}

/// `error`, or `LINK_EXPIRED` when a gallery-dl listed site's link was refused as expired.
fn expired_or(site: &PostSite, error: String) -> String {
    if site.paces_downloads() && looks_expired(&error) { LINK_EXPIRED.to_string() } else { error }
}

async fn download_post(site: PostSite, post: Post, global_dir: String, max_mb: Option<u64>, max_secs: Option<u64>) -> DownloadOutcome {
    let folder = site.output_folder(&global_dir);
    if site.is_disabled() {
        return DownloadOutcome { file: Err(format!("{} is disabled in disabled_sites.json", site.name)), has_thumb: post.has_thumb, skipped: false, posted_at: None, duration: None, photos: Vec::new(), hq: false };
    }
    if site.paces_downloads() && link_expired(&post) {
        return DownloadOutcome { file: Err(LINK_EXPIRED.into()), has_thumb: post.has_thumb, skipped: false, posted_at: None, duration: None, photos: Vec::new(), hq: false };
    }
    if gallery_route(&site, &post) {
        return download_gallery(&site, &post, &folder, max_mb, max_secs).await;
    }
    if site.use_tiktok_photos && tiktokphoto::is_tiktok_url(&post.url) {
        if let Some(outcome) = download_photos(&site, &post, &folder, max_mb, max_secs).await {
            return outcome;
        }
    } else if !post.image_urls.is_empty() {
        if let Some(outcome) = save_photo_post(&site, &post, &folder, post.image_urls.clone(), None, max_mb, max_secs).await {
            return outcome;
        }
    } else if let Some(outcome) = save_video_post(&site, &post, &folder, max_mb, max_secs).await {
        return outcome;
    }
    if site.resolves_with_tikwm(&post) {
        let outcome = download_tikwm(&site, &post, &folder, max_mb, max_secs).await;
        let falls_back = site.tikwm_fallback && !post.hq_want && outcome.file.is_err() && !outcome.skipped;
        if !falls_back {
            return outcome;
        }
        if let Err(e) = &outcome.file {
            note(format!("Posts: {e}; downloading {} with yt-dlp instead", post.id));
        }
    }
    let sidecar = sidecar_path(&post.id);
    let (prep_folder, prep_sidecar) = (folder.clone(), sidecar.clone());
    let _ = tokio::task::spawn_blocking(move || {
        let _ = std::fs::create_dir_all(&prep_folder);
        if let Some(parent) = prep_sidecar.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::remove_file(&prep_sidecar);
    })
    .await;
    let args = download_cmd(&site, &post.url, &folder.to_string_lossy(), &sidecar, max_mb);
    let limit = max_secs.map_or(DOWNLOAD_TIMEOUT, Duration::from_secs);
    let out = match run(site.exe_or_default(), &args, limit, &download_log(&site)).await {
        Ok(o) => o,
        Err(e) if max_secs.is_some() && e.starts_with(TIMEOUT_PREFIX) => {
            let (dir, id) = (folder.clone(), post.id.clone());
            let _ = tokio::task::spawn_blocking(move || remove_partials(&dir, &id, 3)).await;
            let msg = "Over the time limit for auto-downloads".to_string();
            return DownloadOutcome { file: Err(msg), has_thumb: post.has_thumb, skipped: true, posted_at: None, duration: None, photos: Vec::new(), hq: false };
        }
        Err(e) => {
            let (dir, id) = (folder.clone(), post.id.clone());
            let _ = tokio::task::spawn_blocking(move || remove_partials(&dir, &id, 3)).await;
            return DownloadOutcome { file: Err(e), has_thumb: post.has_thumb, skipped: false, posted_at: None, duration: None, photos: Vec::new(), hq: false };
        }
    };
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let (find_folder, find_id, exited_ok) = (folder.clone(), post.id.clone(), out.status.success());
    let found = tokio::task::spawn_blocking(move || {
        let reported = std::fs::read(&sidecar).ok().and_then(|b| String::from_utf8(b).ok());
        let _ = std::fs::remove_file(&sidecar);
        let from_sidecar = reported.as_deref().and_then(|t| path_lines(t).find(|p| p.is_file()));
        let path = from_sidecar.or_else(|| {
            if !exited_ok {
                return None;
            }
            path_lines(&stdout).find(|p| p.is_file()).or_else(|| find_by_id(&find_folder, &find_id, 3))
        });
        (reported, path, stdout)
    })
    .await;
    let Ok((reported, path, stdout)) = found else {
        return DownloadOutcome { file: Err("could not look for the downloaded file".into()), has_thumb: post.has_thumb, skipped: false, posted_at: None, duration: None, photos: Vec::new(), hq: false };
    };
    let (posted_at, duration) = reported.as_deref().map_or((None, None), parse_meta);
    let Some(path) = path else {
        let (dir, id) = (folder.clone(), post.id.clone());
        let _ = tokio::task::spawn_blocking(move || remove_partials(&dir, &id, 3)).await;
        let stderr = String::from_utf8_lossy(&out.stderr);
        let skipped = max_mb.is_some() && (stdout.contains("larger than max-filesize") || stderr.contains("larger than max-filesize"));
        let msg = if skipped {
            "Over the size limit for auto-downloads".to_string()
        } else {
            error_line(&stderr).unwrap_or_else(|| format!("yt-dlp exited with {} and no finished file", out.status))
        };
        return DownloadOutcome { file: Err(msg), has_thumb: post.has_thumb, skipped, posted_at: None, duration: None, photos: Vec::new(), hq: false };
    };
    let has_thumb = post.has_thumb || frame_thumbnail(&path, &post.id).await;
    DownloadOutcome { file: Ok(path.to_string_lossy().into_owned()), has_thumb, skipped: false, posted_at, duration, photos: Vec::new(), hq: false }
}

/// The stream playlist URL yt-dlp reports for a post.
pub async fn resolve_m3u8(site: PostSite, url: String) -> Result<String, String> {
    let out = run(site.exe_or_default(), &m3u8_cmd(&site, &url), M3U8_TIMEOUT, &download_log(&site)).await?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    if let Some(line) = stdout.lines().map(str::trim).find(|l| l.starts_with("http")) {
        return Ok(line.to_string());
    }
    let stderr = String::from_utf8_lossy(&out.stderr);
    Err(error_line(&stderr).unwrap_or_else(|| format!("yt-dlp exited with {} and no URL", out.status)))
}

/// Plays a stream URL in `player`, or through a temporary .m3u8 file when `player` is blank.
pub fn play_stream(player: &str, url: &str, id: &str) -> Result<(), String> {
    if !player.trim().is_empty() {
        crate::filemgr::player::open_url(url, player);
        return Ok(());
    }
    let file = std::env::temp_dir().join(Path::new(&thumb_name(id)).with_extension("m3u8"));
    std::fs::write(&file, format!("#EXTM3U\n{url}\n")).map_err(|e| e.to_string())?;
    crate::filemgr::ops::open_detached(file);
    Ok(())
}

/// Sends a notification with the free space of `folder` off the async threads and returns the log lines for failures.
pub async fn send_notification(msg: notify::Message, targets: notify::Targets, folder: PathBuf) -> Vec<String> {
    tokio::task::spawn_blocking(move || notify::deliver(&notify::with_disk_space(msg, &folder), &targets, false))
        .await
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use gallerydl::{GalleryFile, Source};

    fn post_with_files(files: Vec<GalleryFile>) -> GalleryPost {
        GalleryPost { id: "77".into(), url: "https://www.instagram.com/p/x/".into(), text: "hi".into(), files, ..Default::default() }
    }

    #[test]
    fn expiry_is_read_from_the_oe_parameter() {
        assert_eq!(expiry_of("https://cdn.example/a.jpg?stp=x&oe=6B191E7F&_nc=1"), Some(0x6B191E7F));
        assert_eq!(expiry_of("https://cdn.example/a.jpg?oe=zz"), None);
        assert_eq!(expiry_of("https://cdn.example/a.jpg"), None);
        let old = Post { image_urls: vec!["https://cdn.example/a.jpg?oe=1".into()], ..Default::default() };
        assert!(link_expired(&old));
        let fresh = Post { video_url: Some("https://cdn.example/a.mp4?oe=FFFFFFFF".into()), ..Default::default() };
        assert!(!link_expired(&fresh));
    }

    #[test]
    fn refused_links_count_as_expired_only_on_paced_sites() {
        let insta = PostSite::from_preset(Preset::Instagram);
        let tiktok = PostSite::from_preset(Preset::Tiktok);
        let error = "could not download an image: https://x/a.jpg: status code 403".to_string();
        assert_eq!(expired_or(&insta, error.clone()), LINK_EXPIRED);
        assert_eq!(expired_or(&tiktok, error.clone()), error);
    }

    #[test]
    fn instagram_files_become_one_card_each_with_direct_links() {
        let site = PostSite::from_preset(Preset::Instagram);
        let files = vec![
            GalleryFile { num: 1, is_video: false, link: Some("https://cdn.example/a.jpg".into()) },
            GalleryFile { num: 2, is_video: true, link: Some("https://cdn.example/b.mp4".into()) },
        ];
        let entries = file_entries(&site, &Source::Instagram("a".into()), &post_with_files(files));
        let ids: Vec<&str> = entries.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, ["77", "77_2"]);
        assert_eq!(entries[0].image_urls, ["https://cdn.example/a.jpg"]);
        assert_eq!((entries[0].num, entries[0].photo, entries[0].thumb_url.clone()), (1, true, None));
        assert_eq!(entries[1].video_url.as_deref(), Some("https://cdn.example/b.mp4"));
        assert_eq!(entries[1].title, "hi (2/2)");
    }

    #[test]
    fn a_gallery_dl_downloader_leaves_the_card_without_a_link() {
        let mut site = PostSite::from_preset(Preset::Instagram);
        site.photo_downloader = PhotoDownloader::GalleryDl;
        let files = vec![GalleryFile { num: 1, is_video: false, link: Some("https://cdn.example/a.jpg".into()) }];
        let entries = file_entries(&site, &Source::Instagram("a".into()), &post_with_files(files));
        assert!(entries[0].image_urls.is_empty() && entries[0].video_url.is_none() && entries[0].photo);
        let card = Post { url: "https://www.instagram.com/p/x/".into(), photo: true, num: 1, ..Default::default() };
        assert!(gallery_route(&site, &card));
        let direct = Post { image_urls: vec!["u".into()], ..card.clone() };
        assert!(!gallery_route(&site, &direct));
    }

    #[test]
    fn x_videos_use_ytdlp_unless_the_card_is_a_photo() {
        let site = PostSite::from_preset(Preset::TwitterX);
        let video = Post { url: "https://x.com/a/status/1".into(), ..Default::default() };
        assert!(!gallery_route(&site, &video));
        assert!(gallery_route(&site, &Post { photo: true, ..video }));
    }

    #[test]
    fn gallery_files_take_only_the_number_after_the_stem() {
        let dir = std::env::temp_dir().join(format!("jj-gfiles-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["a_1.jpg", "a_2_2.jpg", "a_2_1.mp4", "a_3.part"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        let names = |stem: &str| gallery_files(&dir, stem).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>();
        assert_eq!(names("a"), ["a_1.jpg"]);
        assert_eq!(names("a_2"), ["a_2_1.mp4", "a_2_2.jpg"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
