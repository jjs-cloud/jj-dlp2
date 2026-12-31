//! Listing posts with gallery-dl and turning entries into posts.

use super::*;

/// The card for a snap or post listed by gallery-dl, without any direct link.
pub(super) fn gallery_entry(post: &GalleryPost) -> Entry {
    Entry {
        id: post.id.clone(),
        url: post.url.clone(),
        title: post.card_title(),
        posted_at: post.posted_at,
        duration: None,
        image_urls: Vec::new(),
        video_url: None,
        num: post.num,
        photo: false,
    }
}

/// The card for a Snapchat snap; its media link is kept when the matching downloader is Direct.
pub(super) fn snap_entry(site: &PostSite, post: &GalleryPost) -> Entry {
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

/// One card per file of an X or Instagram post.
pub(super) fn file_entries(site: &PostSite, post: &GalleryPost) -> Vec<Entry> {
    post.files
        .iter()
        .enumerate()
        .map(|(i, file)| {
            let direct = if file.is_video { site.video_downloader == VideoDownloader::Direct } else { site.photo_downloader == PhotoDownloader::Direct };
            Entry {
                id: photo_id(&post.id, file.num as usize),
                url: post.url.clone(),
                title: post.file_title(file, i + 1),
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
pub(super) async fn check_gallery(site: &PostSite, acct: &Account, source: &Source, known: &HashSet<String>, no_video: &HashSet<String>) -> AccountReport {
    let mut report = AccountReport::blank(site, acct);
    let fail = |report: AccountReport, e: String| AccountReport { error: Some(e), ..report };
    let log = checker_log(site, acct);
    if let (Some(cmd), Some(stored)) = (gallery_fast_cmd(site, &acct.url), acct.latest_id.as_deref()) {
        let out = match run_as(Some((crate::engine::rates::Check::FastListing, crate::engine::rates::Tool::GalleryDl)), procs::Tool::Other, site.gallery_dl_exe_or_default(), &cmd, LIST_TIMEOUT, &log).await {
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
    let out = match run_as(Some((crate::engine::rates::Check::Full, crate::engine::rates::Tool::GalleryDl)), procs::Tool::Other, site.gallery_dl_exe_or_default(), &gallery_cmd(site, &acct.url), LIST_TIMEOUT, &log).await {
        Ok(o) => o,
        Err(e) => return fail(report, e.replacen(TIMEOUT_PREFIX, "gallery-dl timed out", 1)),
    };
    let stderr = String::from_utf8_lossy(&out.stderr);
    let mut module_absent = false;
    if matches!(source, Source::Snapchat(_)) {
        let ran = gallerydl::error_line(&stderr).is_none() && site.gallery_dl_args.contains("gallery-dl-custom");
        let seen = plugin_seen(&SNAPCHAT_RSC, &stderr, ran);
        module_absent = seen == Seen::Absent;
        report.plugins.push((&SNAPCHAT_RSC, seen));
    }
    let listed = match gallerydl::parse_listing(&String::from_utf8_lossy(&out.stdout), source.user()) {
        Ok(t) => t,
        Err(e) => return fail(report, gallerydl::error_line(&stderr).unwrap_or(e)),
    };
    if listed.is_empty() {
        let error = gallerydl::error_line(&stderr)
            .or_else(|| gallerydl::module_warning(&stderr))
            .or_else(|| module_absent.then(|| SNAPCHAT_PLUGIN_MISSING.to_string()));
        if error.is_none() && matches!(source, Source::Snapchat(_)) && out.status.success() && !out.stdout.is_empty() {
            report.listed = Some(Vec::new());
            return report;
        }
        let why = error.unwrap_or_else(|| "gallery-dl found no posts; the account may be private or Firefox is not logged in".into());
        return fail(report, why);
    }
    let latest = gallerydl::latest_id(&listed);
    if gallerydl::error_line(&stderr).is_none() {
        report.listed = Some(listed.iter().map(|p| p.id.clone()).collect());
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
            file_entries(site, &post)
        };
        for entry in entries {
            report.new_posts.push(make_post(site, acct, entry));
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
pub(super) async fn check_x_videos(site: &PostSite, acct: &Account, user: &str, ids: Vec<String>, report: &mut AccountReport) -> Option<String> {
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
                report.new_posts.push(make_post(site, acct, Entry { id, url, ..entry }));
            }
            None if stderr.contains("No video could be found") => report.no_video.push(id),
            None => last_error = Some(error_line(&stderr).unwrap_or_else(|| format!("yt-dlp exited with {}", out.status))),
        }
    }
    last_error
}

/// Builds a post from a listed entry.
pub(super) fn make_post(site: &PostSite, acct: &Account, entry: Entry) -> Post {
    Post {
        id: entry.id,
        site_id: site.id,
        account: acct.name.clone(),
        title: entry.title,
        url: entry.url,
        posted_at: entry.posted_at,
        duration: entry.duration,
        found_at: now_secs(),
        image_urls: entry.image_urls,
        video_url: entry.video_url,
        num: entry.num,
        photo: entry.photo,
        ..Default::default()
    }
}
