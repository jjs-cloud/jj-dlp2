//! Which files on disk belong to posts, for file lists that hide them.

use super::{Post, PostState};
use crate::filemgr::postfiles::PostFiles;

/// The finished and still-downloading files of `posts`.
pub fn post_files(posts: &[Post]) -> PostFiles {
    PostFiles::new(
        posts.iter().filter_map(|p| p.file.as_deref()),
        posts.iter().filter(|p| p.state == PostState::Downloading && !p.id.is_empty()).map(|p| p.id.clone()).collect(),
    )
}
