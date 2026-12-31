//! Opens files and stream URLs with the user's player command, or the system default when none is set.

use super::ops;
use crate::api::Players;
use crate::engine::exepath;
use crate::template;
use std::path::Path;
use std::process::{Command, Stdio};

/// What a player command opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Video,
    Image,
}

const IMAGE_EXTS: &[&str] = &["jpg", "jpeg", "png", "gif", "webp", "bmp", "avif", "heic", "heif", "tif", "tiff"];
const VIDEO_EXTS: &[&str] = &[
    "mp4", "mkv", "ts", "m2ts", "mts", "flv", "webm", "mov", "avi", "m4v", "wmv", "mpg", "mpeg", "3gp", "ogv", "m4a", "mp3", "aac", "opus",
    "ogg", "wav", "flac",
];

impl Kind {
    /// The kind of a media file from its extension; `None` for any other file.
    pub fn of(path: &Path) -> Option<Kind> {
        let ext = path.extension()?.to_string_lossy().to_ascii_lowercase();
        if IMAGE_EXTS.contains(&ext.as_str()) {
            Some(Kind::Image)
        } else if VIDEO_EXTS.contains(&ext.as_str()) {
            Some(Kind::Video)
        } else {
            None
        }
    }
}

/// The site's command for `kind`, else the global one; blank means the system default.
pub fn choose(kind: Kind, site_video: &str, site_image: &str, global: &Players) -> String {
    let (site, fallback) = match kind {
        Kind::Video => (site_video, &global.video),
        Kind::Image => (site_image, &global.image),
    };
    let site = site.trim();
    if site.is_empty() { fallback.trim().to_string() } else { site.to_string() }
}

/// Splits a command into its program and the rest; an unquoted program path may contain spaces if it ends in `.exe`.
fn split_program(command: &str) -> (String, &str) {
    let c = command.trim();
    if Path::new(c).is_file() {
        return (c.to_string(), "");
    }
    if let Some(q) = c.chars().next().filter(|q| *q == '"' || *q == '\'') {
        if let Some(end) = c[1..].find(q) {
            return (c[1..1 + end].to_string(), &c[end + 2..]);
        }
    }
    let head_end = c
        .char_indices()
        .filter(|(_, ch)| ch.is_whitespace())
        .map(|(i, _)| i)
        .find(|&i| c[i..].trim_start().starts_with(['-', '{', '"', '\'']))
        .unwrap_or(c.len());
    let lower = c.to_ascii_lowercase();
    let exe_end = lower[..head_end]
        .match_indices(".exe")
        .map(|(i, m)| i + m.len())
        .find(|&e| c[e..].chars().next().is_none_or(char::is_whitespace));
    let end = exe_end.unwrap_or_else(|| c.find(char::is_whitespace).unwrap_or(c.len()));
    (c[..end].to_string(), &c[end..])
}

/// The program and arguments that open `target` with `command`; `None` for a blank command.
pub fn build(command: &str, target: &str) -> Option<(String, Vec<String>)> {
    let (program, rest) = split_program(command);
    if program.is_empty() {
        return None;
    }
    Some((program, template::expand(rest, "file", &[target.to_string()])))
}

/// Starts the player on a background thread; failures go to the UI log.
fn run(command: &str, target: &str) {
    let Some((program, args)) = build(command, target) else { return };
    let _ = std::thread::Builder::new().name("player".into()).spawn(move || {
        let resolved = exepath::resolve(&program);
        if let Some(note) = &resolved.note {
            crate::uilog::append(note);
        }
        let mut cmd = Command::new(&resolved.exe);
        cmd.args(&args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000 | 0x0000_0200);
        }
        let target = args.iter().map(Path::new).find(|p| p.is_file());
        let subject = target.map(crate::procs::Subject::file).unwrap_or_default();
        match crate::procs::status_blocking(&mut cmd, crate::procs::Tool::Other, "PLAYING", subject) {
            Ok(_) => {}
            Err(e) => crate::uilog::append(&format!("Could not start the player '{}': {e}", resolved.exe)),
        }
    });
}

/// Opens a file with `command`, or with the system default program when it is blank.
pub fn open_file(path: &Path, command: &str) {
    if command.trim().is_empty() {
        ops::open_detached(path.to_path_buf());
    } else {
        run(command, &path.to_string_lossy());
    }
}

/// Plays a stream URL with `command`.
pub fn open_url(url: &str, command: &str) {
    run(command, url);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unquoted_exe_path_with_spaces_keeps_its_arguments() {
        let (program, args) = build(r"C:\Program Files\mpv\mpv.exe --screen=1 {file}", r"C:\Videos\a b.mp4").unwrap();
        assert_eq!(program, r"C:\Program Files\mpv\mpv.exe");
        assert_eq!(args, vec!["--screen=1".to_string(), r"C:\Videos\a b.mp4".to_string()]);
    }

    #[test]
    fn quoted_program_and_quoted_arguments() {
        let (program, args) = build(r#""C:\Program Files\mpv\mpv.exe" --title="a b" {file}"#, "x.mp4").unwrap();
        assert_eq!(program, r"C:\Program Files\mpv\mpv.exe");
        assert_eq!(args, vec!["--title=a b".to_string(), "x.mp4".to_string()]);
    }

    #[test]
    fn the_target_is_appended_without_a_placeholder() {
        let (program, args) = build("mpv --fs", "x.mp4").unwrap();
        assert_eq!((program.as_str(), args), ("mpv", vec!["--fs".to_string(), "x.mp4".to_string()]));
    }

    #[test]
    fn exe_in_an_argument_does_not_extend_the_program() {
        let (program, args) = build("mpv --script=a.exe {file}", "x.mp4").unwrap();
        assert_eq!((program.as_str(), args.len()), ("mpv", 2));
    }

    #[test]
    fn blank_command_builds_nothing() {
        assert!(build("   ", "x.mp4").is_none());
    }

    #[test]
    fn site_command_wins_and_blank_falls_back_to_global() {
        let global = Players { video: "gv".into(), image: "gi".into() };
        assert_eq!(choose(Kind::Video, " sv ", "si", &global), "sv");
        assert_eq!(choose(Kind::Image, "sv", "", &global), "gi");
        assert_eq!(choose(Kind::Video, "", "", &Players::default()), "");
    }

    #[test]
    fn kind_comes_from_the_extension() {
        assert_eq!(Kind::of(Path::new("a.MP4")), Some(Kind::Video));
        assert_eq!(Kind::of(Path::new("a.jpg")), Some(Kind::Image));
        assert_eq!(Kind::of(Path::new("a.log")), None);
    }
}
