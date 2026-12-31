//! Finding a post's files on disk by its id, and clearing partial downloads.

use super::*;

/// True for a yt-dlp per-format file such as `name.f137.mp4`, left behind when merging failed.
pub(super) fn is_format_fragment(path: &Path) -> bool {
    let Some(seg) = path.file_stem().and_then(|s| s.to_str()).and_then(|s| s.rsplit_once('.')).and_then(|(_, seg)| seg.strip_prefix('f')) else {
        return false;
    };
    let id_like = seg.chars().next().is_some_and(|c| c.is_ascii_digit()) || ["hls", "http", "dash"].iter().any(|p| seg.starts_with(p));
    id_like && seg.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '='))
}

/// True for the extension of an unfinished file, including a fragment's `part-Frag3`.
fn is_part(ext: &str) -> bool {
    ext.starts_with("part")
}

/// The total size of the files under `dir`, down to `depth` folder levels, whose names contain `mark`.
pub(super) fn size_of_files(dir: &Path, mark: &str, depth: u32) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
    let size = |entry: std::fs::DirEntry| {
        let path = entry.path();
        if path.is_dir() {
            return if depth > 0 { size_of_files(&path, mark, depth - 1) } else { 0 };
        }
        if !entry.file_name().to_string_lossy().contains(mark) {
            return 0;
        }
        // Read through the path: the size in a Windows folder listing lags behind a file being written.
        std::fs::metadata(&path).map_or(0, |m| m.len())
    };
    entries.flatten().map(size).sum()
}

/// Looks for a finished download whose name contains the post id.
pub(in crate::posts) fn find_by_id(dir: &Path, id: &str, depth: u32) -> Option<PathBuf> {
    const SKIP: [&str; 8] = ["part", "ytdl", "json", "jpg", "jpeg", "webp", "png", "temp"];
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if depth > 0 {
                if let Some(found) = find_by_id(&path, id, depth - 1) {
                    return Some(found);
                }
            }
            continue;
        }
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if !SKIP.contains(&ext.as_str()) && !is_part(&ext) && name.contains(id) && !is_format_fragment(&path) {
            return Some(path);
        }
    }
    None
}

/// Folder depth searched below each download folder when re-linking posts to files.
pub(super) const SYNC_DEPTH: u32 = 8;

/// Adds every file under `dir`, down to `depth` folder levels, to `out`.
pub(super) fn collect_files(dir: &Path, depth: u32, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for path in entries.flatten().map(|e| e.path()) {
        if path.is_dir() {
            if depth > 0 {
                collect_files(&path, depth - 1, out);
            }
        } else {
            out.push(path);
        }
    }
}

/// The longest known id that appears in `name` as a whole token.
pub(super) fn longest_id_in<'a>(name: &str, ids: &HashMap<&'a str, bool>) -> Option<&'a str> {
    let mut starts = vec![0];
    let mut ends = Vec::new();
    for (i, c) in name.char_indices() {
        if !c.is_alphanumeric() {
            ends.push(i);
            starts.push(i + c.len_utf8());
        }
    }
    ends.push(name.len());
    let mut best: Option<&'a str> = None;
    for &s in &starts {
        for &e in ends.iter().filter(|&&e| e > s) {
            if let Some((id, _)) = ids.get_key_value(&name[s..e]) {
                if best.is_none_or(|b| id.len() > b.len()) {
                    best = Some(*id);
                }
            }
        }
    }
    best
}

/// Matches files under `roots` to posts by the id in the file name; `posts` holds (id, is photo, wants a file) and the oldest of several matching files wins.
pub(in crate::posts) fn find_files_by_id(roots: &[PathBuf], posts: &[(String, bool, bool)]) -> Vec<(String, String)> {
    const SKIP: [&str; 12] = ["part", "ytdl", "json", "jpg", "jpeg", "webp", "png", "gif", "temp", "tmp", "vtt", "srt"];
    let ids: HashMap<&str, bool> = posts.iter().filter(|(id, ..)| !id.is_empty()).map(|(id, photo, _)| (id.as_str(), *photo)).collect();
    let wanted: HashSet<&str> = posts.iter().filter(|(_, _, wants)| *wants).map(|(id, ..)| id.as_str()).collect();
    let mut files = Vec::new();
    for root in roots {
        collect_files(&std::path::absolute(root).unwrap_or_else(|_| root.clone()), SYNC_DEPTH, &mut files);
    }
    files.sort();
    files.dedup();
    let mut best: HashMap<&str, (std::time::SystemTime, PathBuf)> = HashMap::new();
    for path in files {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let Some(id) = longest_id_in(&name, &ids).filter(|id| wanted.contains(id)) else { continue };
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let fits = if ids[id] { is_image_file(&path) } else { !SKIP.contains(&ext.as_str()) && !is_part(&ext) && !is_format_fragment(&path) };
        if !fits {
            continue;
        }
        let when = std::fs::metadata(&path).and_then(|m| m.modified()).unwrap_or_else(|_| std::time::SystemTime::now());
        if best.get(id).is_none_or(|(old, _)| when < *old) {
            best.insert(id, (when, path));
        }
    }
    best.into_iter().map(|(id, (_, path))| (id.to_string(), path.to_string_lossy().into_owned())).collect()
}

/// True when `name` contains `id` as a whole token, not inside a longer id.
pub(super) fn has_id_token(name: &str, id: &str) -> bool {
    name.match_indices(id).any(|(i, _)| {
        let before = name[..i].chars().next_back().is_none_or(|c| !c.is_alphanumeric());
        let after = name[i + id.len()..].chars().next().is_none_or(|c| !c.is_alphanumeric());
        before && after
    })
}

/// Deletes unfinished download files of a post, including a truncated media file written with `--no-part`.
pub(super) fn remove_partials(dir: &Path, id: &str, depth: u32) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for path in entries.flatten().map(|e| e.path()) {
        if path.is_dir() {
            if depth > 0 {
                remove_partials(&path, id, depth - 1);
            }
            continue;
        }
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let temp = (is_part(&ext) || ["ytdl", "temp"].contains(&ext.as_str())) && name.contains(id);
        let media = !["json", "jpg", "jpeg", "webp", "png"].contains(&ext.as_str()) && has_id_token(&name, id);
        if temp || media {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Deletes the unfinished files kept for a retry, leaving any media file alone.
fn remove_kept(dir: &Path, id: &str, depth: u32) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for path in entries.flatten().map(|e| e.path()) {
        if path.is_dir() {
            if depth > 0 {
                remove_kept(&path, id, depth - 1);
            }
            continue;
        }
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if (is_part(&ext) || ext == "ytdl") && has_id_token(&name, id) {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Gives up on resuming a post that is no longer wanted.
pub async fn discard_kept(folder: PathBuf, id: String) {
    let _ = tokio::task::spawn_blocking(move || remove_kept(&folder, &id, 3)).await;
}

/// Removes the unfinished files of a cancelled download once its process has exited.
pub async fn discard_partials(folder: PathBuf, id: String) {
    tokio::time::sleep(Duration::from_secs(1)).await;
    let _ = tokio::task::spawn_blocking(move || {
        remove_partials(&folder, &id, 3);
        let _ = std::fs::remove_file(sidecar_path(&id));
    })
    .await;
}
