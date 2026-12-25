//! The vocabulary of one-time setting resets. The table and the runner are in `crate::resets`.

use crate::api::{CheckEvery, FolderLayout, SiteKey};
use std::fmt::Debug;

/// A previously stored value to match; `Unset` matches a blank (`None`) field.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
pub enum Val {
    Text(&'static str),
    Num(u64),
    Flag(bool),
    Float(f32),
    Layout(FolderLayout),
    Unset,
}

/// Whether a reset overrides every value or only a known old one.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
pub enum When {
    Always,
    IfEquals(Val),
}

/// A resettable setting; each variant wraps the fields of one settings file, named like the field.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Settings(SettingsField),
    /// A Livestreams site (`sites.json`).
    Live(LiveField),
    Streamer(StreamerField),
    /// A Posts site (`posts.json`).
    Posts(PostsField),
    Update(UpdateField),
    Gui(GuiField),
    /// A built-in site's on/off switch (`disabled_sites.json`); it goes back to the site's default.
    Disabled(DisabledField),
}

/// Sections of `disabled_sites.json`.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisabledField {
    Live,
    Posts,
}

/// Fields of `settings.json`.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsField {
    DefaultOutputDir,
}

/// Livestreams site fields; checker args, recorder args, gallery-dl args, URL template and color re-apply the site template.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveField {
    ExePath,
    CheckerArgs,
    RecorderArgs,
    GalleryDlArgs,
    CheckEveryLive,
    QuickCheck,
    UrlTemplate,
    OutputDir,
    FolderLayout,
    LogCheckerStdout,
    LogCheckerStderr,
    EndAfterMinutes,
    FileExistsGraceSecs,
    GrowthGraceSecs,
    StallWindowSecs,
    FileCheckIntervalSecs,
    WarningClearMinutes,
    RestartThreshold,
    Color,
    FlashErrors,
    WarnStalled,
    FlashStalled,
}

/// Streamer option fields.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamerField {
    LogStdout,
    LogStderr,
    FolderLayout,
}

/// Posts site fields; the first group re-applies the site template, the rest use the plain default.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PostsField {
    Name,
    CheckerArgs,
    CheckEvery,
    DownloadArgs,
    UrlTemplate,
    PostLister,
    GalleryDlArgs,
    GalleryDlFastArgs,
    GalleryDlFast,
    PhotoDownloader,
    VideoDownloader,
    DownloadWaitSecs,
    DownloadJitterSecs,
    UseTiktokPhotos,
    AutoDownload,
    AutoDownloadLimitMb,
    AutoDownloadSecs,
    Backfill,
    OpenM3u8,
    AutoDeleteDays,
    ExePath,
    OutputDir,
    MarkOnOpen,
    Notify,
    NotifyDesktop,
    NotifyNtfy,
    NtfyTopic,
    M3u8Args,
    PlayerPath,
    LogDownloadStdout,
    LogDownloadStderr,
}

/// Fields of `update.json`.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateField {
    Enabled,
    IncludeRc,
}

/// Fields of `gui.json`.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuiField {
    Theme,
    Compact,
    RowMin,
    RowMax,
    NameClip,
    LogLines,
    LogErrorWords,
    LogErrorNotWords,
    LogWarnWords,
    LogGoodWords,
    RememberSize,
    WinW,
    WinH,
}

/// One entry of `RESETS`.
#[derive(Debug, Clone, Copy)]
pub struct Reset {
    pub rev: u32,
    pub key: Key,
    pub when: When,
    /// Limits a `Live` or `Posts` reset to the site with this key; `None` means every site.
    pub site: Option<SiteKey>,
}

#[allow(dead_code)]
impl Reset {
    /// Resets the setting whatever its current value.
    pub const fn always(rev: u32, key: Key) -> Self {
        Self { rev, key, when: When::Always, site: None }
    }

    /// Resets the setting only if it still holds `old`.
    pub const fn if_equals(rev: u32, key: Key, old: Val) -> Self {
        Self { rev, key, when: When::IfEquals(old), site: None }
    }

    /// Limits the reset to the built-in site with this key, even if it was renamed; custom sites are skipped.
    pub const fn site(self, key: SiteKey) -> Self {
        Self { rev: self.rev, key: self.key, when: self.when, site: Some(key) }
    }

    /// Whether a site with this stored `site_key` is in scope.
    pub fn targets(&self, site_key: &str) -> bool {
        match self.site {
            Some(k) => k.slug() == site_key,
            None => true,
        }
    }
}

/// A field type that can be compared with a `Val`.
pub trait Resettable {
    fn eq_val(&self, v: &Val) -> bool;

    fn matches(&self, when: &When) -> bool {
        match when {
            When::Always => true,
            When::IfEquals(v) => self.eq_val(v),
        }
    }
}

impl Resettable for String {
    fn eq_val(&self, v: &Val) -> bool {
        matches!(v, Val::Text(t) if self.trim() == *t)
    }
}

impl Resettable for bool {
    fn eq_val(&self, v: &Val) -> bool {
        matches!(v, Val::Flag(b) if self == b)
    }
}

impl Resettable for f32 {
    fn eq_val(&self, v: &Val) -> bool {
        matches!(v, Val::Float(f) if (*self - *f).abs() < 1e-3)
    }
}

impl Resettable for CheckEvery {
    fn eq_val(&self, _: &Val) -> bool {
        false
    }
}

impl Resettable for u64 {
    fn eq_val(&self, v: &Val) -> bool {
        matches!(v, Val::Num(n) if self == n)
    }
}

impl Resettable for FolderLayout {
    fn eq_val(&self, v: &Val) -> bool {
        matches!(v, Val::Layout(l) if self == l)
    }
}

impl Resettable for Option<u64> {
    fn eq_val(&self, v: &Val) -> bool {
        match v {
            Val::Num(n) => self.is_some_and(|x| x == *n),
            Val::Unset => self.is_none(),
            _ => false,
        }
    }
}

impl Resettable for Option<u32> {
    fn eq_val(&self, v: &Val) -> bool {
        match v {
            Val::Num(n) => self.is_some_and(|x| u64::from(x) == *n),
            Val::Unset => self.is_none(),
            _ => false,
        }
    }
}

impl Resettable for Option<FolderLayout> {
    fn eq_val(&self, v: &Val) -> bool {
        match v {
            Val::Layout(l) => self.is_some_and(|x| x == *l),
            Val::Unset => self.is_none(),
            _ => false,
        }
    }
}

impl Resettable for Option<String> {
    fn eq_val(&self, v: &Val) -> bool {
        match v {
            Val::Text(t) => self.as_deref().is_some_and(|s| s.eq_ignore_ascii_case(t)),
            Val::Unset => self.is_none(),
            _ => false,
        }
    }
}

/// Sets `cur` to `to` if the reset applies and the value differs; returns "old -> new" when changed.
pub fn reset_field<T: Resettable + PartialEq + Debug>(cur: &mut T, to: T, when: &When) -> Option<String> {
    if *cur == to || !cur.matches(when) {
        return None;
    }
    let change = format!("{cur:?} -> {to:?}");
    *cur = to;
    Some(change)
}
