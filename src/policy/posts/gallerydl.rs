//! Reads gallery-dl's JSON listing of an X/Twitter, Instagram or Snapchat account into posts.

use super::model::{photo_id, photo_title};
use super::xprofile::{self, host_is};
use serde_json::Value;

/// Posts taken from one listing; the profile feed holds 12 posts per request.
pub const MAX_POSTS: usize = 12;

/// One file of a listed post.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GalleryFile {
    /// Position in the post, counting from 1.
    pub num: u32,
    pub is_video: bool,
    /// The direct link: the image, or the pre-merged video; `None` when the listing has no direct video link.
    pub link: Option<String>,
}

/// One post found in the listing.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GalleryPost {
    pub id: String,
    /// The post's page URL.
    pub url: String,
    pub text: String,
    pub posted_at: Option<u64>,
    /// True when a file of the post is a video.
    pub has_video: bool,
    /// Image links in order; full size for X, as listed for Instagram.
    pub photos: Vec<String>,
    /// A preview image link, when the listing gives one.
    pub thumb: Option<String>,
    /// A video link to download directly, when the listing gives one.
    pub video: Option<String>,
    /// The file's 1-based position in its post when the listing gives one; 0 otherwise.
    pub num: u32,
    /// Every file of an X or Instagram post, in order; empty for Snapchat snaps.
    pub files: Vec<GalleryFile>,
}

impl GalleryPost {
    /// The title of file `n` (counting from 1): the text's first line, else a generic one, numbered when the post has several files.
    pub fn file_title(&self, file: &GalleryFile, n: usize) -> String {
        let line = self.text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
        let base = if !line.is_empty() {
            line
        } else if file.is_video {
            "Video post"
        } else {
            "Photo post"
        };
        photo_title(base, n, self.files.len())
    }

    /// Each card id of the post with its current direct link.
    pub fn links(&self) -> Vec<(String, Option<String>)> {
        if self.files.is_empty() {
            return vec![(self.id.clone(), self.video.clone().or_else(|| self.photos.first().cloned()))];
        }
        self.files.iter().map(|f| (photo_id(&self.id, f.num as usize), f.link.clone())).collect()
    }

    /// True when the post has any file to download.
    pub fn has_media(&self) -> bool {
        self.has_video || !self.photos.is_empty()
    }

    /// The card title: the first line of the text, else a generic one.
    pub fn card_title(&self) -> String {
        let line = self.text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
        match (line.is_empty(), self.has_video) {
            (false, _) => line.to_string(),
            (true, true) => "Video post".to_string(),
            (true, false) => "Photo post".to_string(),
        }
    }

    /// A small preview image link for the card thumbnail.
    pub fn thumb_url(&self) -> Option<String> {
        self.thumb.clone().or_else(|| self.photos.first().map(|p| p.replace("name=orig", "name=small")))
    }
}

/// A site gallery-dl is used for, with the profile's username.
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    Twitter(String),
    Instagram(String),
    Snapchat(String),
}

impl Source {
    pub fn user(&self) -> &str {
        match self {
            Source::Twitter(u) | Source::Instagram(u) | Source::Snapchat(u) => u,
        }
    }
}

/// The site and username of a profile URL gallery-dl can list; `None` for any other URL.
pub fn source_of(url: &str) -> Option<Source> {
    if let Some(user) = xprofile::profile_user(url) {
        return Some(Source::Twitter(user));
    }
    if let Some(user) = instagram_user(url) {
        return Some(Source::Instagram(user));
    }
    snapchat_user(url).map(Source::Snapchat)
}

/// The username of a snapchat.com `@user` or `add/user` profile URL; `None` for any other page.
fn snapchat_user(url: &str) -> Option<String> {
    let rest = url.trim().split_once("://")?.1;
    let (host, path) = rest.split_once('/')?;
    if !host_is(&host.to_ascii_lowercase(), "snapchat.com") {
        return None;
    }
    let mut segs = path.split(['?', '#']).next()?.split('/').filter(|s| !s.is_empty());
    let first = segs.next()?;
    let user = match first.strip_prefix('@') {
        Some(u) => u,
        None if first.eq_ignore_ascii_case("add") => segs.next()?,
        None => return None,
    };
    let valid = !user.is_empty() && user.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'));
    (valid && segs.next().is_none()).then(|| user.to_string())
}

/// The username of an instagram.com profile URL, with or without a trailing `/posts`.
fn instagram_user(url: &str) -> Option<String> {
    const RESERVED: [&str; 8] = ["p", "reel", "reels", "explore", "stories", "accounts", "tv", "direct"];
    let rest = url.trim().split_once("://")?.1;
    let (host, path) = rest.split_once('/')?;
    if !host_is(&host.to_ascii_lowercase(), "instagram.com") {
        return None;
    }
    let mut segs = path.split(['?', '#']).next()?.split('/').filter(|s| !s.is_empty());
    let user = segs.next()?;
    let valid = user.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.') && !RESERVED.contains(&user.to_ascii_lowercase().as_str());
    let tail_ok = match segs.next() {
        None => true,
        Some(s) => s.eq_ignore_ascii_case("posts") && segs.next().is_none(),
    };
    (valid && tail_ok).then(|| user.to_string())
}

/// The profile URL of an account: X, Snapchat and Instagram URLs lose a trailing `/` (Instagram also `/posts`); others are unchanged.
pub fn profile_url(url: &str) -> String {
    let base = url.trim().trim_end_matches('/');
    match source_of(url) {
        Some(Source::Instagram(_)) => strip_tab(base, "/posts").to_string(),
        Some(Source::Twitter(_) | Source::Snapchat(_)) => base.to_string(),
        None => url.trim().to_string(),
    }
}

/// `base` without a trailing `tab` path segment, ignoring case.
fn strip_tab<'a>(base: &'a str, tab: &str) -> &'a str {
    let cut = base.len().saturating_sub(tab.len());
    if base.is_char_boundary(cut) && base[cut..].eq_ignore_ascii_case(tab) { base[..cut].trim_end_matches('/') } else { base }
}

fn id_of(v: &Value) -> Option<String> {
    match v {
        Value::Number(n) => Some(n.to_string()),
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        _ => None,
    }
}

/// Unix seconds of a gallery-dl `YYYY-MM-DD HH:MM:SS` date, which is UTC.
fn date_secs(s: &str) -> Option<u64> {
    let t = chrono::NaiveDateTime::parse_from_str(s.trim(), "%Y-%m-%d %H:%M:%S").ok()?;
    u64::try_from(t.and_utc().timestamp()).ok()
}

/// The post with `id`, added by `make` when it is not in `posts` yet.
fn post_with<'a>(posts: &'a mut Vec<GalleryPost>, id: &str, make: impl FnOnce() -> GalleryPost) -> &'a mut GalleryPost {
    let idx = match posts.iter().position(|p| p.id == id) {
        Some(i) => i,
        None => {
            posts.push(make());
            posts.len() - 1
        }
    };
    &mut posts[idx]
}

/// The file position the listing gives, else the next free one.
fn file_num(meta: &Value, listed: usize) -> u32 {
    meta.get("num").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok()).filter(|n| *n > 0).unwrap_or(listed as u32 + 1)
}

/// Adds one listed message of an X post to `posts`.
fn add_tweet(posts: &mut Vec<GalleryPost>, user: &str, url: Option<&str>, meta: &Value) {
    let author = meta.get("author").and_then(|a| a.get("name")).and_then(Value::as_str);
    if author.is_some_and(|a| !a.eq_ignore_ascii_case(user)) {
        return;
    }
    let Some(id) = meta.get("tweet_id").and_then(id_of) else { return };
    let post = post_with(posts, &id, || GalleryPost {
        url: format!("https://x.com/{user}/status/{id}"),
        text: meta.get("content").and_then(Value::as_str).unwrap_or("").trim().to_string(),
        posted_at: meta.get("date").and_then(Value::as_str).and_then(date_secs),
        id: id.clone(),
        ..Default::default()
    });
    let Some(url) = url else { return };
    let num = file_num(meta, post.files.len());
    match meta.get("type").and_then(Value::as_str) {
        Some("photo") if !post.photos.iter().any(|p| p == url) => {
            post.photos.push(url.to_string());
            post.files.push(GalleryFile { num, is_video: false, link: Some(url.to_string()) });
        }
        Some("photo") | None => {}
        Some(_) => {
            post.has_video = true;
            if !post.files.iter().any(|f| f.num == num) {
                post.files.push(GalleryFile { num, is_video: true, link: (!url.starts_with("ytdl:")).then(|| url.to_string()) });
            }
        }
    }
}

/// Adds one listed message of an Instagram post to `posts`.
fn add_instagram(posts: &mut Vec<GalleryPost>, user: &str, url: Option<&str>, meta: &Value) {
    let owner = meta.get("username").and_then(Value::as_str);
    if owner.is_some_and(|o| !o.eq_ignore_ascii_case(user)) {
        return;
    }
    let Some(id) = meta.get("post_id").and_then(id_of) else { return };
    let text = |k: &str| meta.get(k).and_then(Value::as_str);
    let post = post_with(posts, &id, || GalleryPost {
        url: text("post_url").unwrap_or("").to_string(),
        text: text("description").unwrap_or("").trim().to_string(),
        posted_at: text("post_date").or_else(|| text("date")).and_then(date_secs),
        id: id.clone(),
        ..Default::default()
    });
    let Some(url) = url else { return };
    if post.thumb.is_none() {
        post.thumb = text("display_url").map(str::to_string);
    }
    let video = url.starts_with("ytdl:") || meta.get("video_url").is_some_and(Value::is_string);
    let num = file_num(meta, post.files.len());
    if video {
        post.has_video = true;
        if !post.files.iter().any(|f| f.num == num) {
            post.files.push(GalleryFile { num, is_video: true, link: text("video_url").map(str::to_string) });
        }
    } else if !post.photos.iter().any(|p| p == url) {
        post.photos.push(url.to_string());
        post.files.push(GalleryFile { num, is_video: false, link: Some(url.to_string()) });
    }
}

/// Adds one post for a live-story snap (a file message with `highlight` false) of a Snapchat profile to `posts`.
fn add_snapchat(posts: &mut Vec<GalleryPost>, user: &str, url: Option<&str>, meta: &Value) {
    if meta.get("highlight").and_then(Value::as_bool) != Some(false) {
        return;
    }
    if meta.get("user").and_then(Value::as_str).is_some_and(|o| !o.eq_ignore_ascii_case(user)) {
        return;
    }
    let id = meta.get("id").and_then(Value::as_str).filter(|s| !s.is_empty());
    let (Some(id), Some(media)) = (id, url.filter(|u| !u.is_empty())) else { return };
    if posts.iter().any(|p| p.id == id) {
        return;
    }
    let video = meta.get("type").and_then(Value::as_str) == Some("video");
    posts.push(GalleryPost {
        id: id.to_string(),
        url: format!("https://www.snapchat.com/@{user}/{id}"),
        posted_at: meta.get("date").and_then(Value::as_str).and_then(date_secs),
        has_video: video,
        photos: if video { Vec::new() } else { vec![media.to_string()] },
        video: video.then(|| media.to_string()),
        num: meta.get("num").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok()).unwrap_or(0),
        ..Default::default()
    });
}

/// The posts of `user` in `gallery-dl --dump-json` or `--resolve-json` output, in listing order without repeats.
pub fn parse_listing(json: &str, user: &str) -> Result<Vec<GalleryPost>, String> {
    if json.trim().is_empty() {
        return Ok(Vec::new());
    }
    let root: Value = serde_json::from_str(json.trim()).map_err(|e| format!("could not read gallery-dl's output: {e}"))?;
    let items = root.as_array().ok_or("gallery-dl's output was not a list")?;
    let mut posts: Vec<GalleryPost> = Vec::new();
    let mut unsupported: Option<String> = None;
    for item in items {
        let Some(parts) = item.as_array() else { continue };
        let kind = parts.first().and_then(Value::as_i64);
        let (url, meta) = match kind {
            Some(2) => (None, parts.get(1)),
            Some(3) => (parts.get(1).and_then(Value::as_str), parts.get(2)),
            _ => continue,
        };
        let Some(meta) = meta else { continue };
        match meta.get("category").and_then(Value::as_str) {
            Some("instagram") => add_instagram(&mut posts, user, url, meta),
            Some("snapchat") if kind == Some(3) => add_snapchat(&mut posts, user, url, meta),
            Some("snapchat") => {}
            Some("twitter") | None => add_tweet(&mut posts, user, url, meta),
            Some(other) => unsupported = Some(other.to_string()),
        }
    }
    for post in &mut posts {
        post.files.sort_by_key(|f| f.num);
    }
    match unsupported {
        Some(category) if posts.is_empty() => Err(format!("listing {category} posts with gallery-dl is not supported")),
        _ => Ok(posts),
    }
}

/// The order key of a post: time and position for numbered snaps, else its numeric id.
fn order_key(p: &GalleryPost) -> (u64, u64) {
    if p.num > 0 { (p.posted_at.unwrap_or(0), u64::from(p.num)) } else { (p.id.parse().unwrap_or(0), 0) }
}

/// The first `MAX_POSTS` posts, oldest first when `oldest_first` else newest first, and how many were left over.
pub fn batch(mut posts: Vec<GalleryPost>, oldest_first: bool) -> (Vec<GalleryPost>, usize) {
    if oldest_first {
        posts.sort_by_key(order_key);
    } else {
        posts.sort_by_key(|p| std::cmp::Reverse(order_key(p)));
    }
    let left = posts.len().saturating_sub(MAX_POSTS);
    posts.truncate(MAX_POSTS);
    (posts, left)
}

/// The id of the newest post.
pub fn latest_id(posts: &[GalleryPost]) -> Option<String> {
    posts.iter().max_by_key(|p| order_key(p)).map(|p| p.id.clone())
}

/// True for a snapchat.com story URL such as `/@user/<snapId>`.
pub fn is_snap_story_url(url: &str) -> bool {
    let Some((host, path)) = url.trim().split_once("://").and_then(|(_, rest)| rest.split_once('/')) else { return false };
    let segs: Vec<&str> = path.split(['?', '#']).next().unwrap_or("").split('/').filter(|s| !s.is_empty()).collect();
    host_is(&host.to_ascii_lowercase(), "snapchat.com") && segs.len() == 2 && segs[0].starts_with('@')
}

/// The `--range` value that picks file `num` of a post or story; `None` when `num` is 0.
pub fn file_range(num: u32) -> Option<String> {
    (num > 0).then(|| format!("{num}-{num}"))
}

/// What a fast check's listing says about the newest post.
#[derive(Debug, Clone, PartialEq)]
pub enum FastResult {
    /// The newest post is the stored one.
    Unchanged,
    /// The newest post differs from the stored one.
    Changed,
    /// The listing holds no post of the account.
    NoPost,
}

/// Compares the newest post of a fast check's `listed` posts with the `stored` id.
pub fn fast_result(listed: &[GalleryPost], stored: &str) -> FastResult {
    match latest_id(listed) {
        None => FastResult::NoPost,
        Some(id) if id == stored => FastResult::Unchanged,
        Some(_) => FastResult::Changed,
    }
}

/// The warning gallery-dl prints when an extractor folder could not be loaded, if any.
pub fn module_warning(stderr: &str) -> Option<String> {
    let line = stderr.lines().map(str::trim).find(|l| l.contains("Unable to load modules"))?;
    let msg = line.split_once("[warning]").map_or(line, |(_, rest)| rest).trim();
    Some(msg.chars().take(220).collect())
}

/// The most useful error line of gallery-dl's output, if it printed one.
pub fn error_line(stderr: &str) -> Option<String> {
    let line = stderr.lines().map(str::trim).rev().find(|l| l.contains("[error]"))?;
    let msg = line.split_once("[error]").map_or(line, |(_, rest)| rest).trim();
    (!msg.is_empty()).then(|| msg.chars().take(220).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LISTING: &str = r#"[
      [2, {"author": {"name": "SmeepsX"}, "content": "treat me like a princess", "date": "2026-11-20 20:01:35", "tweet_id": 2123869382409388331}],
      [3, "https://pbs.twimg.com/media/A?format=jpg&name=orig", {"author": {"name": "smeepsx"}, "content": "treat me like a princess", "date": "2026-11-20 20:01:35", "tweet_id": 2123869382409388331, "type": "photo"}],
      [3, "https://pbs.twimg.com/media/B?format=jpg&name=orig", {"author": {"name": "smeepsx"}, "content": "treat me like a princess", "date": "2026-11-20 20:01:35", "tweet_id": 2123869382409388331, "type": "photo"}],
      [2, {"author": {"name": "smeepsx"}, "content": "me and gta6?", "date": "2026-11-20 07:48:50", "tweet_id": 2123684983131045967}],
      [3, "https://video.twimg.com/amplify_video/1/vid/V.mp4?tag=29", {"author": {"name": "smeepsx"}, "content": "me and gta6?", "date": "2026-11-20 07:48:50", "tweet_id": 2123684983131045967, "type": "video"}],
      [3, "https://pbs.twimg.com/media/C?format=jpg&name=orig", {"author": {"name": "someoneelse"}, "content": "not mine", "tweet_id": 5, "type": "photo"}]
    ]"#;

    const INSTAGRAM: &str = r#"[
      [2, {"category": "instagram", "count": 1, "description": "I knowwww", "post_date": "2026-11-25 19:47:22", "post_id": "4038410096173639033", "post_url": "https://www.instagram.com/reel/DgLUJYHx-V5/", "type": "reel", "username": "iceywifey444"}],
      [3, "ytdl:https://www.instagram.com/reel/DgLUJYHx-V5/1.mp4", {"category": "instagram", "count": 1, "description": "I knowwww", "display_url": "https://cdn.example/reel.jpg", "num": 1, "post_date": "2026-11-25 19:47:22", "post_id": "4038410096173639033", "post_url": "https://www.instagram.com/reel/DgLUJYHx-V5/", "type": "reel", "username": "iceywifey444", "video_url": "https://cdn.example/reel.mp4"}],
      [2, {"category": "instagram", "count": 4, "description": "Barbie \n\n#fyp", "post_date": "2026-11-22 21:36:10", "post_id": "4036290719198961422", "post_url": "https://www.instagram.com/p/DgDyQYgD18O/", "type": "post", "username": "iceywifey444"}],
      [3, "https://cdn.example/a.jpg", {"category": "instagram", "count": 4, "description": "Barbie \n\n#fyp", "display_url": "https://cdn.example/a.jpg", "num": 1, "post_date": "2026-11-22 21:36:10", "post_id": "4036290719198961422", "post_url": "https://www.instagram.com/p/DgDyQYgD18O/", "type": "post", "username": "iceywifey444", "video_url": null}],
      [3, "https://cdn.example/b.jpg", {"category": "instagram", "count": 4, "description": "Barbie \n\n#fyp", "display_url": "https://cdn.example/b.jpg", "num": 2, "post_date": "2026-11-22 21:36:10", "post_id": "4036290719198961422", "post_url": "https://www.instagram.com/p/DgDyQYgD18O/", "type": "post", "username": "iceywifey444", "video_url": null}],
      [3, "https://cdn.example/c.jpg", {"category": "instagram", "post_id": "9", "post_url": "https://www.instagram.com/p/other/", "username": "someoneelse", "video_url": null}]
    ]"#;

    #[test]
    fn listing_gives_photo_and_video_posts_of_the_user() {
        let posts = parse_listing(LISTING, "smeepsx").unwrap();
        assert_eq!(posts.len(), 2);
        let photo = &posts[0];
        assert_eq!((photo.id.as_str(), photo.has_video, photo.posted_at), ("2123869382409388331", false, Some(1795204895)));
        assert_eq!(photo.photos, ["https://pbs.twimg.com/media/A?format=jpg&name=orig", "https://pbs.twimg.com/media/B?format=jpg&name=orig"]);
        assert_eq!(photo.text, "treat me like a princess");
        assert_eq!(photo.url, "https://x.com/smeepsx/status/2123869382409388331");
        let video = &posts[1];
        assert_eq!((video.id.as_str(), video.has_video, video.photos.is_empty()), ("2123684983131045967", true, true));
    }

    #[test]
    fn instagram_listing_gives_reels_and_carousels_of_the_user() {
        let posts = parse_listing(INSTAGRAM, "ICEYWIFEY444").unwrap();
        assert_eq!(posts.len(), 2);
        let reel = &posts[0];
        assert_eq!((reel.id.as_str(), reel.has_video, reel.photos.is_empty()), ("4038410096173639033", true, true));
        assert_eq!((reel.url.as_str(), reel.posted_at), ("https://www.instagram.com/reel/DgLUJYHx-V5/", Some(1795636042)));
        assert_eq!((reel.card_title().as_str(), reel.thumb_url().as_deref()), ("I knowwww", Some("https://cdn.example/reel.jpg")));
        let carousel = &posts[1];
        assert_eq!((carousel.has_video, carousel.photos.len(), carousel.card_title().as_str()), (false, 2, "Barbie"));
        assert_eq!(carousel.posted_at, Some(1795383370));
        assert!(carousel.has_media() && reel.has_media());
    }

    #[test]
    fn titles_fall_back_to_the_kind_of_post() {
        let video = GalleryPost { has_video: true, ..Default::default() };
        assert_eq!(video.card_title(), "Video post");
        assert_eq!(GalleryPost::default().card_title(), "Photo post");
        assert!(!GalleryPost::default().has_media());
        let photo = GalleryPost { photos: vec!["https://pbs.twimg.com/media/A?format=jpg&name=orig".into()], ..Default::default() };
        assert_eq!(photo.thumb_url().as_deref(), Some("https://pbs.twimg.com/media/A?format=jpg&name=small"));
    }

    #[test]
    fn unknown_sites_are_reported_not_guessed() {
        let json = r#"[[2, {"category": "pixiv", "id": 1}]]"#;
        assert_eq!(parse_listing(json, "a"), Err("listing pixiv posts with gallery-dl is not supported".to_string()));
    }

    #[test]
    fn empty_or_broken_output_is_handled() {
        assert_eq!(parse_listing("  \n", "a"), Ok(Vec::new()));
        assert_eq!(parse_listing("[]", "a"), Ok(Vec::new()));
        assert!(parse_listing("not json", "a").is_err());
        assert!(parse_listing(r#"{"a":1}"#, "a").is_err());
    }

    #[test]
    fn batch_sorts_by_id_caps_and_counts_the_rest() {
        let posts: Vec<GalleryPost> = (1..=12).map(|n| GalleryPost { id: n.to_string(), ..Default::default() }).collect();
        let (top, left) = batch(posts.clone(), false);
        assert_eq!((top.len(), top[0].id.as_str(), top[11].id.as_str(), left), (MAX_POSTS, "12", "1", 0));
        let more: Vec<GalleryPost> = (1..=14).map(|n| GalleryPost { id: n.to_string(), ..Default::default() }).collect();
        let (first, left) = batch(more, true);
        assert_eq!((first.len(), first[0].id.as_str(), first[11].id.as_str(), left), (MAX_POSTS, "1", "12", 2));
        assert_eq!(batch(Vec::new(), true), (Vec::new(), 0));
    }

    #[test]
    fn sources_follow_the_site() {
        assert_eq!(source_of("https://x.com/Ash"), Some(Source::Twitter("Ash".into())));
        assert_eq!(source_of("https://www.instagram.com/ash.b_1/"), Some(Source::Instagram("ash.b_1".into())));
        assert_eq!(source_of("https://www.instagram.com/ash/posts/"), Some(Source::Instagram("ash".into())));
        assert_eq!(source_of("https://www.instagram.com/reel/abc/"), None);
        assert_eq!(source_of("https://www.instagram.com/ash/reels/"), None);
        assert_eq!(source_of("https://www.tiktok.com/@ash"), None);
    }

    #[test]
    fn profile_urls_drop_the_trailing_slash_and_posts_tab() {
        assert_eq!(profile_url("https://www.instagram.com/a"), "https://www.instagram.com/a");
        assert_eq!(profile_url("https://www.instagram.com/a/"), "https://www.instagram.com/a");
        assert_eq!(profile_url("https://www.instagram.com/a/posts/"), "https://www.instagram.com/a");
        assert_eq!(profile_url("https://www.instagram.com/a/Posts"), "https://www.instagram.com/a");
        assert_eq!(profile_url("https://x.com/a/"), "https://x.com/a");
        assert_eq!(profile_url("https://x.com/a"), "https://x.com/a");
        assert_eq!(profile_url("https://example.com/a/"), "https://example.com/a/");
    }

    #[test]
    fn fast_result_compares_the_newest_id() {
        let post = |id: &str| GalleryPost { id: id.into(), ..Default::default() };
        let listed = [post("9"), post("12"), post("10")];
        assert_eq!(latest_id(&listed).as_deref(), Some("12"));
        assert_eq!(fast_result(&listed, "12"), FastResult::Unchanged);
        assert_eq!(fast_result(&listed, "9"), FastResult::Changed);
        assert_eq!(fast_result(&[], "9"), FastResult::NoPost);
    }

    #[test]
    fn resolved_listing_of_posts_and_reels_has_no_repeats() {
        let meta = |id: &str, sub: &str| format!(r#"{{"category": "instagram", "subcategory": "{sub}", "post_id": "{id}", "post_url": "https://www.instagram.com/p/{id}/", "username": "ash", "post_date": "2026-11-27 10:00:00"}}"#);
        let json = format!(
            r#"[[2, {a}], [3, "https://cdn.example/a.jpg", {a}], [2, {b}], [3, "ytdl:https://www.instagram.com/reel/b/1.mp4", {b}], [2, {b2}], [3, "ytdl:https://www.instagram.com/reel/b/1.mp4", {b2}]]"#,
            a = meta("1", "posts"),
            b = meta("2", "posts"),
            b2 = meta("2", "reels"),
        );
        let posts = parse_listing(&json, "ash").unwrap();
        assert_eq!(posts.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["1", "2"]);
        assert!(posts[1].has_video && !posts[0].has_video);
    }

    const SNAPCHAT: &str = r#"[
      [2, {"category": "snapchat", "subcategory": "user", "user": "Charli", "activeStory": {"lastSnapId": "S3", "postedAtMs": 1796103170000, "snapCount": 3}}],
      [3, "https://cdn.example/avatar", {"category": "snapchat", "type": "avatar", "num": 0, "id": "charli", "user": "Charli"}],
      [3, "https://cdn.example/v1", {"category": "snapchat", "type": "video", "highlight": false, "num": 1, "id": "S1", "date": "2026-12-01 05:32:50", "user": "Charli"}],
      [3, "https://cdn.example/i2", {"category": "snapchat", "type": "image", "highlight": false, "num": 2, "id": "S2", "date": "2026-12-01 05:32:50", "user": "Charli"}],
      [3, "https://cdn.example/i3", {"category": "snapchat", "type": "image", "highlight": false, "num": 3, "id": "S3", "date": "2026-12-01 05:32:50", "user": "Charli"}],
      [3, "https://cdn.example/i3", {"category": "snapchat", "type": "image", "highlight": false, "num": 4, "id": "S3", "date": "2026-12-01 05:32:50", "user": "Charli"}],
      [3, "https://cdn.example/h1", {"category": "snapchat", "type": "image", "highlight": true, "num": 1, "id": "H1", "date": "2026-11-20 10:00:00", "user": "Charli"}],
      [3, "https://cdn.example/sp", {"category": "snapchat", "type": "video", "num": 1, "id": "SP1", "user": "Charli"}],
      [3, "https://cdn.example/nourl", {"category": "snapchat", "type": "image", "highlight": false, "num": 5, "id": "", "user": "Charli"}]
    ]"#;

    #[test]
    fn snapchat_listing_gives_one_post_per_story_snap() {
        let posts = parse_listing(SNAPCHAT, "charli").unwrap();
        assert_eq!(posts.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["S1", "S2", "S3"]);
        let video = &posts[0];
        assert_eq!((video.has_video, video.photos.is_empty(), video.video.as_deref(), video.num), (true, true, Some("https://cdn.example/v1"), 1));
        assert_eq!((video.url.as_str(), video.posted_at, video.thumb.as_deref()), ("https://www.snapchat.com/@charli/S1", Some(1796103170), None));
        let photo = &posts[1];
        assert_eq!((photo.has_video, photo.video.as_deref(), photo.num), (false, None, 2));
        assert_eq!(photo.photos, ["https://cdn.example/i2"]);
        assert!(photo.has_media() && video.has_media());
        assert_eq!(posts[2].thumb_url().as_deref(), Some("https://cdn.example/i3"));
    }

    #[test]
    fn snapchat_posts_sort_by_time_then_position() {
        let posts = parse_listing(SNAPCHAT, "charli").unwrap();
        assert_eq!(latest_id(&posts).as_deref(), Some("S3"));
        let ids = |(posts, _): (Vec<GalleryPost>, usize)| posts.into_iter().map(|p| p.id).collect::<Vec<_>>();
        assert_eq!(ids(batch(posts.clone(), false)), ["S3", "S2", "S1"]);
        assert_eq!(ids(batch(posts, true)), ["S1", "S2", "S3"]);
    }

    #[test]
    fn snapchat_without_a_story_or_of_another_user_lists_nothing() {
        let none = r#"[[2, {"category": "snapchat", "user": "charli", "activeStory": null}]]"#;
        assert_eq!(parse_listing(none, "charli"), Ok(Vec::new()));
        assert_eq!(parse_listing(SNAPCHAT, "someoneelse"), Ok(Vec::new()));
    }

    #[test]
    fn module_warning_names_the_folder_that_failed() {
        let stderr = "[gallery-dl][debug] Version 1.32.20\n[gallery-dl][warning] Unable to load modules from C:\\x\\gallery-dl-custom (FileNotFoundError: gone)\n";
        assert_eq!(module_warning(stderr).as_deref(), Some("Unable to load modules from C:\\x\\gallery-dl-custom (FileNotFoundError: gone)"));
        assert_eq!(module_warning("[gallery-dl][debug] fine"), None);
    }

    #[test]
    fn snapchat_sources_and_story_urls() {
        assert_eq!(source_of("https://www.snapchat.com/@carlyjoy.b"), Some(Source::Snapchat("carlyjoy.b".into())));
        assert_eq!(source_of("https://snapchat.com/add/ash_1/"), Some(Source::Snapchat("ash_1".into())));
        assert_eq!(source_of("https://www.snapchat.com/@ash/spotlights"), None);
        assert_eq!(source_of("https://www.snapchat.com/@ash/UfYwcr_mR-2uim8SHP7RgAAAgZ3FuemxrZmp1"), None);
        assert_eq!(source_of("https://www.snapchat.com/spotlight/abc"), None);
        assert_eq!(profile_url("https://www.snapchat.com/@ash/"), "https://www.snapchat.com/@ash");
        assert!(is_snap_story_url("https://www.snapchat.com/@ash/UfYwcr_mR-2uim8SHP7RgAAAgZ3Fuemxrw"));
        assert!(!is_snap_story_url("https://www.snapchat.com/@ash") && !is_snap_story_url("https://www.instagram.com/@a/b"));
        assert_eq!(file_range(3).as_deref(), Some("3-3"));
        assert_eq!(file_range(0), None);
    }

    #[test]
    fn instagram_files_keep_their_order_kind_and_direct_links() {
        let posts = parse_listing(INSTAGRAM, "iceywifey444").unwrap();
        let reel = &posts[0];
        assert_eq!(reel.files, [GalleryFile { num: 1, is_video: true, link: Some("https://cdn.example/reel.mp4".into()) }]);
        let carousel = &posts[1];
        let links: Vec<(u32, bool, Option<&str>)> = carousel.files.iter().map(|f| (f.num, f.is_video, f.link.as_deref())).collect();
        assert_eq!(links, [(1, false, Some("https://cdn.example/a.jpg")), (2, false, Some("https://cdn.example/b.jpg"))]);
        assert_eq!(carousel.file_title(&carousel.files[1], 2), "Barbie (2/2)");
        let ids: Vec<String> = carousel.links().into_iter().map(|(id, _)| id).collect();
        assert_eq!(ids, ["4036290719198961422", "4036290719198961422_2"]);
    }

    #[test]
    fn x_files_keep_photo_and_video_links() {
        let posts = parse_listing(LISTING, "smeepsx").unwrap();
        assert_eq!(posts[0].files.iter().map(|f| f.num).collect::<Vec<_>>(), [1, 2]);
        assert!(posts[0].files.iter().all(|f| !f.is_video && f.link.is_some()));
        assert_eq!(posts[1].files, [GalleryFile { num: 1, is_video: true, link: Some("https://video.twimg.com/amplify_video/1/vid/V.mp4?tag=29".into()) }]);
        let titled = GalleryPost { files: vec![GalleryFile { num: 1, is_video: true, link: None }], ..Default::default() };
        assert_eq!(titled.file_title(&titled.files[0], 1), "Video post");
    }

    #[test]
    fn error_line_takes_the_last_error() {
        let stderr = "[cookies][info] Extracted 5 cookies\n[twitter][error] AuthorizationError: nope\n[twitter][error] NotFoundError: gone\n";
        assert_eq!(error_line(stderr).as_deref(), Some("NotFoundError: gone"));
        assert_eq!(error_line("[twitter][info] fine"), None);
    }
}
