use super::*;

#[test]
fn tiktok_video_urls_give_their_owner() {
    let owner = tiktok_video_owner("https://www.tiktok.com/@ash/video/77?lang=en");
    assert_eq!(owner, Some(("ash".into(), "https://www.tiktok.com/@ash".into())));
    assert_eq!(tiktok_video_owner("https://www.tiktok.com/@ash"), None);
    assert_eq!(tiktok_video_owner("https://example.com/@ash/video/1"), None);
}

#[test]
fn checker_user_agent_is_read_from_the_arguments() {
    let site = PostSite::from_preset(Preset::Tiktok);
    assert!(checker_user_agent(&site).is_some_and(|ua| ua.starts_with("Mozilla/5.0")));
    assert_eq!(checker_user_agent(&PostSite::from_preset(Preset::Blank)), None);
}

#[test]
fn channel_id_is_read_from_a_json_line() {
    assert_eq!(channel_id_of(r#"{"id":"1","channel_id":"MS4w"}"#), Some("MS4w".into()));
    assert_eq!(channel_id_of(r#"{"id":"1"}"#), None);
}

#[test]
fn entry_reads_core_fields() {
    let l = r#"{"id":"123","webpage_url":"https://tiktok.com/@a/video/123","title":"hi\nthere","timestamp":1700000000.0,"duration":12.4}"#;
    let e = parse_entry(l).unwrap();
    assert_eq!((e.id.as_str(), e.title.as_str()), ("123", "hi"));
    assert_eq!((e.posted_at, e.duration), (Some(1700000000), Some(12)));
    assert!(parse_entry("not json").is_none());
    assert!(parse_entry(r#"{"id":"1"}"#).is_none());
}

#[test]
fn entry_is_found_after_traffic_text_on_the_same_line() {
    let json = r#"{"id":"abc","url":"https://www.youtube.com/watch?v=abc","title":"t","duration":334}"#;
    let glued = format!("header: Permissions-Policy: ch-ua-arch=*{json}");
    let e = parse_entry(&glued).unwrap();
    assert_eq!((e.id.as_str(), e.title.as_str(), e.duration), ("abc", "t", Some(334)));
    assert_eq!(parse_entry(&format!("{json} trailing text")).unwrap().id, "abc");
    assert!(parse_entry(r#"header: Report-To: {"group":"youtube_main","endpoints":[{"url":"https://x.test"}]}"#).is_none());
}

#[test]
fn channel_id_is_found_after_traffic_text_on_the_same_line() {
    assert_eq!(channel_id_of(r#"header: X: y{"id":"1","channel_id":"MS4w"}"#), Some("MS4w".into()));
}

#[test]
fn meta_line_gives_time_and_duration() {
    let t = "C:\\a.mp4\n{\"timestamp\": 1700000000, \"upload_date\": \"20231114\", \"duration\": 20.6}\n";
    assert_eq!(parse_meta(t), (Some(1700000000), Some(21)));
    assert_eq!(parse_meta("{\"timestamp\": null, \"upload_date\": \"20240101\", \"duration\": null}"), (Some(1704067200), None));
    assert_eq!(parse_meta("a.mp4"), (None, None));
}

#[test]
fn upload_date_parses() {
    assert_eq!(date_to_secs("20240101"), Some(1704067200));
    assert_eq!(date_to_secs("2024"), None);
}

fn tiktok() -> PostSite {
    PostSite::from_preset(Preset::Tiktok)
}

#[test]
fn accounts_from_names_and_urls() {
    let mut site = tiktok();
    let a = site.account_from_input(" @Emiru ").unwrap();
    assert_eq!((a.name.as_str(), a.url.as_str()), ("emiru", "https://www.tiktok.com/@emiru"));
    site.accounts.push(a);
    assert!(site.account_from_input("emiru").is_none());
    assert!(site.account_from_input("two words").is_none());
    let b = site.account_from_input("https://www.tiktok.com/@ash/?lang=en").unwrap();
    assert_eq!(b.name, "ash");
}

#[test]
fn blank_site_needs_a_url_for_accounts() {
    let site = PostSite::from_preset(Preset::Blank);
    assert!(site.account_from_input("someone").is_none());
    assert!(site.account_from_input("https://example.com/u/someone").is_some());
}

#[test]
fn site_names_are_unique() {
    let mut cfg = PostsConfig::default();
    assert!(cfg.add_site(tiktok()).is_some());
    assert!(cfg.add_site(tiktok()).is_none());
}

#[test]
fn templates_default_cleanup_days() {
    assert_eq!(tiktok().auto_delete_days, Some(30));
    assert_eq!(PostSite::from_preset(Preset::YoutubeShorts).auto_delete_days, Some(30));
    assert_eq!(PostSite::from_preset(Preset::YoutubeVideos).auto_delete_days, Some(30));
    assert_eq!(PostSite::from_preset(Preset::TwitterX).auto_delete_days, Some(30));
    assert_eq!(PostSite::from_preset(Preset::Blank).auto_delete_days, Some(30));
    assert_eq!(tiktok().interval_for(CheckPriority::Normal), 900);
}

#[test]
fn commands_fill_placeholders() {
    let mut site = tiktok();
    let dl = download_cmd(&site, "https://x/v/1", "C:\\out dir", Path::new("s%1.txt"), None);
    assert!(dl.contains(&"C:\\out dir".to_string()) && dl.contains(&"https://x/v/1".to_string()));
    let tail = [
        "--print-to-file", "after_move:filepath", "s%%1.txt",
        "--print-to-file", "after_move:%(.{timestamp,upload_date,duration})j", "s%%1.txt",
    ];
    assert_eq!(&dl[dl.len() - 6..], tail);
    assert!(site.user_agent().unwrap().starts_with("Mozilla/5.0"));
    site.checker_args = "--dump-json".into();
    assert_eq!(checker_cmd(&site, "u"), vec!["--dump-json", "u"]);
    assert_eq!(site.user_agent(), None);
}

#[test]
fn the_tiktok_checker_lists_one_feed_with_the_plugin_and_the_device_id() {
    let site = tiktok();
    let mut acct = site.account_from_input("emiru").unwrap();
    acct.channel_id = Some(format!("MS4wLjABAAAA{}", "a".repeat(64)));
    let args = account_checker_cmd(&site, &acct);
    assert_eq!(args.last().unwrap(), &format!("jjtiktokfeed:MS4wLjABAAAA{}", "a".repeat(64)));
    assert!(args.windows(2).any(|w| w[0] == "--extractor-args" && w[1] == format!("tiktok:device_id={}", site.device_id)));
    let dir = args.iter().position(|a| a == "--plugin-dirs").map(|i| args[i + 1].clone()).unwrap();
    assert!(dir.ends_with("/yt-dlp-custom") && !dir.contains('{'));
    assert!(!args.iter().any(|a| a.contains("tiktok.com")), "the profile URL must not be appended: {args:?}");
}

#[test]
fn an_account_without_an_id_is_listed_by_username() {
    let site = tiktok();
    let acct = site.account_from_input("emiru").unwrap();
    assert!(acct.channel_id.is_none());
    assert_eq!(account_checker_cmd(&site, &acct).last().unwrap(), "jjtiktokfeed:@emiru");
}

#[test]
fn tiktok_downloads_share_the_device_id() {
    let site = tiktok();
    let dl = download_cmd(&site, "https://x/v/1", "d", Path::new("s.txt"), None);
    assert!(dl.windows(2).any(|w| w[0] == "--extractor-args" && w[1] == format!("tiktok:device_id={}", site.device_id)));
}

#[test]
fn a_secuid_template_does_not_get_the_url_appended() {
    let w = Wild { url: "U", sec_uid: "S", ..Default::default() };
    assert_eq!(expand_tokens(tokenize("--a feed:{secUid}"), &w), vec!["--a", "feed:S"]);
    assert_eq!(expand_tokens(tokenize("--a"), &w), vec!["--a", "U"]);
}

#[test]
fn a_missing_plugin_is_recognised_in_yt_dlp_errors() {
    assert!(plugin_missing("ERROR: Unable to handle request: Unsupported url scheme: \"jjtiktokfeed\" (requests, urllib)"));
    assert!(plugin_missing("ValueError: Invalid plugin directory: yt-dlp-custom"));
    assert!(plugin_missing("ERROR: Unsupported URL: jjtiktokfeed:@a"));
    assert!(!plugin_missing("ERROR: Unable to extract secondary user ID"));
}

#[test]
fn device_ids_are_generated_in_range_and_checked() {
    let id: u64 = new_device_id().parse().unwrap();
    assert!((7_250_000_000_000_000_000..7_325_099_899_999_994_577).contains(&id));
    assert!(device_id_ok("7300000000000000123") && device_id_ok(" 123 "));
    assert!(!device_id_ok("") && !device_id_ok("  ") && !device_id_ok("12a3") && !device_id_ok("-5"));
}

#[test]
fn a_saved_site_without_a_device_id_gets_one_and_keeps_its_own() {
    let json = serde_json::to_value(PostSite::from_preset(Preset::Tiktok)).unwrap();
    let mut without = json.clone();
    without.as_object_mut().unwrap().remove("device_id");
    let made: PostSite = serde_json::from_value(without).unwrap();
    assert!(device_id_ok(&made.device_id));
    let mut own = json;
    own["device_id"] = "7300000000000000123".into();
    let kept: PostSite = serde_json::from_value(own).unwrap();
    assert_eq!(kept.device_id, "7300000000000000123");
}

#[test]
fn twitch_vods_preset_is_manual_and_streams() {
    let site = PostSite::from_preset(Preset::TwitchVods);
    assert!(!site.auto_download && !site.backfill && site.open_m3u8 && site.auto_delete_days.is_none());
    assert!(!tiktok().open_m3u8 && !PostSite::from_preset(Preset::Blank).open_m3u8);
    let a = site.account_from_input("Emiru").unwrap();
    assert_eq!(a.url, "https://www.twitch.tv/emiru/videos?filter=archives");
    let b = site.account_from_input("https://www.twitch.tv/ash/videos?filter=archives").unwrap();
    assert_eq!(b.name, "ash");
}

#[test]
fn named_presets_are_every_preset_but_blank() {
    let names: Vec<&str> = Preset::NAMED.into_iter().map(Preset::label).collect();
    assert_eq!(names, ["TikTok", "Youtube Shorts", "Youtube Videos", "Twitch Vods", "Twitter/X", "Instagram Posts", "Snapchat"]);
    assert!(!Preset::NAMED.contains(&Preset::Blank));
}

#[test]
fn auto_download_limits_default_except_youtube_videos_size_which_becomes_an_argument() {
    for preset in Preset::NAMED.into_iter().chain([Preset::Blank]) {
        let site = PostSite::from_preset(preset);
        let limit_mb = if preset == Preset::YoutubeVideos { 1000 } else { 30 };
        assert_eq!((site.auto_download_limit_mb, site.auto_download_secs), (Some(limit_mb), Some(120)));
    }
    let dl = download_cmd(&tiktok(), "u", "d", Path::new("s.txt"), Some(15));
    assert!(dl.windows(2).any(|w| w == ["--max-filesize", "15M"]));
}

#[test]
fn path_lines_are_newest_first_and_skip_blanks() {
    let got: Vec<PathBuf> = path_lines("a.mp4\r\n\n b.mp4 \n").collect();
    assert_eq!(got, [PathBuf::from("b.mp4"), PathBuf::from("a.mp4")]);
}

#[test]
fn twitter_x_downloads_are_named_by_post_id() {
    let site = PostSite::from_preset(Preset::TwitterX);
    assert!(site.download_args.contains("%(display_id)s"));
    assert!(!site.download_args.contains("--print"));
}

#[test]
fn tiktok_preset_enables_the_photos_scraper() {
    assert!(PostSite::from_preset(Preset::Tiktok).use_tiktok_photos);
    assert!(!PostSite::from_preset(Preset::TwitterX).use_tiktok_photos);
    assert!(!PostSite::default().use_tiktok_photos);
}

fn tikwm_post(account: &str) -> Post {
    Post { id: "77".into(), account: account.into(), url: "https://www.tiktok.com/@a/video/77".into(), ..Default::default() }
}

fn tikwm_site(on: bool, account: Option<bool>) -> PostSite {
    let acct = Account { name: "a".into(), url: "https://www.tiktok.com/@a".into(), enabled: true, baselined: true, log_stdout: false, log_stderr: false, channel_id: None, latest_id: None, priority: CheckPriority::Normal, tikwm: account };
    PostSite { use_tikwm: on, accounts: vec![acct], ..Default::default() }
}

#[test]
fn tikwm_is_off_by_default_and_follows_the_site() {
    assert!(!PostSite::default().use_tikwm && !PostSite::default().tikwm_fallback);
    assert!(!PostSite::from_preset(Preset::Tiktok).use_tikwm);
    assert!(tikwm_site(true, None).resolves_with_tikwm(&tikwm_post("a")));
    assert!(!tikwm_site(false, None).resolves_with_tikwm(&tikwm_post("a")));
}

#[test]
fn an_accounts_tikwm_choice_overrides_the_site() {
    assert!(!tikwm_site(true, Some(false)).resolves_with_tikwm(&tikwm_post("a")));
    assert!(tikwm_site(false, Some(true)).resolves_with_tikwm(&tikwm_post("a")));
    assert!(tikwm_site(true, None).resolves_with_tikwm(&tikwm_post("other")));
}

#[test]
fn a_one_off_request_overrides_the_site_and_the_account() {
    let mut post = tikwm_post("a");
    post.hq_want = true;
    assert!(tikwm_site(false, Some(false)).resolves_with_tikwm(&post));
}

#[test]
fn tikwm_only_resolves_tiktok_videos() {
    let mut photo = tikwm_post("a");
    photo.photo = true;
    photo.hq_want = true;
    assert!(!tikwm_site(true, Some(true)).resolves_with_tikwm(&photo));
    let mut other = tikwm_post("a");
    other.url = "https://www.instagram.com/p/77/".into();
    assert!(!tikwm_site(true, Some(true)).resolves_with_tikwm(&other));
}

#[test]
fn a_site_saved_before_tikwm_loads_with_its_defaults() {
    let site: PostSite = serde_json::from_str(r#"{"id": 3, "name": "TikTok"}"#).unwrap();
    assert!(!site.use_tikwm && !site.tikwm_fallback);
    assert_eq!(site.tikwm_check_times(), vec![10, 60]);
    let acct: Account = serde_json::from_str(r#"{"name": "a", "url": "u", "enabled": true, "baselined": true}"#).unwrap();
    assert_eq!(acct.tikwm, None);
    let post: Post = serde_json::from_str(r#"{"id": "1"}"#).unwrap();
    assert!(!post.hq && !post.hq_want);
}

#[test]
fn removed_tikwm_gap_and_relisted_fields_load_from_old_json() {
    let site: PostSite = serde_json::from_str(r#"{"id": 3, "name": "TikTok", "tikwm_gap_secs": 3}"#).unwrap();
    assert_eq!(site.name, "TikTok");
    let post: Post = serde_json::from_str(r#"{"id": "1", "relisted": true}"#).unwrap();
    assert_eq!(post.id, "1");
}

#[test]
fn photo_ids_and_titles_number_the_photos() {
    assert_eq!(photo_id("77", 1), "77");
    assert_eq!(photo_id("77", 3), "77_3");
    assert_eq!(photo_title("hi", 2, 4), "hi (2/4)");
    assert_eq!(photo_title("", 2, 4), "(2/4)");
    assert_eq!(photo_title("hi", 1, 1), "hi");
}

#[test]
fn twitter_x_preset_uses_gallery_dl_and_the_default_intervals() {
    let site = PostSite::from_preset(Preset::TwitterX);
    assert_eq!(site.post_lister, PostLister::GalleryDl);
    assert_eq!((site.photo_downloader, site.video_downloader), (PhotoDownloader::Direct, VideoDownloader::Direct));
    assert!(site.gallery_dl_args.contains("--post-range 1-3"));
    assert_eq!(site.check_every, CheckEvery::default());
    assert_eq!(site.gallery_dl_args, TWITTER_X_GALLERY_DL_ARGS);
    assert!(site.gallery_dl_args.ends_with("{url}/tweets"));
    assert!(site.checker_args.contains("--cookies-from-browser firefox"));
    assert!(site.download_args.contains("--cookies-from-browser firefox"));
    assert_eq!(PostSite::default().post_lister, PostLister::Off);
}

#[test]
fn post_lister_choices_are_labelled() {
    let labels: Vec<String> = PostLister::ALL.iter().map(PostLister::to_string).collect();
    assert_eq!(labels, ["yt-dlp", "Basic HTML scraper (X only)", "gallery-dl"]);
}

#[test]
fn gallery_dl_defaults_and_command() {
    let mut site = PostSite::default();
    assert_eq!(site.gallery_dl_exe_or_default(), DEFAULT_GALLERY_DL_EXE);
    assert_eq!(site.gallery_dl_args_or_default(), DEFAULT_GALLERY_DL_ARGS);
    let args = gallery_cmd(&site, "https://x.com/a");
    assert_eq!(args.last().map(String::as_str), Some("https://x.com/a"));
    assert_eq!(gallery_cmd(&site, "https://x.com/a/").last(), args.last());
    assert!(args.contains(&"--post-range".to_string()) && args.contains(&"1-5".to_string()));
    assert!(args.contains(&"--dump-json".to_string()));
    let insta = gallery_cmd(&site, "https://www.instagram.com/a/");
    assert_eq!(insta.last().map(String::as_str), Some("https://www.instagram.com/a"));
    site.gallery_dl_args = "--dump-json {url}/tweets --post-range 1-5".into();
    assert_eq!(gallery_cmd(&site, "https://x.com/a/"), ["--dump-json", "https://x.com/a/tweets", "--post-range", "1-5"]);
    site.gallery_dl_args = "--dump-json --post-range 1-5".into();
    assert_eq!(gallery_cmd(&site, "https://x.com/a"), ["--dump-json", "--post-range", "1-5"]);
}

#[test]
fn twitter_x_preset_lists_the_tweets_tab() {
    let site = PostSite::from_preset(Preset::TwitterX);
    let args = gallery_cmd(&site, "https://x.com/a/");
    assert_eq!(args.last().map(String::as_str), Some("https://x.com/a/tweets"));
    assert_eq!(args.iter().filter(|a| a.contains("x.com")).count(), 1);
}

#[test]
fn instagram_preset_lists_posts_from_the_profile_url() {
    let site = PostSite::from_preset(Preset::Instagram);
    let args = gallery_cmd(&site, "https://www.instagram.com/a/posts/");
    assert_eq!(args.last().map(String::as_str), Some("https://www.instagram.com/a"));
    assert_eq!(args.iter().filter(|a| a.contains("instagram.com")).count(), 1);
    for flag in ["--resolve-json", "include=posts", "pinned=false", "1-12"] {
        assert!(args.iter().any(|a| a == flag), "missing {flag}");
    }
}

#[test]
fn fast_check_command_needs_the_toggle_and_arguments() {
    let mut site = PostSite::from_preset(Preset::Instagram);
    assert_eq!(gallery_fast_cmd(&site, "https://www.instagram.com/a/"), None);
    site.gallery_dl_fast = true;
    let fast = gallery_fast_cmd(&site, "https://www.instagram.com/a/").unwrap();
    assert_eq!(fast.last().map(String::as_str), Some("https://www.instagram.com/a"));
    assert!(fast.iter().any(|a| a == "1-1") && !fast.iter().any(|a| a == "1-5"));
    assert_eq!(gallery_fast_cmd(&PostSite::from_preset(Preset::TwitterX), "https://x.com/a"), None);
    site.gallery_dl_fast_args = "  ".into();
    assert_eq!(gallery_fast_cmd(&site, "https://www.instagram.com/a/"), None);
    site.gallery_dl_fast_args = INSTAGRAM_GALLERY_DL_FAST_ARGS.into();
    site.gallery_dl_fast = false;
    assert_eq!(gallery_fast_cmd(&site, "https://www.instagram.com/a/"), None);
    let (x, blank) = (PostSite::from_preset(Preset::TwitterX), PostSite::default());
    assert!(!x.gallery_dl_fast && x.gallery_dl_fast_args.is_empty() && !blank.gallery_dl_fast);
}

#[test]
fn instagram_preset_lists_with_gallery_dl_and_downloads_directly() {
    let site = PostSite::from_preset(Preset::Instagram);
    assert_eq!((site.name.as_str(), site.site_key.as_str()), ("Instagram Posts", "instagram"));
    assert_eq!(site.check_every, CheckEvery { highest: Some(3600), high: Some(21600), normal: Some(43200), low: Some(86400), lowest: Some(172800) });
    assert!(!site.gallery_dl_fast);
    assert_eq!((site.photo_downloader, site.video_downloader), (PhotoDownloader::Direct, VideoDownloader::Direct));
    assert_eq!((site.download_wait_secs, site.download_jitter_secs), (45, 30));
    assert_eq!(site.gallery_dl_download_or_default(), DEFAULT_GALLERY_DL_DOWNLOAD_ARGS);
    assert_eq!(site.account_from_input("@IceyWifey444").unwrap().url, "https://www.instagram.com/iceywifey444/");
    assert_eq!(site.account_from_input("https://www.instagram.com/ash/posts/").unwrap().name, "ash");
}

#[test]
fn snapchat_preset_lists_the_profile_and_downloads_snaps_directly() {
    let site = PostSite::from_preset(Preset::Snapchat);
    assert_eq!((site.name.as_str(), site.site_key.as_str(), site.interval_for(CheckPriority::Normal)), ("Snapchat", "snapchat", 900));
    assert_eq!((site.post_lister, site.photo_downloader, site.video_downloader), (PostLister::GalleryDl, PhotoDownloader::Direct, VideoDownloader::Direct));
    assert!(!site.gallery_dl_fast);
    assert_eq!(site.account_from_input("@Charli").unwrap().url, "https://www.snapchat.com/@charli");
    assert_eq!(site.account_from_input("https://www.snapchat.com/@carlyjoy.b").unwrap().name, "carlyjoy.b");
    let args = gallery_cmd(&site, "https://www.snapchat.com/@charli/");
    assert_eq!(args.last().map(String::as_str), Some("https://www.snapchat.com/@charli"));
    assert!(!args.iter().any(|a| a == "--range" || a == "--post-range"));
    let filter = args.iter().position(|a| a == "--filter").unwrap();
    assert_eq!(args[filter + 1], "highlight is False");
    let sources = args.iter().position(|a| a == "--extractors").unwrap();
    assert!(args[sources + 1].ends_with("/gallery-dl-custom") && !args[sources + 1].contains('{'));
    assert_eq!(PostSite::default().video_downloader, VideoDownloader::YtDlp);
}

#[test]
fn dir_tokens_follow_the_bundled_executables_not_the_configured_paths() {
    let mut site = PostSite::from_preset(Preset::Snapchat);
    let bundled = format!("{}/gallery-dl-custom", crate::engine::exepath::bundled_dir("gallery-dl"));
    assert!(gallery_cmd(&site, "https://www.snapchat.com/@charli").contains(&bundled));
    site.gallery_dl_path = "/opt/gdl/gallery-dl".into();
    assert!(gallery_cmd(&site, "https://www.snapchat.com/@charli").contains(&bundled));
    let mut tiktok = PostSite::from_preset(Preset::Tiktok);
    let acct = tiktok.account_from_input("emiru").unwrap();
    let plugin = format!("{}/yt-dlp-custom", crate::engine::exepath::bundled_dir("yt-dlp"));
    assert!(account_checker_cmd(&tiktok, &acct).contains(&plugin));
    tiktok.exe_path = "/opt/ytdlp/yt-dlp".into();
    assert!(account_checker_cmd(&tiktok, &acct).contains(&plugin));
}

#[test]
fn gallery_dl_download_command_names_files_and_caps_size() {
    let site = PostSite::from_preset(Preset::Instagram);
    let args = gallery_download_cmd(&site, "https://www.instagram.com/p/x/", "out", "a_20261125_1", Some(15));
    assert_eq!(args.iter().filter(|a| a.as_str() == "https://www.instagram.com/p/x/").count(), 1);
    let tail: Vec<&str> = args.iter().rev().take(6).rev().map(String::as_str).collect();
    assert_eq!(tail, ["-D", "out", "-f", "a_20261125_1_{num}.{extension}", "--filesize-max", "15M"]);
    assert!(!gallery_download_cmd(&site, "u", "out", "s", None).contains(&"--filesize-max".to_string()));
}

#[test]
fn old_posts_json_without_the_new_fields_still_loads() {
    let site: PostSite = serde_json::from_str(r#"{"id":3,"name":"Twitter/X","use_x_scraper":true}"#).unwrap();
    assert_eq!((site.post_lister, site.photo_downloader, site.video_downloader), (PostLister::Off, PhotoDownloader::Direct, VideoDownloader::YtDlp));
    assert!(site.site_key.is_empty());
    assert_eq!((site.download_wait_secs, site.download_jitter_secs), (DEFAULT_DOWNLOAD_WAIT_SECS, DEFAULT_DOWNLOAD_JITTER_SECS));
    let post: Post = serde_json::from_str(r#"{"id":"1"}"#).unwrap();
    assert!(post.image_urls.is_empty() && post.video_url.is_none() && post.num == 0);
    let saved = serde_json::to_string(&post).unwrap();
    assert!(!saved.contains("video_url") && !saved.contains("\"num\""));
}

#[test]
fn old_interval_is_ignored_and_accounts_start_at_normal() {
    let site: PostSite = serde_json::from_str(r#"{"id":3,"name":"A","interval_secs":45,"accounts":[{"name":"x","url":"u","enabled":true,"baselined":true}]}"#).unwrap();
    let secs: Vec<u64> = CheckPriority::ALL.iter().map(|p| site.interval_for(*p)).collect();
    assert_eq!(secs, vec![60, 300, 900, 3600, 21600]);
    assert_eq!(site.accounts[0].priority, CheckPriority::Normal);
}

#[test]
fn interval_for_never_goes_below_the_minimum() {
    let mut site = PostSite::default();
    site.check_every.set(CheckPriority::Highest, Some(1));
    assert_eq!(site.interval_for(CheckPriority::Highest), MIN_INTERVAL_SECS);
}

#[test]
fn next_download_wait_stays_within_wait_and_jitter() {
    let site = PostSite { download_wait_secs: 45, download_jitter_secs: 30, ..Default::default() };
    for _ in 0..50 {
        let secs = site.next_download_wait().as_secs();
        assert!((45..=75).contains(&secs));
    }
    let fixed = PostSite { download_wait_secs: 10, download_jitter_secs: 0, ..Default::default() };
    assert_eq!(fixed.next_download_wait().as_secs(), 10);
}

#[test]
fn renamed_helper_field_and_removed_toggles_load_from_old_posts_json() {
    let json = r#"{"id":3,"name":"Twitter/X","x_helper":"GalleryDl","gallery_dl_photos":false}"#;
    let site: PostSite = serde_json::from_str(json).unwrap();
    assert_eq!((site.post_lister, site.photo_downloader), (PostLister::GalleryDl, PhotoDownloader::Direct));
    let saved = serde_json::to_string(&site).unwrap();
    assert!(saved.contains("\"post_lister\":\"GalleryDl\"") && !saved.contains("x_helper"));
}

#[test]
fn twitter_x_preset_builds_profile_urls() {
    let site = PostSite::from_preset(Preset::TwitterX);
    assert_eq!(site.name, "Twitter/X");
    assert_eq!(site.account_from_input("@smeepsx").unwrap().url, "https://x.com/smeepsx");
    assert_eq!(site.account_from_input("https://x.com/ash/").unwrap().name, "ash");
}

#[test]
fn presets_are_found_by_name() {
    assert_eq!(Preset::from_name(" twitter/x "), Preset::TwitterX);
    assert_eq!(Preset::from_name("Blank"), Preset::Blank);
    assert_eq!(Preset::from_name("other"), Preset::Blank);
}

#[test]
fn m3u8_command_fills_the_url() {
    assert_eq!(m3u8_cmd(&tiktok(), "https://x/v/1"), vec!["--no-warnings", "--no-playlist", "--get-url", "https://x/v/1"]);
}

#[test]
fn thumb_names_are_filesystem_safe() {
    assert_eq!(thumb_name("a/b:1"), "a_b_1.jpg");
}
