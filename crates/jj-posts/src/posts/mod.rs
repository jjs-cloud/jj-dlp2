//! Posts monitor: checks accounts for new posts, downloads them and keeps the post library.

mod board;
mod files;
mod gallerydl;
mod model;
mod monitor;
mod runner;
mod store;
mod tiktokphoto;
mod tikwm;
mod tools;
mod xprofile;

pub use board::{AccountKey, PostsBoard};
pub use files::post_files;
pub use model::*;
pub use monitor::PostsMonitor;
pub use store::{load_problem, read_config_quiet, write_config_now};
pub use tikwm::parse_checks;
pub use tools::{tool_needs, tool_needs_from_disk};

use crate::api::CheckPriority;
use runner::{CycleReport, DownloadOutcome};

/// What a front end can ask the Posts monitor to do.
#[derive(Debug, Clone)]
pub enum PostsCommand {
    /// Pauses or resumes every site.
    SetPaused(bool),
    /// Opens the downloaded file, else the stream or the post page.
    Play(String),
    OpenPage(String),
    /// Opens the profile page of the account a post belongs to.
    OpenProfile(String),
    /// Shows the downloaded file in the file manager.
    Reveal(String),
    /// Sends the downloaded file to the recycle bin and hides the post.
    Delete(String),
    /// Removes a post that is not downloaded from the library, so it is never fetched again.
    Dismiss(String),
    /// Brings back a dismissed post as starred and not saved.
    RestoreStarred(String),
    /// Queues a post that is not downloaded, or retries a failed one.
    Download(String),
    /// Downloads a TikTok video in high quality from tikwm, replacing a saved file.
    DownloadHq(String),
    /// Stops a queued or running download.
    CancelDownload(String),
    /// Re-links posts that are not saved to files in the download folders, matching the post id in the file name.
    SyncFiles,
    SetViewed { ids: Vec<String>, viewed: bool },
    /// Marks unviewed posts as opened so they dim until marked viewed.
    SetOpened(Vec<String>),
    SetStarred { id: String, starred: bool },
    /// Adds a site; its id and accounts are ignored.
    AddSite(PostSite),
    /// Replaces a site's settings; its accounts are left as they are.
    UpdateSite(PostSite),
    /// Removes a custom site with its accounts and posts; built-in sites are kept.
    RemoveSite(SiteId),
    AddAccount { site_id: SiteId, input: String },
    /// Adds an account to the site named like `preset`, creating that site first when it does not exist.
    AddAccountToPreset { preset: Preset, input: String },
    /// Removes an account with its posts.
    RemoveAccount { site_id: SiteId, name: String },
    /// Checks one account now, even when its site is paused.
    CheckAccount { site_id: SiteId, name: String },
    /// Sets how often an account is checked and whether tikwm resolves its videos.
    SetAccountSettings { site_id: SiteId, name: String, priority: CheckPriority, tikwm: Option<bool> },
    /// Opens a site's download folder, creating it when missing.
    OpenOutputDir(SiteId),
    /// Turns the stdout or stderr log of an account's checker or a site's downloader on or off.
    SetLog { site_id: SiteId, target: LogTarget, stderr: bool, on: bool },
}

/// The command a log file belongs to.
#[derive(Debug, Clone, PartialEq)]
pub enum LogTarget {
    /// The checker of the account with this name.
    Checker(String),
    /// The site's downloader.
    Downloader,
}

/// An account whose last check failed.
#[derive(Debug, Clone, PartialEq)]
pub struct AccountError {
    pub site_id: SiteId,
    pub name: String,
    pub message: String,
}

/// Progress of the checks, for display.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PostsStatus {
    /// Sites whose check is running.
    pub checking: Vec<SiteId>,
    /// Accounts whose checker or lister is running right now.
    pub checking_accounts: Vec<(SiteId, String)>,
    /// Accounts whose scheduled check waits for its website's turn: site, account and the group that has the turn.
    pub waiting: Vec<(SiteId, String, String)>,
    /// Unix time of each active site's next check.
    pub next_checks: Vec<(SiteId, u64)>,
    pub errors: Vec<AccountError>,
}

/// State changes of the Posts monitor reported to front ends.
#[derive(Debug, Clone)]
pub enum PostsEvent {
    /// The sites and their accounts; sent at startup and after every change.
    Config(PostsConfig),
    /// Every post in the library; sent at startup.
    Library(Vec<Post>),
    /// Posts that were added or changed.
    Changed(Vec<Post>),
    /// Ids of posts that left the library.
    Removed(Vec<String>),
    Status(PostsStatus),
    /// A short message for the person using the front end.
    Notice(String),
    /// A site was added.
    SiteAdded { id: SiteId, name: String },
}

/// What the Posts monitor hands to whoever runs it.
#[derive(Debug, Clone)]
pub enum PostsOutput {
    /// A change front ends should show.
    Event(PostsEvent),
    /// A line for the application log; it is already saved to the UI log.
    Log(String),
    /// A desktop notification about new posts was clicked.
    NotificationClicked,
}

/// Where the Posts monitor sends its output.
pub type PostsSink = Box<dyn Fn(PostsOutput) + Send>;

/// Results of background work, fed back into the policy loop.
pub enum PostsMsg {
    Checked(CycleReport),
    /// An account's checker or lister started (`on`) or finished.
    AccountChecking { site_id: SiteId, name: String, on: bool },
    /// The group that has the website's turn while an account's scheduled check waits for it; `None` when it stops waiting.
    Waiting { site_id: SiteId, name: String, holder: Option<String> },
    Downloaded(String, DownloadOutcome),
    /// Post ids with the path of the file found for each by a folder scan.
    FilesSynced(Vec<(String, String)>),
    Stream { id: String, result: Result<String, String> },
    Notified(Vec<String>),
    NotificationClicked,
    ChannelResolved { site_id: SiteId, user: String, profile: String, result: Result<String, String> },
}

#[cfg(test)]
mod site_key_tests {
    use crate::api::SiteKey;

    /// The key list must stay in step with the presets that create the built-in Posts sites.
    #[test]
    fn posts_keys_match_the_presets() {
        let posts: Vec<SiteKey> = crate::posts::Preset::NAMED.iter().filter_map(|p| p.site_key()).collect();
        assert!(posts.len() == SiteKey::POSTS.len() && posts.iter().all(|k| SiteKey::POSTS.contains(k)));
    }
}
