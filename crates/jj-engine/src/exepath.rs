//! Resolves a site's yt-dlp path against the app's location and fixes the executable bit.

use std::path::{Path, PathBuf};

/// How many directories above the app's own folder are searched.
const MAX_PARENTS: usize = 3;

/// A resolved executable path plus an optional message for the Log tab.
pub struct Resolved {
    pub exe: String,
    pub note: Option<String>,
}

/// The folders searched for `bin`: the app's folder, its parents and the working folder.
fn bases() -> Vec<PathBuf> {
    let mut bases: Vec<PathBuf> = Vec::new();
    if let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)) {
        bases.extend(dir.ancestors().take(MAX_PARENTS + 1).map(Path::to_path_buf));
    }
    if let Ok(cwd) = std::env::current_dir() {
        bases.push(cwd);
    }
    bases
}

/// Resolves a relative path containing a separator; other values are returned unchanged.
pub fn resolve(raw: &str) -> Resolved {
    resolve_in(raw, &bases())
}

/// The bundled `bin/<tool>/<os>` folder of this platform (`windows`, `linux` or `macos`).
pub fn bundled_dir(tool: &str) -> String {
    bundled_dir_in(tool, &bases())
}

fn bundled_dir_in(tool: &str, bases: &[PathBuf]) -> String {
    let os = if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "macos" } else { "linux" };
    let rel: PathBuf = ["bin", tool, os].iter().collect();
    let found = bases.iter().map(|b| b.join(&rel)).find(|p| p.is_dir());
    found.unwrap_or(rel).to_string_lossy().into_owned()
}

fn resolve_in(raw: &str, bases: &[PathBuf]) -> Resolved {
    let raw = raw.trim();
    let unchanged = || Resolved { exe: raw.to_string(), note: None };
    if !raw.contains(['/', '\\']) || Path::new(raw).is_absolute() {
        return unchanged();
    }
    let rel: PathBuf = raw.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
    match bases.iter().map(|b| b.join(&rel)).find(|p| p.is_file()) {
        Some(found) => Resolved { note: ensure_executable(&found), exe: found.to_string_lossy().into_owned() },
        None => unchanged(),
    }
}

/// Adds execute permission wherever read is granted; returns a message if it changed anything.
#[cfg(unix)]
fn ensure_executable(path: &Path) -> Option<String> {
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(path).ok()?.permissions().mode();
    let new_mode = mode | ((mode & 0o444) >> 2);
    if new_mode == mode {
        return None;
    }
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(new_mode)).ok()?;
    Some(format!("set executable bit on {}", path.display()))
}

#[cfg(not(unix))]
fn ensure_executable(_path: &Path) -> Option<String> {
    None
}

/// Replaces `{yt_dlp_dir}` in each argument with the bundled yt-dlp folder.
pub fn expand_yt_dlp_dir(args: Vec<String>) -> Vec<String> {
    if !args.iter().any(|a| a.contains("{yt_dlp_dir}")) {
        return args;
    }
    let dir = bundled_dir("yt-dlp");
    args.into_iter().map(|a| a.replace("{yt_dlp_dir}", &dir)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("jj-exepath-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn bare_and_absolute_paths_are_unchanged() {
        let abs = std::env::temp_dir().join("yt-dlp");
        let abs = abs.to_string_lossy().into_owned();
        assert_eq!(resolve_in(" yt-dlp ", &[]).exe, "yt-dlp");
        assert_eq!(resolve_in(&abs, &[]).exe, abs);
    }

    #[test]
    fn finds_file_in_later_base_with_mixed_separators() {
        let (a, b) = (temp("a"), temp("b"));
        let file = b.join("bin").join("yt-dlp").join("windows").join("yt-dlp.exe");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, b"x").unwrap();
        let r = resolve_in(r"bin\yt-dlp/windows/yt-dlp.exe", &[a.clone(), b.clone()]);
        assert_eq!(PathBuf::from(r.exe), file);
        let _ = std::fs::remove_dir_all(a);
        let _ = std::fs::remove_dir_all(b);
    }

    #[test]
    fn bundled_dir_is_found_in_a_later_base_or_stays_relative() {
        let (a, b) = (temp("bd-a"), temp("bd-b"));
        let os = if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "macos" } else { "linux" };
        let dir = b.join("bin").join("yt-dlp").join(os);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(PathBuf::from(bundled_dir_in("yt-dlp", &[a.clone(), b.clone()])), dir);
        assert_eq!(PathBuf::from(bundled_dir_in("yt-dlp", &[a.clone()])), PathBuf::from("bin").join("yt-dlp").join(os));
        let _ = std::fs::remove_dir_all(a);
        let _ = std::fs::remove_dir_all(b);
    }

    #[test]
    fn missing_file_falls_back_to_original() {
        let a = temp("missing");
        let r = resolve_in(r"bin\yt-dlp\nope\yt-dlp.exe", &[a.clone()]);
        assert_eq!(r.exe, r"bin\yt-dlp\nope\yt-dlp.exe");
        assert!(r.note.is_none());
        let _ = std::fs::remove_dir_all(a);
    }

    #[cfg(unix)]
    #[test]
    fn sets_executable_bit_once() {
        use std::os::unix::fs::PermissionsExt;
        let a = temp("chmod");
        let file = a.join("bin").join("yt-dlp").join("linux").join("yt-dlp_linux");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, b"x").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        let first = resolve_in("bin/yt-dlp/linux/yt-dlp_linux", &[a.clone()]);
        assert!(first.note.unwrap().contains("set executable bit"));
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o755);
        assert!(resolve_in("bin/yt-dlp/linux/yt-dlp_linux", &[a.clone()]).note.is_none());
        let _ = std::fs::remove_dir_all(a);
    }

    #[test]
    fn yt_dlp_dir_is_replaced_only_where_present() {
        let args = expand_yt_dlp_dir(vec!["--plugin-dirs".into(), "{yt_dlp_dir}/yt-dlp-custom".into(), "u".into()]);
        assert_eq!(args[0], "--plugin-dirs");
        assert!(args[1].ends_with("/yt-dlp-custom") && !args[1].contains('{'));
        assert_eq!(args[2], "u");
        assert_eq!(expand_yt_dlp_dir(vec!["--a".into()]), vec!["--a"]);
    }
}
