//! Background work of the Posts monitor: yt-dlp calls, downloads, thumbnails and notifications.

use super::model::*;
use super::PostsMsg;
use super::gallerydl::{self, GalleryPost, Source};
use super::store::{sidecar_path, thumbs_dir};
use super::tiktokphoto::{self, ImageError, PageKind};
use super::tikwm;
use super::xprofile;
use crate::api::now_secs;
use crate::engine::exepath;
use crate::logfile::{self, CmdLog};
use crate::api::Plugin;
use crate::engine::plugins::{self, Seen};
use crate::sites::plugins::{SNAPCHAT_RSC, TIKTOK_FEED};
use crate::notify;
use crate::procs;
use std::path::{Path, PathBuf};
use std::collections::{HashMap, HashSet};
use std::process::Stdio;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;
use tokio::sync::mpsc::UnboundedSender;
mod files;
pub(super) use files::{find_by_id, find_files_by_id};
use files::{remove_partials, size_of_files};
pub use files::{discard_kept, discard_partials};
mod listing;
#[cfg(test)]
use listing::file_entries;
use listing::{check_gallery, check_x_videos, make_post};
mod download;
use download::is_image_file;
#[cfg(test)]
use download::{gallery_files, gallery_route};
pub use download::download;

const LIST_TIMEOUT: Duration = Duration::from_secs(180);
const INFO_TIMEOUT: Duration = Duration::from_secs(90);
const M3U8_TIMEOUT: Duration = Duration::from_secs(60);
/// A download without a time limit is stopped after this long with no output and no file growth.
const STALL_LIMIT: Duration = Duration::from_secs(300);
/// How often a download's files are measured for the stall limit.
const STALL_POLL: Duration = Duration::from_secs(10);
/// Start of the error `run` returns when a command exceeds its time limit.
const TIMEOUT_PREFIX: &str = "yt-dlp timed out";
/// Log notes from resolving executables and tikwm, waiting for the monitor to log them.
static NOTES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The site a running check belongs to, read by the rates tracker.
#[derive(Clone)]
struct RateCtx {
    site_id: SiteId,
}

tokio::task_local! {
    static RATE_CTX: RateCtx;
}

/// What the processes started inside a task are listed as doing, and for whom.
#[derive(Clone)]
struct ProcCtx {
    action: &'static str,
    site: Option<String>,
    account: Option<String>,
}

tokio::task_local! {
    static PROC_CTX: ProcCtx;
}

/// The label and subject of a process started now.
fn proc_ctx() -> (&'static str, procs::Subject) {
    PROC_CTX
        .try_with(|c| (c.action, procs::Subject { name: c.account.clone(), site: c.site.clone(), ..Default::default() }))
        .unwrap_or_else(|_| ("RESOLVING", procs::Subject::default()))
}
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
    /// Log lines about extra work the check did, such as a fast check fallback.
    pub lookups: Vec<String>,
    /// What the check saw of the plugins it used; the monitor logs changes.
    pub plugins: Vec<(&'static Plugin, Seen)>,
    /// The newest post id of a finished full gallery-dl listing, to be stored on the account.
    pub latest_id: Option<String>,
    /// Posts found but left for the next check because the batch was full.
    pub backlog: usize,
    /// Every id of a successful full listing; `None` when no full listing was made.
    pub listed: Option<Vec<String>>,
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
            plugins: Vec::new(),
            latest_id: None,
            backlog: 0,
            listed: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CycleReport {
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

async fn run(exe: &str, args: &[String], limit: impl Into<Limit>, log: &CmdLog) -> Result<std::process::Output, String> {
    run_as(None, procs::Tool::YtDlp, exe, args, limit, log).await
}

/// Runs a command; inside a check, a `Some` row kind also counts the requests the run made.
async fn run_as(row: Option<(crate::engine::rates::Check, crate::engine::rates::Tool)>, kind: procs::Tool, exe: &str, args: &[String], limit: impl Into<Limit>, log: &CmdLog) -> Result<std::process::Output, String> {
    let track = RATE_CTX.try_with(|c| c.site_id).ok().zip(row).map(|(site_id, (check, tool))| crate::engine::rates::begin(crate::engine::rates::Key { area: crate::engine::rates::Area::Posts, site_id, check, tool }, 1));
    let tool = row.map_or(crate::engine::rates::Tool::YtDlp, |r| r.1);
    let resolved = resolve_and_note(exe);
    let mut cmd = Command::new(&resolved);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    crate::engine::hide_window(&mut cmd);
    let started = Instant::now();
    let (action, subject) = proc_ctx();
    let limit = limit.into();
    match run_limited(&mut cmd, kind, action, subject, &limit).await {
        Ok(Ok(out)) => {
            let tidy = crate::engine::verbose::tidy(tool, out);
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
        Err(after) => {
            let why = match limit {
                Limit::Total(_) => format!("after {}s", after.as_secs()),
                Limit::Stall { .. } => format!("with no output or file growth for {}s", after.as_secs()),
            };
            log.failure(&resolved, args, &format!("timed out {why}"));
            Err(format!("{TIMEOUT_PREFIX} {why}"))
        }
    }
}

/// When a running command is given up on.
enum Limit {
    /// After this long in all.
    Total(Duration),
    /// After `STALL_LIMIT` with no output and no growth of the files in `folder` whose names hold `mark`.
    Stall { folder: PathBuf, mark: String },
}

impl From<Duration> for Limit {
    fn from(limit: Duration) -> Self {
        Limit::Total(limit)
    }
}

/// Kills the process tree when dropped, unless disarmed.
struct KillTree(Option<u32>);

impl Drop for KillTree {
    fn drop(&mut self) {
        if let Some(pid) = self.0 {
            crate::engine::kill_tree(pid);
        }
    }
}

/// Reads a pipe to its end, noting when output last arrived.
async fn drain(pipe: Option<impl AsyncRead + Unpin>, into: &mut Vec<u8>, active: &Mutex<Instant>) {
    let Some(mut pipe) = pipe else { return };
    let mut buf = [0u8; 4096];
    while let Ok(n) = pipe.read(&mut buf).await {
        if n == 0 {
            break;
        }
        into.extend_from_slice(&buf[..n]);
        *active.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
    }
}

/// Runs a command with piped output, listed in the Processes tab; `Err` holds the limit that stopped it.
async fn run_limited(cmd: &mut Command, tool: procs::Tool, action: &'static str, subject: procs::Subject, limit: &Limit) -> Result<std::io::Result<std::process::Output>, Duration> {
    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(e) => return Ok(Err(e)),
    };
    let running = procs::register(child.id(), cmd.as_std(), tool, action, subject);
    // Declared after `child`, so a cancelled run kills the tree while its root is still there to find it by.
    let mut tree = KillTree(child.id());
    let (stdout_pipe, stderr_pipe) = (child.stdout.take(), child.stderr.take());
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    let active = Mutex::new(Instant::now());
    let status = {
        let all = async { tokio::join!(drain(stdout_pipe, &mut stdout, &active), drain(stderr_pipe, &mut stderr, &active), child.wait()).2 };
        tokio::pin!(all);
        match limit {
            Limit::Total(total) => tokio::time::timeout(*total, &mut all).await.map_err(|_| *total)?,
            Limit::Stall { folder, mark } => {
                let mut size = 0;
                loop {
                    tokio::select! {
                        status = &mut all => break status,
                        _ = tokio::time::sleep(STALL_POLL) => {}
                    }
                    let (folder, mark) = (folder.clone(), mark.clone());
                    let now = tokio::task::spawn_blocking(move || size_of_files(&folder, &mark, 3)).await.unwrap_or(size);
                    let mut active = active.lock().unwrap_or_else(|e| e.into_inner());
                    if now != size {
                        (size, *active) = (now, Instant::now());
                    } else if active.elapsed() >= STALL_LIMIT {
                        return Err(STALL_LIMIT);
                    }
                }
            }
        }
    };
    let status = match status {
        Ok(status) => status,
        Err(e) => return Ok(Err(e)),
    };
    tree.0 = None;
    running.exited(status.code());
    Ok(Ok(std::process::Output { status, stdout, stderr }))
}

/// Looks up the channel ID of the TikTok account that posted the video at `url`.
pub async fn resolve_channel_id(exe: String, user_agent: Option<String>, device_id: String, url: String, site: String, account: String) -> Result<String, String> {
    let mut args = vec!["--no-warnings".to_string()];
    args.extend(user_agent.into_iter().flat_map(|ua| ["--user-agent".to_string(), ua]));
    if device_id_ok(&device_id) {
        args.extend(["--extractor-args".to_string(), format!("tiktok:device_id={}", device_id.trim())]);
    }
    args.extend(["--no-playlist", "--print", "channel_id"].map(String::from));
    args.push(url);
    let log = CmdLog::new(false, false, |_| PathBuf::new());
    let ctx = ProcCtx { action: "RESOLVING", site: Some(site), account: Some(account) };
    let out = PROC_CTX.scope(ctx, run(&exe, &args, INFO_TIMEOUT, &log)).await?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    match stdout.lines().map(str::trim).find(|l| !l.is_empty() && *l != "NA") {
        Some(id) => Ok(id.to_string()),
        None => Err(error_line(&String::from_utf8_lossy(&out.stderr)).unwrap_or_else(|| "no channel ID was returned".into())),
    }
}

/// Checks every enabled account of the given sites once, sequentially, reporting each account's start and end on `progress`.
pub async fn check_cycle(sites: Vec<PostSite>, mut known: HashSet<String>, no_video: HashSet<String>, progress: &UnboundedSender<PostsMsg>) -> CycleReport {
    let mut accounts = Vec::new();
    for site in &sites {
        for acct in site.accounts.iter().filter(|a| a.enabled) {
            let signal = |on| {
                let _ = progress.send(PostsMsg::AccountChecking { site_id: site.id, name: acct.name.clone(), on });
            };
            signal(true);
            let ctx = RateCtx { site_id: site.id };
            let listed = ProcCtx { action: "CHECKING", site: Some(site.name.clone()), account: Some(acct.name.clone()) };
            let report = PROC_CTX.scope(listed, RATE_CTX.scope(ctx, check_account(site, acct, &known, &no_video))).await;
            signal(false);
            known.extend(report.new_posts.iter().map(|p| p.id.clone()));
            accounts.push(report);
        }
    }
    CycleReport { accounts }
}

/// A plugin's state from a run's stderr; `Absent` only when `absent_counts` says the run should have used it.
fn plugin_seen(plugin: &Plugin, stderr: &str, absent_counts: bool) -> Seen {
    let lines: Vec<String> = stderr.lines().map(str::to_string).collect();
    match plugins::seen_version(&lines, plugin) {
        Some(v) => Seen::Loaded(v),
        None if absent_counts => Seen::Absent,
        None => Seen::Unknown,
    }
}

async fn check_account(site: &PostSite, acct: &Account, known: &HashSet<String>, no_video: &HashSet<String>) -> AccountReport {
    let fail = |e: String| AccountReport { error: Some(e), ..AccountReport::blank(site, acct) };
    if site.is_disabled() {
        return fail(format!("{} is disabled in disabled_sites.json", site.name));
    }
    match site.post_lister {
        PostLister::GalleryDl => {
            return match gallerydl::source_of(&acct.url) {
                Some(source) => check_gallery(site, acct, &source, known, no_video).await,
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
    let mut out = match run_as(Some((crate::engine::rates::Check::Normal, crate::engine::rates::Tool::YtDlp)), procs::Tool::YtDlp, site.exe_or_default(), &account_checker_cmd(site, acct), LIST_TIMEOUT, &log).await {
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
        out = match run_as(Some((crate::engine::rates::Check::Normal, crate::engine::rates::Tool::YtDlp)), procs::Tool::YtDlp, site.exe_or_default(), &checker_cmd(site, &format!("tiktokuser:{id}")), LIST_TIMEOUT, &log).await {
            Ok(o) => o,
            Err(e) => return fail(e),
        };
        stdout = String::from_utf8_lossy(&out.stdout).into_owned();
        entries = stdout.lines().filter_map(parse_entry).collect();
    }
    let channel_id = if acct.is_tiktok() { stdout.lines().find_map(channel_id_of).filter(|id| acct.channel_id.as_deref() != Some(id)) } else { None };
    let seen = plugin_seen(&TIKTOK_FEED, &String::from_utf8_lossy(&out.stderr), false);
    let plugins = vec![(&TIKTOK_FEED, seen)];
    if entries.is_empty() && !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return AccountReport { error: Some(error_line(&stderr).unwrap_or_else(|| format!("yt-dlp exited with {}", out.status))), plugins, ..AccountReport::blank(site, acct) };
    }
    let listed = (out.status.success() && !entries.is_empty()).then(|| entries.iter().map(|e| e.id.clone()).collect());
    let new_posts: Vec<Post> = entries.into_iter().filter(|e| !known.contains(&e.id)).map(|e| make_post(site, acct, e)).collect();
    AccountReport { new_posts, channel_id, plugins, listed, ..AccountReport::blank(site, acct) }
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
    report.listed = Some(ids.clone());
    let ids: Vec<String> = ids.into_iter().filter(|id| !known.contains(id) && !no_video.contains(id)).collect();
    let last_error = check_x_videos(site, acct, user, ids, &mut report).await;
    if report.new_posts.is_empty() && report.no_video.is_empty() {
        report.error = last_error;
    }
    report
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
    let subject = procs::Subject { file: Some(video.to_path_buf()), ..proc_ctx().1 };
    let run = procs::status(&mut cmd, procs::Tool::Ffmpeg, "THUMBNAIL", subject);
    let ok = matches!(tokio::time::timeout(Duration::from_secs(30), run).await, Ok(Ok(s)) if s.success());
    ok && tokio::task::spawn_blocking(move || out.is_file()).await.unwrap_or(false)
}

/// Queues a line for the Log tab.
pub(super) fn note(line: String) {
    if let Ok(mut notes) = NOTES.lock() {
        notes.push(line);
    }
}

/// The stream playlist URL yt-dlp reports for a post.
pub async fn resolve_m3u8(site: PostSite, url: String) -> Result<String, String> {
    let ctx = ProcCtx { action: "RESOLVING", site: Some(site.name.clone()), account: None };
    let out = PROC_CTX.scope(ctx, run(site.exe_or_default(), &m3u8_cmd(&site, &url), M3U8_TIMEOUT, &download_log(&site))).await?;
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
pub async fn send_notification(msg: notify::Message, targets: notify::Targets, folder: PathBuf, on_click: impl Fn() + Send + 'static) -> Vec<String> {
    tokio::task::spawn_blocking(move || notify::deliver(&notify::with_disk_space(msg, &folder), &targets, false, on_click))
        .await
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use gallerydl::GalleryFile;

    fn post_with_files(files: Vec<GalleryFile>) -> GalleryPost {
        GalleryPost { id: "77".into(), url: "https://www.instagram.com/p/x/".into(), text: "hi".into(), files, ..Default::default() }
    }

    #[test]
    fn instagram_files_become_one_card_each_with_direct_links() {
        let site = PostSite::from_preset(Preset::Instagram);
        let files = vec![
            GalleryFile { num: 1, is_video: false, link: Some("https://cdn.example/a.jpg".into()) },
            GalleryFile { num: 2, is_video: true, link: Some("https://cdn.example/b.mp4".into()) },
        ];
        let entries = file_entries(&site, &post_with_files(files));
        let ids: Vec<&str> = entries.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, ["77", "77_2"]);
        assert_eq!(entries[0].image_urls, ["https://cdn.example/a.jpg"]);
        assert_eq!((entries[0].num, entries[0].photo), (1, true));
        assert_eq!(entries[1].video_url.as_deref(), Some("https://cdn.example/b.mp4"));
        assert_eq!(entries[1].title, "hi (2/2)");
    }

    #[test]
    fn a_gallery_dl_downloader_leaves_the_card_without_a_link() {
        let mut site = PostSite::from_preset(Preset::Instagram);
        site.photo_downloader = PhotoDownloader::GalleryDl;
        let files = vec![GalleryFile { num: 1, is_video: false, link: Some("https://cdn.example/a.jpg".into()) }];
        let entries = file_entries(&site, &post_with_files(files));
        assert!(entries[0].image_urls.is_empty() && entries[0].video_url.is_none() && entries[0].photo);
        let card = Post { url: "https://www.instagram.com/p/x/".into(), photo: true, num: 1, ..Default::default() };
        assert!(gallery_route(&site, &card));
        let direct = Post { image_urls: vec!["u".into()], ..card.clone() };
        assert!(!gallery_route(&site, &direct));
    }

    #[test]
    fn x_videos_use_ytdlp_when_chosen_unless_the_card_is_a_photo() {
        let mut site = PostSite::from_preset(Preset::TwitterX);
        let video = Post { url: "https://x.com/a/status/1".into(), ..Default::default() };
        // The preset downloads directly, so a card that came without a link goes to gallery-dl.
        assert!(gallery_route(&site, &video));
        site.video_downloader = VideoDownloader::YtDlp;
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

    #[test]
    fn sync_matches_files_to_posts_by_id_token() {
        let dir = std::env::temp_dir().join(format!("jj-sync-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("moved")).unwrap();
        for name in ["bob_20260101_111_720p.mp4", "bob_20260101_111_720p.webp", "moved/bob_20260101_222.mp4", "bob_20260101_333_1.jpg", "bob_20260101_333_2.jpg", "bob_20260101_4440.mp4"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        let post = |id: &str, photo: bool| (id.to_string(), photo, true);
        let posts = [post("111", false), post("222", false), post("333", true), post("333_2", true), post("444", false)];
        let mut found: Vec<(String, String)> = find_files_by_id(&[dir.clone()], &posts);
        found.sort();
        let name = |p: &str| Path::new(p).file_name().unwrap().to_string_lossy().into_owned();
        let got: Vec<(String, String)> = found.iter().map(|(id, p)| (id.clone(), name(p))).collect();
        assert_eq!(
            got,
            [("111".into(), "bob_20260101_111_720p.mp4".into()), ("222".into(), "bob_20260101_222.mp4".into()), ("333".into(), "bob_20260101_333_1.jpg".into()), ("333_2".into(), "bob_20260101_333_2.jpg".into())]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
