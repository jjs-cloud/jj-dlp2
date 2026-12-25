//! The `_partN` naming of recording parts.

use std::path::{Path, PathBuf};

/// `a.%(ext)s` or `a.mp4` as `a_part2.%(ext)s` or `a_part2.mp4`; a name without an extension gets the suffix at the end.
pub fn suffix_name(name: &str, part: u32) -> String {
    let base = name.rfind(['/', '\\']).map_or(0, |i| i + 1);
    let at = name[base..].rfind('.').map_or(name.len(), |i| base + i);
    format!("{}_part{part}{}", &name[..at], &name[at..])
}

/// The path with `_partN` added to its file name.
pub fn suffix_path(path: &Path, part: u32) -> Option<PathBuf> {
    let name = path.file_name()?.to_str()?;
    Some(path.with_file_name(suffix_name(name, part)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suffix_goes_before_the_extension() {
        assert_eq!(suffix_name("%(title)s.%(ext)s", 2), "%(title)s_part2.%(ext)s");
        assert_eq!(suffix_name("a b [1].mp4", 1), "a b [1]_part1.mp4");
        assert_eq!(suffix_name("noext", 3), "noext_part3");
    }

    #[test]
    fn suffix_ignores_dots_in_folder_names() {
        assert_eq!(suffix_name("v1.2/clip", 2), "v1.2/clip_part2");
        assert_eq!(suffix_name("C:\\a.b\\clip.mp4", 2), "C:\\a.b\\clip_part2.mp4");
    }

    #[test]
    fn suffix_path_changes_only_the_file_name() {
        let got = suffix_path(Path::new("/rec/Emiru/live.mp4"), 1).unwrap();
        assert_eq!(got, PathBuf::from("/rec/Emiru/live_part1.mp4"));
    }
}
