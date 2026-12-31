//! Setup checks for what the configured sites need: ffmpeg, yt-dlp, gallery-dl, a Firefox profile and the bundled plugins.

use super::plugins;
use super::{exepath, hide_window};
use crate::template;
use crate::api::{Notice, Plugin, Site, SiteRules, StreamChecker, ToolNeeds, DEFAULT_EXE, DEFAULT_GALLERY_DL_EXE};
use crate::disabled::SiteSwitch;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;

/// What the setup checks found.
pub struct Report {
    /// Problems the user must fix.
    pub notices: Vec<Notice>,
    /// Log lines about the plugins the sites rely on that are installed.
    pub plugins: Vec<String>,
}

/// Checks the environment against the configured sites and returns what the user must fix.
pub async fn run(sites: Vec<Site>, others: Vec<ToolNeeds>, rules: SiteRules) -> Report {
    let mut notices = Vec::new();
    if !ffmpeg_available(&sites).await {
        notices.push(ffmpeg_notice());
    }
    for (tool, path) in required_tools(&sites, &others) {
        if !tool_found(&path) {
            notices.push(tool_notice(tool, &path));
        }
    }
    if uses_firefox_cookies(&sites) && !has_firefox_profile(&firefox_roots()) {
        notices.push(firefox_notice());
    }
    let (missing, found) = plugin_checks(&expected_plugins(&sites, &others, rules));
    notices.extend(missing);
    Report { notices, plugins: found }
}

/// The bundled plugins the configured sites and the other workloads rely on.
fn expected_plugins(sites: &[Site], others: &[ToolNeeds], rules: SiteRules) -> Vec<&'static Plugin> {
    let own = sites.iter().filter(|s| !s.is_disabled()).filter_map(|s| (rules.live_plugin)(s));
    let mut out: Vec<&'static Plugin> = Vec::new();
    for plugin in own.chain(others.iter().flat_map(|n| n.plugins.iter().copied())) {
        if !out.contains(&plugin) {
            out.push(plugin);
        }
    }
    out
}

/// A notice for each expected plugin that is not installed, and a log line for each that is.
fn plugin_checks(expected: &[&Plugin]) -> (Vec<Notice>, Vec<String>) {
    let (mut notices, mut found) = (Vec::new(), Vec::new());
    for p in expected {
        if plugins::installed(p) {
            found.push(format!("plugin {}: found at {}", p.name, plugins::file(p).display()));
        } else {
            let steps = format!("Without it, {}. {}, then press Re-check.", p.fallback, plugins::fix(p));
            notices.push(Notice { title: format!("Plugin {} is missing", p.name), steps, command: None });
        }
    }
    (notices, found)
}

/// A program the sites run that the user may have to install.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    Ffmpeg,
    YtDlp,
    GalleryDl,
}

impl Tool {
    fn name(self) -> &'static str {
        match self {
            Tool::Ffmpeg => "ffmpeg",
            Tool::YtDlp => "yt-dlp",
            Tool::GalleryDl => "gallery-dl",
        }
    }
}

/// The blank or bare tool paths the enabled sites run; a blank one stands for the default.
/// A path the user typed with folders in it is left to the run-time errors.
fn required_tools(sites: &[Site], others: &[ToolNeeds]) -> Vec<(Tool, String)> {
    let mut out: Vec<(Tool, String)> = Vec::new();
    let mut add = |tool: Tool, typed: &str, default: &str| {
        let typed = typed.trim();
        if typed.contains(['/', '\\']) {
            return;
        }
        let wanted = (tool, if typed.is_empty() { default } else { typed }.to_string());
        if !out.contains(&wanted) {
            out.push(wanted);
        }
    };
    for s in sites.iter().filter(|s| !s.is_disabled()) {
        add(Tool::YtDlp, &s.tools.exe_path, DEFAULT_EXE);
        if s.tools.stream_checker == StreamChecker::GalleryDl {
            add(Tool::GalleryDl, &s.tools.gallery_dl_exe, DEFAULT_GALLERY_DL_EXE);
        }
    }
    for n in others {
        if let Some(path) = &n.yt_dlp {
            add(Tool::YtDlp, path, DEFAULT_EXE);
        }
        if let Some(path) = &n.gallery_dl {
            add(Tool::GalleryDl, path, DEFAULT_GALLERY_DL_EXE);
        }
    }
    out
}

/// True when running `path` would find a program: a bundled or other relative path, else a name on `PATH`.
fn tool_found(path: &str) -> bool {
    let exe = exepath::resolve(path).exe;
    if exe.contains(['/', '\\']) {
        return is_program(Path::new(&exe));
    }
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|v| std::env::split_paths(&v).collect()).unwrap_or_default();
    // Windows also looks for programs in the app's own folder.
    if cfg!(windows) {
        dirs.extend(std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)));
    }
    found_in(&exe, &dirs)
}

fn found_in(name: &str, dirs: &[PathBuf]) -> bool {
    dirs.iter().any(|d| is_program(&d.join(name)))
}

/// True when `path` is a file; Windows also adds `.exe` to a name without an extension.
fn is_program(path: &Path) -> bool {
    path.is_file() || (cfg!(windows) && path.extension().is_none() && path.with_extension("exe").is_file())
}

fn tool_notice(tool: Tool, path: &str) -> Notice {
    let name = tool.name();
    let command = install_command_for(tool);
    let how = match &command {
        Some(_) => "with the command below",
        None => "with your package manager",
    };
    let then = if cfg!(windows) { "restart jj-dlp" } else { "press Re-check" };
    let steps = if path.contains(['/', '\\']) {
        format!(
            "The bundled {name} was not found at {path}. Restore it from the jj-dlp download, or install {name} {how} and enter {name} as the site's {name} path. Then {then}."
        )
    } else if path == name {
        format!("Your sites use {name}. Install it {how}, then {then}.")
    } else {
        format!("Your sites run {path}, which is not on your PATH. Install {name} {how} or correct the site's {name} path, then {then}.")
    };
    Notice { title: format!("{name} was not found"), steps, command }
}

/// The command that installs ffmpeg on this OS, when it is known.
pub fn install_command() -> Option<String> {
    install_command_for(Tool::Ffmpeg)
}

fn install_command_for(tool: Tool) -> Option<String> {
    if cfg!(windows) {
        let id = match tool {
            Tool::Ffmpeg => "Gyan.FFmpeg",
            Tool::YtDlp => "yt-dlp.yt-dlp",
            Tool::GalleryDl => "mikf.gallery-dl",
        };
        Some(format!("winget install --id {id} --exact"))
    } else if cfg!(target_os = "macos") {
        Some(format!("brew install {}", tool.name()))
    } else {
        linux_install_command(&std::fs::read_to_string("/etc/os-release").unwrap_or_default(), tool)
    }
}

/// Picks a package-manager command from the ID and ID_LIKE values of an os-release file.
fn linux_install_command(os_release: &str, tool: Tool) -> Option<String> {
    let mut ids: Vec<String> = Vec::new();
    for line in os_release.lines() {
        if let Some((key, value)) = line.split_once('=') {
            if key == "ID" || key == "ID_LIKE" {
                ids.extend(value.trim_matches(['"', '\'']).split_whitespace().map(str::to_lowercase));
            }
        }
    }
    let (install, fedora) = ids.iter().find_map(|id| match id.as_str() {
        "debian" | "ubuntu" | "linuxmint" | "pop" | "raspbian" => Some(("sudo apt install", false)),
        "fedora" | "rhel" | "centos" | "rocky" | "almalinux" => Some(("sudo dnf install", true)),
        "arch" | "manjaro" | "endeavouros" => Some(("sudo pacman -S", false)),
        "opensuse" | "opensuse-leap" | "opensuse-tumbleweed" | "suse" | "sles" => Some(("sudo zypper install", false)),
        "alpine" => Some(("sudo apk add", false)),
        "void" => Some(("sudo xbps-install", false)),
        _ => None,
    })?;
    let package = if fedora && tool == Tool::Ffmpeg { "ffmpeg-free" } else { tool.name() };
    Some(format!("{install} {package}"))
}

async fn ffmpeg_available(sites: &[Site]) -> bool {
    let sets_location = |s: &Site| s.tools.checker_args.contains("--ffmpeg-location") || s.tools.recorder_args.contains("--ffmpeg-location");
    if sites.iter().any(sets_location) {
        return true;
    }
    if cfg!(windows) && sites.iter().any(|s| ffmpeg_beside_ytdlp(s.exe_or_default())) {
        return true;
    }
    let mut cmd = Command::new("ffmpeg");
    cmd.arg("-version").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true);
    hide_window(&mut cmd);
    matches!(tokio::time::timeout(Duration::from_secs(10), crate::procs::status(&mut cmd, crate::procs::Tool::Ffmpeg, "PREFLIGHT", Default::default())).await, Ok(Ok(s)) if s.success())
}

fn ffmpeg_beside_ytdlp(exe_path: &str) -> bool {
    let exe = exepath::resolve(exe_path).exe;
    Path::new(&exe).parent().is_some_and(|dir| dir.join("ffmpeg.exe").is_file())
}

fn ffmpeg_notice() -> Notice {
    let command = install_command();
    let steps = if cfg!(windows) {
        "Recording needs ffmpeg. Install it with the command below, then restart jj-dlp.".to_string()
    } else if command.is_some() {
        "Recording needs ffmpeg. Install it with the command below, then press Re-check.".to_string()
    } else {
        "Recording needs ffmpeg. Install it with your package manager, then press Re-check.".to_string()
    };
    Notice { title: "ffmpeg was not found".to_string(), steps, command }
}

fn firefox_notice() -> Notice {
    Notice {
        title: "Firefox has no profile yet".to_string(),
        steps: "Your sites read cookies from Firefox. Open Firefox once (log in to the site if you want its cookies), then press Re-check.".to_string(),
        command: None,
    }
}

/// The browser named by `--cookies-from-browser` in the tokens, lowercased.
fn cookies_browser(tokens: &[String]) -> Option<String> {
    let mut it = tokens.iter();
    while let Some(t) = it.next() {
        let value = if t == "--cookies-from-browser" {
            it.next().map(String::as_str)
        } else {
            t.strip_prefix("--cookies-from-browser=")
        };
        if let Some(v) = value {
            return Some(v.to_lowercase());
        }
    }
    None
}

fn uses_firefox_cookies(sites: &[Site]) -> bool {
    sites.iter().any(|s| {
        [s.tools.checker_args.as_str(), s.tools.recorder_args.as_str()]
            .into_iter()
            .any(|args| cookies_browser(&template::tokenize(args)).as_deref() == Some("firefox"))
    })
}

/// Folders where Firefox keeps its profiles on this OS.
fn firefox_roots() -> Vec<PathBuf> {
    let Some(base) = directories::BaseDirs::new() else { return Vec::new() };
    let home = base.home_dir();
    if cfg!(windows) {
        vec![base.config_dir().join("Mozilla").join("Firefox").join("Profiles")]
    } else if cfg!(target_os = "macos") {
        vec![home.join("Library/Application Support/Firefox/Profiles")]
    } else {
        [
            ".mozilla/firefox",
            ".config/mozilla/firefox",
            ".var/app/org.mozilla.firefox/.mozilla/firefox",
            ".var/app/org.mozilla.firefox/config/mozilla/firefox",
            "snap/firefox/common/.mozilla/firefox",
        ]
        .iter()
        .map(|p| home.join(p))
        .collect()
    }
}

fn has_firefox_profile(roots: &[PathBuf]) -> bool {
    roots.iter().any(|r| contains_file(r, "cookies.sqlite", 3))
}

fn contains_file(dir: &Path, name: &str, depth: u32) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else { return false };
    entries.flatten().any(|e| {
        let path = e.path();
        if path.is_dir() {
            depth > 0 && contains_file(&path, name, depth - 1)
        } else {
            e.file_name().to_str() == Some(name)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sites::plugins::{SNAPCHAT_RSC, TIKTOK_FEED, TIKTOK_LIVE};

    fn temp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("jj-preflight-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn only_installed_plugins_are_logged_as_found() {
        let (notices, found) = plugin_checks(&[&TIKTOK_LIVE]);
        assert_eq!(notices.len() + found.len(), 1);
        if let Some(n) = notices.first() {
            assert!(n.title.contains("jj-tiktok-live") && n.steps.contains("Re-check"));
        }
    }

    #[test]
    fn plugins_are_expected_only_where_something_uses_them() {
        assert!(expected_plugins(&[], &[], SiteRules::NONE).is_empty());
        assert!(expected_plugins(&[], &[ToolNeeds::default()], SiteRules::NONE).is_empty());
        let feed = ToolNeeds { plugins: vec![&TIKTOK_FEED], ..Default::default() };
        assert_eq!(expected_plugins(&[], &[feed], SiteRules::NONE), vec![&TIKTOK_FEED]);
        let rsc = ToolNeeds { plugins: vec![&SNAPCHAT_RSC], ..Default::default() };
        assert_eq!(expected_plugins(&[], &[rsc], SiteRules::NONE), vec![&SNAPCHAT_RSC]);
    }

    #[test]
    fn picks_install_command_from_os_release() {
        let cmd = |os: &str| linux_install_command(os, Tool::Ffmpeg);
        assert_eq!(cmd("ID=ubuntu\nID_LIKE=debian\n").as_deref(), Some("sudo apt install ffmpeg"));
        assert_eq!(cmd("ID=linuxmint\nID_LIKE=\"ubuntu debian\"\n").as_deref(), Some("sudo apt install ffmpeg"));
        assert_eq!(cmd("ID=\"fedora\"\n").as_deref(), Some("sudo dnf install ffmpeg-free"));
        assert_eq!(cmd("ID=cachyos\nID_LIKE=arch\n").as_deref(), Some("sudo pacman -S ffmpeg"));
        assert_eq!(cmd("ID=plan9\n"), None);
        assert_eq!(cmd(""), None);
        assert_eq!(linux_install_command("ID=fedora\n", Tool::GalleryDl).as_deref(), Some("sudo dnf install gallery-dl"));
        assert_eq!(linux_install_command("ID=arch\n", Tool::YtDlp).as_deref(), Some("sudo pacman -S yt-dlp"));
    }

    #[test]
    fn requires_only_the_blank_or_bare_tools_in_use() {
        assert!(required_tools(&[], &[]).is_empty());
        let bare = ToolNeeds { gallery_dl: Some("my-gallery-dl".into()), ..Default::default() };
        assert_eq!(required_tools(&[], &[bare]), vec![(Tool::GalleryDl, "my-gallery-dl".to_string())]);
        let typed_path = ToolNeeds { gallery_dl: Some("/opt/gallery-dl".into()), ..Default::default() };
        assert!(required_tools(&[], &[typed_path]).is_empty());
        let blank = ToolNeeds { yt_dlp: Some(String::new()), ..Default::default() };
        assert_eq!(required_tools(&[], &[blank]), vec![(Tool::YtDlp, DEFAULT_EXE.to_string())]);
    }

    #[test]
    fn finds_a_program_in_the_search_folders() {
        let dir = temp("path");
        assert!(!found_in("jj-tool", std::slice::from_ref(&dir)));
        std::fs::write(dir.join(if cfg!(windows) { "jj-tool.exe" } else { "jj-tool" }), b"x").unwrap();
        assert!(found_in("jj-tool", std::slice::from_ref(&dir)));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn reads_cookie_browser_from_args() {
        let t = |s: &str| template::tokenize(s);
        assert_eq!(cookies_browser(&t("--cookies-from-browser Firefox --dump-json {urls}")).as_deref(), Some("firefox"));
        assert_eq!(cookies_browser(&t("--cookies-from-browser=chrome {url}")).as_deref(), Some("chrome"));
        assert_eq!(cookies_browser(&t("--dump-json {urls}")), None);
    }

    #[test]
    fn finds_firefox_cookie_database() {
        let root = temp("ff");
        let missing = root.join("nope");
        let profiles = root.join("firefox");
        std::fs::create_dir_all(profiles.join("abc.default-release")).unwrap();
        assert!(!has_firefox_profile(&[missing.clone(), profiles.clone()]));
        std::fs::write(profiles.join("abc.default-release").join("cookies.sqlite"), b"x").unwrap();
        assert!(has_firefox_profile(&[missing, profiles]));
        let _ = std::fs::remove_dir_all(root);
    }
}
