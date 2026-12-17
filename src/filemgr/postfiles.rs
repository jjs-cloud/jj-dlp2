//! Tells which files belong to posts, so file lists can hide them.

use crate::policy::posts::{Post, PostState};
use std::collections::HashSet;
use std::path::Path;

/// Files that belong to posts.
pub struct PostFiles {
    done: HashSet<String>,
    downloading: Vec<String>,
}

/// A path as a comparison key: forward slashes, lower case on Windows.
pub fn path_key(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    if cfg!(windows) { s.to_lowercase() } else { s }
}

impl PostFiles {
    pub fn new(posts: &[Post]) -> Self {
        PostFiles {
            done: posts.iter().filter_map(|p| p.file.as_deref()).map(|f| path_key(Path::new(f))).collect(),
            downloading: posts.iter().filter(|p| p.state == PostState::Downloading && !p.id.is_empty()).map(|p| p.id.clone()).collect(),
        }
    }

    /// True for a finished post file, or a file of a post that is still downloading.
    pub fn hides(&self, path: &Path) -> bool {
        if self.done.contains(&path_key(path)) {
            return true;
        }
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.downloading.iter().any(|id| name.contains(id.as_str()))
    }
}
