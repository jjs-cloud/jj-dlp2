//! Request counts of each check, shown in the Rates tab.

pub mod store;
pub mod verbose;

pub use store::{begin, init, tick, Area, Check, Key};

/// The program a check runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Tool {
    YtDlp,
    GalleryDl,
}

impl Tool {
    pub fn label(self) -> &'static str {
        match self {
            Tool::YtDlp => "yt-dlp",
            Tool::GalleryDl => "gallery-dl",
        }
    }

    fn slug(self) -> &'static str {
        match self {
            Tool::YtDlp => "ytdlp",
            Tool::GalleryDl => "gallerydl",
        }
    }
}
