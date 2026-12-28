#![cfg_attr(all(not(debug_assertions), windows), windows_subsystem = "windows")]

mod changelog;
mod crash;
#[cfg(test)]
mod architecture_tests;
// Kept under the same names so that `crate::delay` and the others still resolve.
use jj_core::{checkqueue, delay, disks, experimental, logwords, netinfo, partname, password};
use jj_model as api;
use jj_model::reset_rules;
use jj_foundation::{disabled, logfile, perf, persist, settings, sites, template};
use jj_engine as engine;
mod filemgr;
mod gui;
mod instance;
mod layout;
mod livestreams;
mod notify;
mod outpath;
mod policy;
mod posts;
mod prefs;
mod resets;
#[cfg(all(test, unix))]
use jj_foundation::testutil;
mod uilog;
mod watcher;
mod web;

use tokio::sync::mpsc::UnboundedReceiver;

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

const USAGE: &str = "Usage: jj-dlp [--config-dir=<path>] [--perf] [--experimental] [--backend=<name>] [--no-watcher] [--no-gui | --engine-only | --update [--rc]]\n  --config-dir  keep config, logs and the instance lock in <path>, so several instances can run\n  --perf        write slow-operation timings to perf.log in the config folder\n  --experimental show features that are still hidden from the main UI\n  --backend     draw with dx12, vulkan, gl or software instead of the automatic choice\n  --no-watcher  run the app directly, without the watcher that relaunches it after a crash\n  (default)     engine + policy + GUI\n  --no-gui      engine + policy, no window\n  --engine-only engine only, reads the config files at launch\n  --update      install the latest release and exit (--rc includes release candidates)";

enum Mode {
    Gui,
    NoGui,
    EngineOnly,
    Update(bool),
}

/// Adds Homebrew's folders to the end of `PATH`, which apps opened from Finder do not get, so that
/// yt-dlp, gallery-dl and ffmpeg are found. Call before any other thread starts.
#[cfg(target_os = "macos")]
fn add_homebrew_to_path() {
    let current = std::env::var_os("PATH").unwrap_or_else(|| "/usr/bin:/bin:/usr/sbin:/sbin".into());
    let mut dirs: Vec<std::path::PathBuf> = std::env::split_paths(&current).collect();
    for dir in ["/opt/homebrew/bin", "/usr/local/bin"].map(std::path::PathBuf::from) {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    if let Ok(joined) = std::env::join_paths(dirs) {
        // Safe here: nothing else has started, so no other thread reads the environment yet.
        unsafe { std::env::set_var("PATH", joined) };
    }
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(windows)]
    if let [flag, pid] = args.as_slice() {
        if flag.as_str() == "--send-ctrl-c" {
            std::process::exit(engine::send_ctrl_c(pid.parse().unwrap_or(0)));
        }
    }
    if let Some(i) = args.iter().position(|a| a.starts_with("--config-dir=")) {
        let value = args.remove(i).trim_start_matches("--config-dir=").to_string();
        if value.is_empty() {
            attach_console();
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
        let dir = std::path::PathBuf::from(value);
        settings::set_config_dir(std::path::absolute(&dir).unwrap_or(dir));
    }
    #[cfg(target_os = "macos")]
    add_homebrew_to_path();
    crash::install();
    disabled::init();
    if let Some(i) = args.iter().position(|a| a.starts_with("--backend=")) {
        let value = args.remove(i).trim_start_matches("--backend=").to_string();
        // Safe here: nothing else has started, so no other thread reads the environment yet.
        match value.as_str() {
            "dx12" | "vulkan" | "gl" => unsafe { std::env::set_var("WGPU_BACKEND", &value) },
            "software" => unsafe { std::env::set_var("ICED_BACKEND", "tiny-skia") },
            _ => {
                attach_console();
                eprintln!("{USAGE}");
                std::process::exit(2);
            }
        }
    }
    if let Some(i) = args.iter().position(|a| a == "--perf") {
        args.remove(i);
        perf::enable();
    }
    if let Some(i) = args.iter().position(|a| a == "--experimental") {
        args.remove(i);
        experimental::enable();
    }
    let mut watch = true;
    if let Some(i) = args.iter().position(|a| a == "--no-watcher") {
        args.remove(i);
        watch = false;
    }
    let mode = match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        [] => Mode::Gui,
        ["--no-gui"] => Mode::NoGui,
        ["--engine-only"] => Mode::EngineOnly,
        ["--update"] => Mode::Update(false),
        ["--update", "--rc"] | ["--rc", "--update"] => Mode::Update(true),
        ["-h" | "--help"] => {
            attach_console();
            println!("{USAGE}");
            return;
        }
        _ => {
            attach_console();
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
    };
    if watch && !watcher::is_child() && matches!(mode, Mode::Gui | Mode::NoGui | Mode::EngineOnly) {
        std::process::exit(watcher::run(matches!(mode, Mode::Gui)));
    }
    let _instance = if matches!(mode, Mode::Update(_)) {
        None
    } else {
        let lock = if std::env::var_os(instance::RELAUNCH_ENV).is_some() || watcher::is_child() {
            instance::acquire_waiting(std::time::Duration::from_secs(15))
        } else {
            instance::acquire()
        };
        match lock {
            Ok(lock) => Some(lock),
            Err(instance::AlreadyRunning) => {
                if matches!(mode, Mode::Gui) {
                    instance::show_running_dialog();
                } else {
                    attach_console();
                    eprintln!("{}", instance::MESSAGE);
                }
                std::process::exit(if watcher::is_child() { watcher::EXIT_ALREADY_RUNNING } else { 1 });
            }
        }
    };
    if !matches!(mode, Mode::Update(_)) {
        policy::update::cleanup_stale();
        resets::run();
        engine::rates::init();
        if matches!(mode, Mode::Gui) {
            changelog::init();
        }
        let reaped = engine::pidfile::reap();
        if reaped > 0 {
            let msg = format!("Stopped {reaped} recorder process(es) left running by the previous session.");
            crash::note(&msg);
            uilog::append(&msg);
        }
    }
    let tracked = !matches!(mode, Mode::Update(_));
    if tracked {
        crash::start_session();
        watcher::announce_restart();
        watcher::guard_watcher();
        // Make sure the startup lines are saved before the Log tab reads its history.
        persist::flush();
    }
    let mut gui_failed = false;
    match mode {
        Mode::Gui => gui_failed = !run_gui(),
        Mode::NoGui => run_no_gui(),
        Mode::EngineOnly => run_engine_only(),
        Mode::Update(rc) => run_update(rc),
    }
    if tracked {
        crash::end_session();
    }
    if gui_failed && watcher::is_child() {
        std::process::exit(watcher::EXIT_GUI_ERROR);
    }
}

/// Runs the GUI; returns false if it ended with an error.
fn run_gui() -> bool {
    let policy = policy::start(web::host, resets::take_log());
    gui::install_event_stream(policy.events);
    let mut ok = true;
    if let Err(e) = gui::run(policy.client.clone()) {
        eprintln!("GUI error: {e}");
        crash::note(&format!("GUI error: {e}"));
        ok = false;
    }
    // Stop recorders gracefully before exiting.
    policy.client.send(policy::PolicyCommand::Shutdown);
    let _ = policy.thread.join();
    ok
}

fn run_no_gui() {
    attach_console();
    let policy = policy::start(web::host, resets::take_log());
    let client = policy.client.clone();
    drive(
        policy.events,
        |ev| match ev {
            policy::PolicyEvent::Engine(api::Event::Log(m)) | policy::PolicyEvent::Log(m) => println!("{m}"),
            policy::PolicyEvent::Update(policy::UpdateEvent::Available { version, is_rc }) => {
                let kind = if is_rc { " (release candidate)" } else { "" };
                println!("Update available: v{version}{kind}. Run `jj-dlp --update` to install it.");
            }
            _ => {}
        },
        move || client.send(policy::PolicyCommand::Shutdown),
        policy.thread,
    );
}

fn run_update(rc: bool) {
    attach_console();
    std::process::exit(policy::update::run_cli(rc));
}

fn run_engine_only() {
    attach_console();
    for line in resets::take_log() {
        println!("{line}");
    }
    let engine = engine::start(api::Control::Autonomous, posts::tool_needs_from_disk);
    let client = engine.client.clone();
    drive(
        engine.events,
        |ev| {
            if let api::Event::Log(m) = ev {
                println!("{m}");
            }
        },
        move || client.send(api::Command::Shutdown),
        engine.thread,
    );
    persist::flush();
}

/// Handles events until `thread` ends; the first Ctrl-C calls `on_interrupt`.
fn drive<T>(
    mut rx: UnboundedReceiver<T>,
    mut on_event: impl FnMut(T),
    on_interrupt: impl Fn(),
    thread: std::thread::JoinHandle<()>,
) {
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("tokio runtime");
    rt.block_on(async {
        let mut interrupted = false;
        let mut finished = tokio::task::spawn_blocking(move || {
            let _ = thread.join();
        });
        loop {
            tokio::select! {
                ev = rx.recv() => match ev {
                    Some(ev) => on_event(ev),
                    None => break,
                },
                _ = &mut finished => break,
                _ = tokio::signal::ctrl_c(), if !interrupted => {
                    interrupted = true;
                    println!("shutting down...");
                    on_interrupt();
                }
            }
        }
        while let Ok(ev) = rx.try_recv() {
            on_event(ev);
        }
    });
}

/// Attaches to the parent console so headless output shows in the terminal on Windows.
fn attach_console() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}
