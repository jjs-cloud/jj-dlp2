use super::*;
use crate::testutil::Sandbox;
use tokio::sync::mpsc::{self, UnboundedReceiver};

fn monitor() -> (PostsMonitor, UnboundedReceiver<PostsOutput>) {
    let (out_tx, out_rx) = mpsc::unbounded_channel();
    let (tx, _rx) = mpsc::unbounded_channel();
    let sink: PostsSink = Box::new(move |o| {
        let _ = out_tx.send(o);
    });
    (PostsMonitor::new(sink, tx, "out".into()), out_rx)
}

fn drain(rx: &mut UnboundedReceiver<PostsOutput>) -> Vec<PostsEvent> {
    let mut out = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        if let PostsOutput::Event(e) = ev {
            out.push(e);
        }
    }
    out
}

fn paused_site(name: &str) -> PostSite {
    PostSite { name: name.into(), url_template: "https://x.test/@{username}".into(), paused: true, ..Default::default() }
}

#[test]
fn queuing_an_account_check_skips_duplicates_and_removal_drops_it() {
    let _sb = Sandbox::new("posts-acct-queue");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let _guard = rt.enter();
    let (mut m, _rx) = monitor();
    m.handle(PostsCommand::AddSite(paused_site("Test")));
    let site_id = m.cfg.sites[0].id;
    m.handle(PostsCommand::AddAccount { site_id, input: "alice".into() });
    m.queue_account_check(site_id, "alice");
    m.queue_account_check(site_id, "alice");
    assert_eq!(m.account_queue.get(&site_id).map(|q| q.len()), Some(1));
    m.handle(PostsCommand::RemoveAccount { site_id, name: "alice".into() });
    assert!(m.account_queue.get(&site_id).is_none_or(|q| q.is_empty()));
}

#[test]
fn a_checked_report_stores_the_latest_post_id_and_keeps_it_when_absent() {
    let _sb = Sandbox::new("posts-latest-id");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let _guard = rt.enter();
    let (mut m, _rx) = monitor();
    m.handle(PostsCommand::AddSite(paused_site("Test")));
    let site_id = m.cfg.sites[0].id;
    m.handle(PostsCommand::AddAccount { site_id, input: "alice".into() });
    let report = |latest: Option<&str>| CycleReport {
        site_ids: vec![site_id],
        accounts: vec![runner::AccountReport {
            site_id,
            name: "alice".into(),
            new_posts: Vec::new(),
            no_video: Vec::new(),
            error: None,
            channel_id: None,
            lookups: Vec::new(),
            plugins: Vec::new(),
            latest_id: latest.map(String::from),
            backlog: 0,
            listed: None,
        }],
    };
    m.on_checked(report(Some("7")));
    assert_eq!(m.cfg.sites[0].accounts[0].latest_id.as_deref(), Some("7"));
    m.on_checked(report(None));
    assert_eq!(m.cfg.sites[0].accounts[0].latest_id.as_deref(), Some("7"));
}

#[test]
fn an_account_stays_unbaselined_until_its_backlog_is_added() {
    let _sb = Sandbox::new("posts-backlog");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let _guard = rt.enter();
    let (mut m, _rx) = monitor();
    m.handle(PostsCommand::AddSite(paused_site("Test")));
    let site_id = m.cfg.sites[0].id;
    m.handle(PostsCommand::AddAccount { site_id, input: "alice".into() });
    let report = |backlog: usize| CycleReport {
        site_ids: vec![site_id],
        accounts: vec![runner::AccountReport {
            site_id,
            name: "alice".into(),
            new_posts: Vec::new(),
            no_video: Vec::new(),
            error: None,
            channel_id: None,
            lookups: Vec::new(),
            plugins: Vec::new(),
            latest_id: None,
            backlog,
            listed: None,
        }],
    };
    m.on_checked(report(7));
    assert!(!m.cfg.sites[0].accounts[0].baselined);
    m.on_checked(report(0));
    assert!(m.cfg.sites[0].accounts[0].baselined);
    m.on_checked(report(3));
    assert!(m.cfg.sites[0].accounts[0].baselined);
}

#[test]
fn queued_snaps_download_oldest_first_before_other_posts() {
    let _sb = Sandbox::new("posts-queue-order");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let _guard = rt.enter();
    let (mut m, _rx) = monitor();
    let post = |id: &str, at: u64, num: u32| Post {
        id: id.into(),
        posted_at: Some(at),
        num,
        url: if num > 0 { "https://www.snapchat.com/@a/xyz".into() } else { String::new() },
        state: PostState::Queued,
        ..Default::default()
    };
    m.posts = vec![post("new", 900, 0), post("snap_b", 500, 2), post("snap_a", 500, 1), post("snap_old", 100, 3)];
    let now = Instant::now();
    assert_eq!(m.next_queued(now).as_deref(), Some("snap_old"));
    m.post_mut("snap_old").unwrap().state = PostState::Ready;
    assert_eq!(m.next_queued(now).as_deref(), Some("snap_a"));
    m.post_mut("snap_a").unwrap().state = PostState::Ready;
    m.post_mut("snap_b").unwrap().state = PostState::Ready;
    assert_eq!(m.next_queued(now).as_deref(), Some("new"));
}

fn instagram_site() -> PostSite {
    PostSite { name: "Insta".into(), ..PostSite::from_preset(Preset::Instagram) }
}

fn file_card(site_id: SiteId, id: &str, at: u64, num: u32) -> Post {
    Post { id: id.into(), site_id, account: "a".into(), posted_at: Some(at), num, url: "https://www.instagram.com/p/x/".into(), state: PostState::Queued, ..Default::default() }
}

#[test]
fn files_of_a_site_download_one_at_a_time_newest_post_first_in_file_order() {
    let _sb = Sandbox::new("posts-paced-order");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let _guard = rt.enter();
    let (mut m, _rx) = monitor();
    m.handle(PostsCommand::AddSite(instagram_site()));
    let id = m.cfg.sites[0].id;
    m.posts = vec![file_card(id, "old", 100, 1), file_card(id, "new_2", 900, 2), file_card(id, "new", 900, 1)];
    let now = Instant::now();
    assert_eq!(m.next_queued(now).as_deref(), Some("new"));
    m.post_mut("new").unwrap().state = PostState::Downloading;
    assert_eq!(m.next_queued(now), None);
    m.post_mut("new").unwrap().state = PostState::Ready;
    assert_eq!(m.next_queued(now).as_deref(), Some("new_2"));
}

#[test]
fn an_idle_site_starts_at_once_and_the_wait_after_a_download_shows_on_the_next_card_only() {
    let _sb = Sandbox::new("posts-paced-wait");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let _guard = rt.enter();
    let (mut m, _rx) = monitor();
    m.handle(PostsCommand::AddSite(instagram_site()));
    let id = m.cfg.sites[0].id;
    m.posts = vec![file_card(id, "p", 900, 1), file_card(id, "p_2", 900, 2)];
    let now = Instant::now();
    m.drop_expired_gates(now);
    assert!(m.gates.is_empty());
    assert_eq!(m.next_queued(now).as_deref(), Some("p"));
    let unix = now_secs() + 45;
    m.gates.insert(id, (now + Duration::from_secs(45), unix));
    assert_eq!(m.next_queued(now), None);
    m.update_waits();
    assert_eq!(m.post("p").unwrap().wait_until, Some(unix));
    assert_eq!(m.post("p_2").unwrap().wait_until, None);
    let later = now + Duration::from_secs(200);
    assert_eq!(m.next_queued(later).as_deref(), Some("p"));
}

#[test]
fn a_site_downloads_while_another_site_is_downloading() {
    let _sb = Sandbox::new("posts-per-site-cap");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let _guard = rt.enter();
    let (mut m, _rx) = monitor();
    m.handle(PostsCommand::AddSite(instagram_site()));
    m.handle(PostsCommand::AddSite(PostSite { name: "Insta 2".into(), ..instagram_site() }));
    let (a, b) = (m.cfg.sites[0].id, m.cfg.sites[1].id);
    let mut busy = file_card(a, "a1", 900, 1);
    busy.state = PostState::Downloading;
    m.posts = vec![busy, file_card(a, "a2", 900, 2), file_card(b, "b1", 900, 1)];
    assert_eq!(m.next_queued(Instant::now()).as_deref(), Some("b1"));
}

#[test]
fn an_unused_wait_is_dropped_once_the_queue_is_empty() {
    let _sb = Sandbox::new("posts-paced-drop");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let _guard = rt.enter();
    let (mut m, _rx) = monitor();
    m.handle(PostsCommand::AddSite(instagram_site()));
    let id = m.cfg.sites[0].id;
    let now = Instant::now();
    m.gates.insert(id, (now, now_secs()));
    m.drop_expired_gates(now + Duration::from_secs(1));
    assert!(m.gates.is_empty());
}

#[test]
fn a_site_without_gallery_dl_waits_between_downloads_too() {
    let _sb = Sandbox::new("posts-plain-wait");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let _guard = rt.enter();
    let (mut m, _rx) = monitor();
    m.handle(PostsCommand::AddSite(PostSite { name: "Plain".into(), download_wait_secs: 20, download_jitter_secs: 0, ..Default::default() }));
    let id = m.cfg.sites[0].id;
    let mut card = file_card(id, "p", 900, 0);
    card.state = PostState::Downloading;
    m.posts = vec![card, file_card(id, "q", 800, 0)];
    m.cancels.insert("p".into(), tokio::spawn(async {}).abort_handle());
    m.on_downloaded("p", DownloadOutcome { file: Ok("f.mp4".into()), has_thumb: false, skipped: false, posted_at: None, duration: None, photos: Vec::new(), hq: false });
    let now = Instant::now();
    assert!(m.gates.contains_key(&id));
    assert_eq!(m.next_queued(now), None);
    assert_eq!(m.next_queued(now + Duration::from_secs(21)).as_deref(), Some("q"));
}

fn tiktok_card(site_id: SiteId, id: &str, file: &Path) -> Post {
    Post {
        id: id.into(),
        site_id,
        account: "alice".into(),
        url: format!("https://www.tiktok.com/@alice/video/{id}"),
        state: PostState::Downloading,
        file: Some(file.to_string_lossy().into_owned()),
        hq_want: true,
        manual: true,
        ..Default::default()
    }
}

fn hq_outcome(file: Result<String, String>, hq: bool) -> DownloadOutcome {
    DownloadOutcome { file, has_thumb: false, skipped: false, posted_at: None, duration: None, photos: Vec::new(), hq }
}

#[test]
fn a_high_quality_request_keeps_the_saved_file_and_marks_the_post() {
    let _sb = Sandbox::new("posts-hq-request");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let _guard = rt.enter();
    let (mut m, _rx, site_id) = monitor_with_account();
    let mut card = tiktok_card(site_id, "7", Path::new("old.mp4"));
    (card.state, card.hq_want, card.manual) = (PostState::Ready, false, false);
    m.posts = vec![card];
    m.handle(PostsCommand::DownloadHq("7".into()));
    let p = m.post("7").unwrap();
    assert!(p.hq_want && p.manual);
    assert_eq!(p.file.as_deref(), Some("old.mp4"));
    assert!(matches!(p.state, PostState::Queued | PostState::Downloading));
}

#[test]
fn a_high_quality_request_is_ignored_for_hq_photo_and_other_site_posts() {
    let _sb = Sandbox::new("posts-hq-ignored");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let _guard = rt.enter();
    let (mut m, _rx, site_id) = monitor_with_account();
    let base = |id: &str| Post { state: PostState::Ready, hq_want: false, manual: false, ..tiktok_card(site_id, id, Path::new("a.mp4")) };
    let mut hq = base("1");
    hq.hq = true;
    let mut photo = base("2");
    photo.photo = true;
    let mut other = base("3");
    other.url = "https://www.instagram.com/p/3/".into();
    m.posts = vec![hq, photo, other];
    for id in ["1", "2", "3"] {
        m.handle(PostsCommand::DownloadHq(id.into()));
        let p = m.post(id).unwrap();
        assert!(!p.hq_want && p.state == PostState::Ready, "post {id}");
    }
}

#[test]
fn a_high_quality_file_replaces_the_saved_one() {
    let _sb = Sandbox::new("posts-hq-replace");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let _guard = rt.enter();
    let (mut m, _rx, site_id) = monitor_with_account();
    let dir = std::env::temp_dir().join(format!("jjdlp-hq-replace-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (old, new) = (dir.join("old_720.mp4"), dir.join("new.mp4"));
    std::fs::write(&old, b"sd").unwrap();
    std::fs::write(&new, b"hq").unwrap();
    m.posts = vec![tiktok_card(site_id, "7", &old)];
    m.cancels.insert("7".into(), tokio::spawn(async {}).abort_handle());
    m.on_downloaded("7", hq_outcome(Ok(new.to_string_lossy().into_owned()), true));
    let p = m.post("7").unwrap();
    assert!(p.hq && !p.hq_want && p.state == PostState::Ready);
    assert_eq!(p.file.as_deref(), new.to_str());
    assert!(!old.exists() && new.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_failed_high_quality_download_keeps_the_saved_file() {
    let _sb = Sandbox::new("posts-hq-failed");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let _guard = rt.enter();
    let (mut m, _rx, site_id) = monitor_with_account();
    m.posts = vec![tiktok_card(site_id, "7", Path::new("old.mp4"))];
    m.cancels.insert("7".into(), tokio::spawn(async {}).abort_handle());
    m.on_downloaded("7", hq_outcome(Err("tikwm could not make the video".into()), false));
    let p = m.post("7").unwrap();
    assert!(!p.hq && !p.hq_want && p.state == PostState::Ready);
    assert_eq!(p.file.as_deref(), Some("old.mp4"));
    assert!(p.error.is_empty());
}

#[test]
fn a_failed_high_quality_download_of_an_unsaved_post_fails_it() {
    let _sb = Sandbox::new("posts-hq-failed-new");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let _guard = rt.enter();
    let (mut m, _rx, site_id) = monitor_with_account();
    let mut card = tiktok_card(site_id, "7", Path::new("x.mp4"));
    card.file = None;
    m.posts = vec![card];
    m.cancels.insert("7".into(), tokio::spawn(async {}).abort_handle());
    m.on_downloaded("7", hq_outcome(Err("tikwm did not finish within 60s".into()), false));
    let p = m.post("7").unwrap();
    assert!(!p.hq && !p.hq_want && p.state == PostState::Failed);
    assert_eq!(p.error, "tikwm did not finish within 60s");
}

#[test]
fn cancelling_a_high_quality_replacement_restores_the_saved_post() {
    let _sb = Sandbox::new("posts-hq-cancel");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let _guard = rt.enter();
    let (mut m, _rx, site_id) = monitor_with_account();
    let mut card = tiktok_card(site_id, "7", Path::new("old.mp4"));
    card.state = PostState::Queued;
    m.posts = vec![card];
    m.cancel_download("7");
    let p = m.post("7").unwrap();
    assert!(p.state == PostState::Ready && !p.hq_want && !p.manual);
    assert_eq!(p.file.as_deref(), Some("old.mp4"));
}

#[test]
fn account_settings_save_the_priority_and_the_tikwm_choice() {
    let _sb = Sandbox::new("posts-account-settings");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let _guard = rt.enter();
    let (mut m, _rx, site_id) = monitor_with_account();
    m.handle(PostsCommand::SetAccountSettings { site_id, name: "alice".into(), priority: CheckPriority::Normal, tikwm: Some(true) });
    let acct = &m.cfg.site(site_id).unwrap().accounts[0];
    assert_eq!((acct.priority, acct.tikwm), (CheckPriority::Normal, Some(true)));
    m.handle(PostsCommand::SetAccountSettings { site_id, name: "alice".into(), priority: CheckPriority::Normal, tikwm: None });
    assert_eq!(m.cfg.site(site_id).unwrap().accounts[0].tikwm, None);
}

#[test]
fn adding_a_site_reports_it_and_rejects_duplicates() {
    let _sb = Sandbox::new("posts-add");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let _guard = rt.enter();
    let (mut m, mut rx) = monitor();
    drain(&mut rx);
    m.handle(PostsCommand::AddSite(paused_site("Test")));
    let evs = drain(&mut rx);
    assert!(evs.iter().any(|e| matches!(e, PostsEvent::SiteAdded { name, .. } if name == "Test")));
    assert!(evs.iter().any(|e| matches!(e, PostsEvent::Config(c) if c.name_taken("test"))));
    m.handle(PostsCommand::AddSite(paused_site("test")));
    assert!(drain(&mut rx).iter().any(|e| matches!(e, PostsEvent::Notice(n) if n.contains("already exists"))));
}

#[test]
fn a_photo_post_becomes_one_card_per_photo() {
    let _sb = Sandbox::new("posts-photos");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let _guard = rt.enter();
    let (mut m, _rx) = monitor();
    let base = Post { id: "7".into(), account: "someone".into(), title: "hi".into(), duration: Some(9), state: PostState::Ready, ..Default::default() };
    m.posts.push(base);
    let photos: Vec<PhotoFile> = (1..=3).map(|n| PhotoFile { file: format!("p{n}.jpg"), has_thumb: true }).collect();
    assert_eq!(m.split_photos("7", &photos), ["7_2", "7_3"]);
    let titles: Vec<&str> = m.posts.iter().map(|p| p.title.as_str()).collect();
    assert_eq!(titles, ["hi (1/3)", "hi (2/3)", "hi (3/3)"]);
    assert!(m.posts.iter().all(|p| p.photo && p.duration.is_none() && p.state == PostState::Ready));
    assert_eq!(m.posts[2].file.as_deref(), Some("p3.jpg"));
}

#[test]
fn viewed_marks_and_account_removal_are_reported() {
    let _sb = Sandbox::new("posts-viewed");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let _guard = rt.enter();
    let (mut m, mut rx) = monitor();
    m.handle(PostsCommand::AddSite(paused_site("Test")));
    let site_id = m.cfg.sites.last().unwrap().id;
    m.handle(PostsCommand::AddAccount { site_id, input: "someone".into() });
    m.posts.push(Post { id: "p1".into(), site_id, account: "someone".into(), ..Default::default() });
    drain(&mut rx);
    m.handle(PostsCommand::SetViewed { ids: vec!["p1".into()], viewed: true });
    let evs = drain(&mut rx);
    assert!(evs.iter().any(|e| matches!(e, PostsEvent::Changed(p) if p[0].viewed && p[0].viewed_at.is_some())));
    m.handle(PostsCommand::RemoveAccount { site_id, name: "someone".into() });
    let evs = drain(&mut rx);
    assert!(evs.iter().any(|e| matches!(e, PostsEvent::Removed(ids) if ids == &["p1".to_string()])));
    assert!(m.posts.is_empty());
}

#[test]
fn set_opened_dims_without_marking_viewed() {
    let _sb = Sandbox::new("posts-opened");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let _guard = rt.enter();
    let (mut m, mut rx) = monitor();
    m.handle(PostsCommand::AddSite(paused_site("Test")));
    let site_id = m.cfg.sites.last().unwrap().id;
    m.posts.push(Post { id: "p1".into(), site_id, account: "someone".into(), ..Default::default() });
    drain(&mut rx);
    m.handle(PostsCommand::SetOpened(vec!["p1".into()]));
    let evs = drain(&mut rx);
    assert!(evs.iter().any(|e| matches!(e, PostsEvent::Changed(p) if !p[0].viewed && p[0].opened_at.is_some())));
}

#[test]
fn updating_a_site_keeps_its_accounts() {
    let _sb = Sandbox::new("posts-update");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let _guard = rt.enter();
    let (mut m, mut rx) = monitor();
    m.handle(PostsCommand::AddSite(paused_site("Test")));
    let site_id = m.cfg.sites.last().unwrap().id;
    m.handle(PostsCommand::AddAccount { site_id, input: "someone".into() });
    drain(&mut rx);
    let edited = PostSite { id: site_id, name: "Renamed".into(), paused: true, ..Default::default() };
    m.handle(PostsCommand::UpdateSite(edited));
    let site = m.cfg.site(site_id).unwrap();
    assert_eq!((site.name.as_str(), site.accounts.len()), ("Renamed", 1));
}

#[test]
fn site_key_is_set_from_the_name_and_survives_a_rename() {
    let _sb = Sandbox::new("posts-key");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let _guard = rt.enter();
    let (mut m, _rx) = monitor();
    m.handle(PostsCommand::AddSite(paused_site("TikTok")));
    let site_id = m.cfg.sites.last().unwrap().id;
    assert_eq!(m.cfg.site(site_id).unwrap().site_key, "tiktok");
    m.handle(PostsCommand::UpdateSite(PostSite { id: site_id, name: "Renamed".into(), paused: true, ..Default::default() }));
    assert_eq!(m.cfg.site(site_id).unwrap().site_key, "tiktok");
}

#[test]
fn log_switches_are_set_per_target_and_survive_site_edits() {
    let _sb = Sandbox::new("posts-logs");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let _guard = rt.enter();
    let (mut m, mut rx) = monitor();
    m.handle(PostsCommand::AddSite(paused_site("Test")));
    let site_id = m.cfg.sites.last().unwrap().id;
    m.handle(PostsCommand::AddAccount { site_id, input: "someone".into() });
    drain(&mut rx);
    m.handle(PostsCommand::SetLog { site_id, target: LogTarget::Checker("someone".into()), stderr: true, on: true });
    m.handle(PostsCommand::SetLog { site_id, target: LogTarget::Downloader, stderr: false, on: true });
    let site = m.cfg.site(site_id).unwrap();
    assert_eq!((site.accounts[0].log_stdout, site.accounts[0].log_stderr), (false, true));
    assert_eq!((site.log_download_stdout, site.log_download_stderr), (true, false));
    let edited = PostSite { id: site_id, name: "Test".into(), paused: true, ..Default::default() };
    m.handle(PostsCommand::UpdateSite(edited));
    assert!(m.cfg.site(site_id).unwrap().log_download_stdout);
}

#[test]
fn new_accounts_start_with_logging_when_asked() {
    let _sb = Sandbox::new("posts-log-new");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let _guard = rt.enter();
    let (mut m, mut rx) = monitor();
    m.handle(PostsCommand::AddSite(paused_site("Test")));
    let site_id = m.cfg.sites.last().unwrap().id;
    m.handle(PostsCommand::AddAccount { site_id, input: "off".into() });
    m.set_log_new(true);
    m.handle(PostsCommand::AddAccount { site_id, input: "on".into() });
    drain(&mut rx);
    let accounts = &m.cfg.site(site_id).unwrap().accounts;
    assert_eq!((accounts[0].log_stdout, accounts[0].log_stderr), (false, false));
    assert_eq!((accounts[1].log_stdout, accounts[1].log_stderr), (true, true));
}

fn monitor_with_account() -> (PostsMonitor, UnboundedReceiver<PostsOutput>, SiteId) {
    let (mut m, rx) = monitor();
    m.handle(PostsCommand::AddSite(PostSite { new_priority: CheckPriority::Normal, ..paused_site("Test") }));
    let site_id = m.cfg.sites[0].id;
    m.handle(PostsCommand::AddAccount { site_id, input: "alice".into() });
    (m, rx, site_id)
}

#[test]
fn changing_an_accounts_priority_pulls_in_its_next_check() {
    let _sb = Sandbox::new("posts-priority-change");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let _guard = rt.enter();
    let (mut m, _rx, site_id) = monitor_with_account();
    let key = (site_id, "alice".to_string());
    m.next_check.insert(key.clone(), Instant::now() + Duration::from_secs(100_000));
    m.handle(PostsCommand::SetAccountSettings { site_id, name: "alice".into(), priority: CheckPriority::Highest, tikwm: None });
    assert_eq!(m.cfg.site(site_id).unwrap().accounts[0].priority, CheckPriority::Highest);
    assert!(m.next_check[&key] <= Instant::now() + Duration::from_secs(60));
}

#[test]
fn an_accounts_next_check_follows_the_interval_of_its_priority() {
    let _sb = Sandbox::new("posts-reschedule");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let _guard = rt.enter();
    let (mut m, _rx, site_id) = monitor_with_account();
    let key = (site_id, "alice".to_string());
    let now = Instant::now();
    m.reschedule(&key, now);
    assert_eq!(m.next_check[&key], now + Duration::from_secs(900));
    m.cfg.site_mut(site_id).unwrap().accounts[0].priority = CheckPriority::Lowest;
    m.reschedule(&key, now);
    assert_eq!(m.next_check[&key], now + Duration::from_secs(21600));
}

#[test]
fn a_scheduled_report_clears_in_flight_and_reschedules_without_touching_a_manual_check() {
    let _sb = Sandbox::new("posts-scheduled-report");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let _guard = rt.enter();
    let (mut m, _rx, site_id) = monitor_with_account();
    let key = (site_id, "alice".to_string());
    let site = m.cfg.site(site_id).unwrap().clone();
    let acct = site.accounts[0].clone();
    m.in_flight.insert(key.clone());
    m.account_running.insert(site_id, "bob".into());
    m.next_check.insert(key.clone(), Instant::now());
    let report = CycleReport { site_ids: Vec::new(), accounts: vec![runner::AccountReport::blank(&site, &acct)] };
    m.on_checked(report);
    assert!(!m.in_flight.contains(&key));
    assert!(m.next_check[&key] > Instant::now() + Duration::from_secs(800));
    assert_eq!(m.account_running.get(&site_id).map(String::as_str), Some("bob"));
}

#[test]
fn a_manual_account_check_runs_even_on_a_paused_site() {
    let _sb = Sandbox::new("posts-manual-check");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let _guard = rt.enter();
    let (mut m, _rx, site_id) = monitor_with_account();
    assert!(m.account_running.is_empty());
    m.handle(PostsCommand::CheckAccount { site_id, name: "alice".into() });
    assert_eq!(m.account_running.get(&site_id).map(String::as_str), Some("alice"));
    assert!(m.manual.is_empty());
}

#[test]
fn a_manual_account_check_is_ignored_while_its_site_is_checking_or_the_account_is_off() {
    let _sb = Sandbox::new("posts-manual-ignored");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let _guard = rt.enter();
    let (mut m, _rx, site_id) = monitor_with_account();
    m.checking.insert(site_id);
    m.handle(PostsCommand::CheckAccount { site_id, name: "alice".into() });
    assert!(m.account_running.is_empty() && m.account_queue.is_empty() && m.manual.is_empty());
    m.checking.clear();
    m.cfg.site_mut(site_id).unwrap().accounts[0].enabled = false;
    m.handle(PostsCommand::CheckAccount { site_id, name: "alice".into() });
    assert!(m.account_running.is_empty() && m.account_queue.is_empty() && m.manual.is_empty());
}

#[test]
fn account_progress_messages_set_and_clear_the_checking_status() {
    let _sb = Sandbox::new("posts-account-progress");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let _guard = rt.enter();
    let (mut m, mut rx, site_id) = monitor_with_account();
    let last_status = |rx: &mut UnboundedReceiver<PostsOutput>| {
        drain(rx).into_iter().rev().find_map(|e| if let PostsEvent::Status(st) = e { Some(st) } else { None })
    };
    let _ = drain(&mut rx);
    m.on_msg(PostsMsg::AccountChecking { site_id, name: "alice".into(), on: true });
    assert_eq!(last_status(&mut rx).unwrap().checking_accounts, vec![(site_id, "alice".to_string())]);
    m.on_msg(PostsMsg::AccountChecking { site_id, name: "alice".into(), on: false });
    assert!(last_status(&mut rx).unwrap().checking_accounts.is_empty());
}

#[test]
fn waiting_messages_set_and_clear_the_waiting_status_of_a_started_scheduled_account() {
    let _sb = Sandbox::new("posts-account-waiting");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let _guard = rt.enter();
    let (mut m, mut rx, site_id) = monitor_with_account();
    let last_status = |rx: &mut UnboundedReceiver<PostsOutput>| {
        drain(rx).into_iter().rev().find_map(|e| if let PostsEvent::Status(st) = e { Some(st) } else { None })
    };
    let key = (site_id, "alice".to_string());
    let _ = drain(&mut rx);
    m.on_msg(PostsMsg::Waiting { site_id, name: "alice".into(), holder: Some("Twitch \u{2013} Highest".into()) });
    assert!(m.waiting.is_empty());
    m.in_flight.insert(key.clone());
    m.on_msg(PostsMsg::Waiting { site_id, name: "alice".into(), holder: Some("Twitch \u{2013} Highest".into()) });
    assert!(m.waiting.is_empty());
    m.started.insert(key.clone());
    m.on_msg(PostsMsg::Waiting { site_id, name: "alice".into(), holder: Some("Twitch \u{2013} Highest".into()) });
    let waiting = last_status(&mut rx).unwrap().waiting;
    assert_eq!(waiting, vec![(site_id, "alice".to_string(), "Twitch \u{2013} Highest".to_string())]);
    m.on_msg(PostsMsg::Waiting { site_id, name: "alice".into(), holder: None });
    assert!(last_status(&mut rx).unwrap().waiting.is_empty());
}
