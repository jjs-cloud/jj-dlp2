//! Downloading a post's photos and videos.

use super::*;

/// The `YYYYMMDD` date of a Unix time, for file names.
pub(super) fn date_stamp(secs: u64) -> String {
    let time = i64::try_from(secs).ok().and_then(|s| chrono::DateTime::from_timestamp(s, 0));
    time.map_or_else(|| "00000000".to_string(), |t| t.format("%Y%m%d").to_string())
}

/// Downloads every image in order; fails with `TooLarge` when together they are over `cap` bytes.
pub(super) async fn fetch_images(urls: Vec<String>, user_agent: Option<String>, referer: Option<&'static str>, cap: u64) -> Result<Vec<Vec<u8>>, ImageError> {
    let (mut images, mut total) = (Vec::new(), 0u64);
    for url in urls {
        let bytes = tiktokphoto::fetch_image(url, user_agent.clone(), referer, cap - total).await?;
        total += bytes.len() as u64;
        images.push(bytes);
    }
    Ok(images)
}

/// Writes the images into `folder` as `account_date_id_N.ext` and makes a thumbnail for each; removes what it wrote on failure.
pub(super) fn save_photos(folder: &Path, post: &Post, images: &[Vec<u8>]) -> Result<Vec<PhotoFile>, String> {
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
pub(super) async fn download_photos(site: &PostSite, post: &Post, folder: &Path, max_mb: Option<u64>, max_secs: Option<u64>) -> Option<DownloadOutcome> {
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
pub(super) async fn save_photo_post(site: &PostSite, post: &Post, folder: &Path, urls: Vec<String>, referer: Option<&'static str>, max_mb: Option<u64>, max_secs: Option<u64>) -> Option<DownloadOutcome> {
    if urls.is_empty() {
        return None;
    }
    let user_agent = site.user_agent();
    let fail = |msg: String, skipped: bool| DownloadOutcome { file: Err(msg), has_thumb: post.has_thumb, skipped, posted_at: None, duration: None, photos: Vec::new(), hq: false };
    let limit = max_secs.map(Duration::from_secs);
    let cap = max_mb.map_or(PHOTO_MAX_BYTES, |mb| mb.saturating_mul(1024 * 1024));
    // Without a time limit, the connection's read timeout ends a stalled transfer.
    let fetch = fetch_images(urls, user_agent, referer, cap);
    let fetched = match limit {
        Some(limit) => tokio::time::timeout(limit, fetch).await.ok(),
        None => Some(fetch.await),
    };
    let images = match fetched.ok_or(()) {
        Ok(Ok(images)) => images,
        Ok(Err(ImageError::TooLarge)) if max_mb.is_some() => return Some(fail("Over the size limit for auto-downloads".into(), true)),
        Ok(Err(ImageError::TooLarge)) => return Some(fail("The images are larger than 500 MB".into(), false)),
        Ok(Err(ImageError::Failed(e))) => return Some(fail(e, false)),
        Err(()) => return Some(fail("Over the time limit for auto-downloads".into(), true)),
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
pub(super) fn is_image_file(path: &Path) -> bool {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    ["jpg", "jpeg", "png", "webp", "gif"].contains(&ext.as_str())
}

/// The files gallery-dl saved for one post as `{stem}_N.ext`, in order of N.
pub(super) fn gallery_files(dir: &Path, stem: &str) -> Vec<PathBuf> {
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
pub(super) async fn file_thumbnail(path: &Path, id: &str) -> bool {
    if !is_image_file(path) {
        return frame_thumbnail(path, id).await;
    }
    let (path, id) = (path.to_path_buf(), id.to_string());
    tokio::task::spawn_blocking(move || std::fs::read(path).is_ok_and(|bytes| save_thumbnail(&bytes, &id))).await.unwrap_or(false)
}

/// Downloads the video of a snap into `folder`; `None` when the post has no video link.
pub(super) async fn save_video_post(site: &PostSite, post: &Post, folder: &Path, max_mb: Option<u64>, max_secs: Option<u64>) -> Option<DownloadOutcome> {
    let url = post.video_url.clone()?;
    Some(save_video(site, post, folder, url, max_mb, max_secs).await)
}

/// Downloads the video at `url` into `folder` as `account_date_id.mp4`.
pub(super) async fn save_video(site: &PostSite, post: &Post, folder: &Path, url: String, max_mb: Option<u64>, max_secs: Option<u64>) -> DownloadOutcome {
    let fail = |msg: String, skipped: bool| DownloadOutcome { file: Err(msg), has_thumb: post.has_thumb, skipped, posted_at: None, duration: None, photos: Vec::new(), hq: false };
    let limit = max_secs.map(Duration::from_secs);
    let cap = max_mb.map_or(VIDEO_MAX_BYTES, |mb| mb.saturating_mul(1024 * 1024));
    let dest = folder.join(format!("{}_{}_{}.mp4", safe_name(&post.account), date_stamp(post.sort_time()), safe_name(&post.id)));
    let dir = folder.to_path_buf();
    if let Ok(Err(e)) = tokio::task::spawn_blocking(move || std::fs::create_dir_all(dir)).await {
        return fail(format!("could not create the download folder: {e}"), false);
    }
    let fetch = tiktokphoto::fetch_video(url, site.user_agent(), dest.clone(), cap, limit);
    let fetched = match limit {
        Some(limit) => tokio::time::timeout(limit, fetch).await.ok(),
        None => Some(fetch.await),
    };
    match fetched.ok_or(()) {
        Ok(Ok(())) => {}
        Ok(Err(ImageError::TooLarge)) if max_mb.is_some() => return fail("Over the size limit for auto-downloads".into(), true),
        Ok(Err(ImageError::TooLarge)) => return fail("The video is larger than 2 GB".into(), false),
        Ok(Err(ImageError::Failed(e))) => return fail(e, false),
        Err(()) => return fail("Over the time limit for auto-downloads".into(), true),
    }
    let has_thumb = post.has_thumb || frame_thumbnail(&dest, &post.id).await;
    DownloadOutcome { file: Ok(dest.to_string_lossy().into_owned()), has_thumb, skipped: false, posted_at: None, duration: None, photos: Vec::new(), hq: false }
}

/// Downloads a TikTok video in high quality through tikwm; waiting for tikwm does not count against the time limit.
pub(super) async fn download_tikwm(site: &PostSite, post: &Post, folder: &Path, max_mb: Option<u64>, max_secs: Option<u64>) -> DownloadOutcome {
    match tikwm::resolve(&post.id, &site.tikwm_check_times()).await {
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

/// Downloads a post with gallery-dl: one video stays one card, anything else becomes one card per file.
pub(super) async fn download_gallery(site: &PostSite, post: &Post, folder: &Path, max_mb: Option<u64>, max_secs: Option<u64>) -> DownloadOutcome {
    let fail = |msg: String, skipped: bool| DownloadOutcome { file: Err(msg), has_thumb: post.has_thumb, skipped, posted_at: None, duration: None, photos: Vec::new(), hq: false };
    let stem = format!("{}_{}_{}", safe_name(&post.account), date_stamp(post.sort_time()), safe_name(&post.id));
    let prep = folder.to_path_buf();
    let _ = tokio::task::spawn_blocking(move || std::fs::create_dir_all(prep)).await;
    let mut args = gallery_download_cmd(site, &post.url, &folder.to_string_lossy(), &stem, max_mb);
    if let Some(range) = gallerydl::file_range(post.num) {
        args.extend(["--range".to_string(), range]);
    }
    let limit = max_secs.map_or_else(|| Limit::Stall { folder: folder.to_path_buf(), mark: stem.clone() }, |s| Limit::Total(Duration::from_secs(s)));
    let cleanup = |dir: PathBuf, stem: String| async move {
        let _ = tokio::task::spawn_blocking(move || {
            for file in gallery_files(&dir, &stem) {
                let _ = std::fs::remove_file(file);
            }
        })
        .await;
    };
    let out = match run_as(None, procs::Tool::Other, site.gallery_dl_exe_or_default(), &args, limit, &download_log(site)).await {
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
    let ctx = ProcCtx { action: "DOWNLOADING", site: Some(site.name.clone()), account: Some(post.account.clone()) };
    PROC_CTX.scope(ctx, download_post(site, post, global_dir, max_mb, max_secs)).await
}

/// True when gallery-dl downloads this card: its site lists with gallery-dl and the card has no direct link.
pub(super) fn gallery_route(site: &PostSite, post: &Post) -> bool {
    if site.post_lister != PostLister::GalleryDl || !post.image_urls.is_empty() || post.video_url.is_some() {
        return false;
    }
    gallerydl::is_snap_story_url(&post.url) || post.photo || site.video_downloader != VideoDownloader::YtDlp
}

pub(super) async fn download_post(site: PostSite, post: Post, global_dir: String, max_mb: Option<u64>, max_secs: Option<u64>) -> DownloadOutcome {
    let folder = site.output_folder(&global_dir);
    if site.is_disabled() {
        return DownloadOutcome { file: Err(format!("{} is disabled in disabled_sites.json", site.name)), has_thumb: post.has_thumb, skipped: false, posted_at: None, duration: None, photos: Vec::new(), hq: false };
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
    let mut args = download_cmd(&site, &post.url, &folder.to_string_lossy(), &sidecar, max_mb);
    // Without a time limit, a failed download is kept for Retry to resume. `--part` overrides `--no-part`,
    // so that the unfinished file cannot be taken for a finished one.
    let resumable = max_secs.is_none();
    if resumable {
        args.push("--part".to_string());
    }
    let limit = max_secs.map_or_else(|| Limit::Stall { folder: folder.clone(), mark: post.id.clone() }, |s| Limit::Total(Duration::from_secs(s)));
    let out = match run(site.exe_or_default(), &args, limit, &download_log(&site)).await {
        Ok(o) => o,
        Err(e) if max_secs.is_some() && e.starts_with(TIMEOUT_PREFIX) => {
            let (dir, id) = (folder.clone(), post.id.clone());
            let _ = tokio::task::spawn_blocking(move || remove_partials(&dir, &id, 3)).await;
            let msg = "Over the time limit for auto-downloads".to_string();
            return DownloadOutcome { file: Err(msg), has_thumb: post.has_thumb, skipped: true, posted_at: None, duration: None, photos: Vec::new(), hq: false };
        }
        Err(e) => {
            if !resumable {
                let (dir, id) = (folder.clone(), post.id.clone());
                let _ = tokio::task::spawn_blocking(move || remove_partials(&dir, &id, 3)).await;
            }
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
        let stderr = String::from_utf8_lossy(&out.stderr);
        let skipped = max_mb.is_some() && (stdout.contains("larger than max-filesize") || stderr.contains("larger than max-filesize"));
        if !resumable || skipped {
            let (dir, id) = (folder.clone(), post.id.clone());
            let _ = tokio::task::spawn_blocking(move || remove_partials(&dir, &id, 3)).await;
        }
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
