//! Optional timing log: start with --perf to write slow operations, counts and GUI stall diagnostics to perf.log in the config folder.

use crate::{persist, settings};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, Once, OnceLock};
use std::time::{Duration, Instant};

const REPORT_EVERY: Duration = Duration::from_secs(5);

static ENABLED: AtomicBool = AtomicBool::new(false);

/// Turns timing on; called when the app is started with --perf.
pub fn enable() {
    ENABLED.store(true, Ordering::Relaxed);
}

/// True when timing was turned on with --perf.
pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// Appends one timestamped line to perf.log.
pub fn note(text: &str) {
    if enabled() {
        let line = format!("{}  {text}\n", crate::engine::logfile::stamp());
        persist::append_line(settings::config_dir().join("perf.log"), line, u64::MAX, persist::Over::Empty);
    }
}

/// Logs its label and duration when dropped, if it lived at least `limit`.
pub struct Timer {
    label: &'static str,
    start: Option<Instant>,
    limit: Duration,
}

/// Starts a timer that reports operations slower than `limit_ms`.
pub fn timer(label: &'static str, limit_ms: u64) -> Timer {
    Timer { label, start: enabled().then(Instant::now), limit: Duration::from_millis(limit_ms) }
}

impl Drop for Timer {
    fn drop(&mut self) {
        if let Some(start) = self.start {
            let took = start.elapsed();
            if took >= self.limit {
                note(&format!("slow {}: {} ms", self.label, took.as_millis()));
            }
        }
    }
}

struct Counts {
    since: Instant,
    map: HashMap<&'static str, u64>,
}

static COUNTS: Mutex<Option<Counts>> = Mutex::new(None);

/// Counts one occurrence of `label` and logs the totals every few seconds.
pub fn count(label: &'static str) {
    if !enabled() {
        return;
    }
    let mut guard = COUNTS.lock().unwrap();
    let counts = guard.get_or_insert_with(|| Counts { since: Instant::now(), map: HashMap::new() });
    *counts.map.entry(label).or_default() += 1;
    if counts.since.elapsed() >= REPORT_EVERY {
        let mut items: Vec<String> = counts.map.drain().map(|(k, v)| format!("{k}={v}")).collect();
        items.sort();
        let secs = counts.since.elapsed().as_secs();
        counts.since = Instant::now();
        drop(guard);
        note(&format!("counts over {secs}s: {}", items.join(" ")));
    }
}

const STALL: Duration = Duration::from_millis(1500);

static BEAT: Mutex<Option<Instant>> = Mutex::new(None);
static BEAT_CPU: AtomicU64 = AtomicU64::new(u64::MAX);
static BEAT_UPDATES: AtomicU64 = AtomicU64::new(0);
static BEAT_VIEWS: AtomicU64 = AtomicU64::new(0);
static UPDATES: AtomicU64 = AtomicU64::new(0);
static VIEWS: AtomicU64 = AtomicU64::new(0);
static WATCHDOG: Once = Once::new();
static CONTEXT: Mutex<String> = Mutex::new(String::new());

struct Phase {
    name: &'static str,
    since: Instant,
}

static PHASE: Mutex<Option<Phase>> = Mutex::new(None);

/// Marks the UI thread as inside an update or view until dropped.
pub struct PhaseGuard(bool);

fn enter(name: &'static str, counter: &AtomicU64) -> PhaseGuard {
    if !enabled() {
        return PhaseGuard(false);
    }
    counter.fetch_add(1, Ordering::Relaxed);
    *PHASE.lock().unwrap() = Some(Phase { name, since: Instant::now() });
    PhaseGuard(true)
}

static START: OnceLock<Instant> = OnceLock::new();
static STREAM_RECEIVED: AtomicU64 = AtomicU64::new(0);
static STREAM_SENT: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> u64 {
    START.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}

fn ago(stamp: &AtomicU64) -> String {
    match stamp.load(Ordering::Relaxed) {
        0 => "never".to_string(),
        t => format!("{} ms ago", now_ms().saturating_sub(t)),
    }
}

/// Notes that the engine stream took a batch of events from the policy layer.
pub fn stream_received() {
    if enabled() {
        STREAM_RECEIVED.store(now_ms(), Ordering::Relaxed);
    }
}

/// Notes that the engine stream handed a batch to the window.
pub fn stream_sent() {
    if enabled() {
        STREAM_SENT.store(now_ms(), Ordering::Relaxed);
    }
}

/// Marks the UI thread as handling a message labelled `name`.
pub fn update_phase(name: &'static str) -> PhaseGuard {
    enter(name, &UPDATES)
}

/// Marks the UI thread as building the view labelled `name`.
pub fn view_phase(name: &'static str) -> PhaseGuard {
    enter(name, &VIEWS)
}

impl Drop for PhaseGuard {
    fn drop(&mut self) {
        if self.0 {
            *PHASE.lock().unwrap() = Some(Phase { name: "idle", since: Instant::now() });
        }
    }
}

/// Stores a one-line summary of what the window shows, repeated in stall reports.
pub fn set_context(text: String) {
    if enabled() {
        *CONTEXT.lock().unwrap() = text;
    }
}

#[cfg(all(windows, target_arch = "x86_64"))]
mod stack {
    use std::ffi::c_void;
    use std::sync::Once;
    use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
    use windows_sys::Win32::Foundation::HMODULE;
    use windows_sys::Win32::System::Diagnostics::Debug::{CONTEXT, ReadProcessMemory, SYMBOL_INFO, SymFromAddr, SymInitialize, SymSetOptions};
    use windows_sys::Win32::System::LibraryLoader::{GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleFileNameW, GetModuleHandleExW};
    use windows_sys::Win32::System::Memory::{MEMORY_BASIC_INFORMATION, VirtualQuery};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetCurrentThreadId, OpenThread, ResumeThread, SuspendThread};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GUITHREADINFO, GetGUIThreadInfo};

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetThreadContext(thread: *mut c_void, context: *mut CONTEXT) -> i32;
    }

    const WORDS: usize = 4096;
    const MAX_FRAMES: usize = 40;
    static UI_THREAD: AtomicUsize = AtomicUsize::new(0);
    static UI_THREAD_ID: AtomicU32 = AtomicU32::new(0);
    static SYMBOLS: Once = Once::new();

    /// Remembers the calling thread so the watchdog can sample its stack later.
    pub fn register_ui_thread() {
        let handle = unsafe { OpenThread(0x0002 | 0x0008 | 0x0800, 0, GetCurrentThreadId()) };
        UI_THREAD.store(handle as usize, Ordering::Relaxed);
        UI_THREAD_ID.store(unsafe { GetCurrentThreadId() }, Ordering::Relaxed);
    }

    /// Says whether the registered thread is inside a window move/resize or menu loop.
    pub fn modal_state() -> Option<String> {
        let id = UI_THREAD_ID.load(Ordering::Relaxed);
        if id == 0 {
            return None;
        }
        let mut info: GUITHREADINFO = unsafe { std::mem::zeroed() };
        info.cbSize = std::mem::size_of::<GUITHREADINFO>() as u32;
        if unsafe { GetGUIThreadInfo(id, &mut info) } == 0 {
            return None;
        }
        let flags = info.flags;
        let names: Vec<&str> = [(0x2, "move/size"), (0x4, "menu"), (0x8, "system menu"), (0x10, "popup menu")].iter().filter(|(bit, _)| flags & bit != 0).map(|(_, n)| *n).collect();
        Some(if names.is_empty() { "none".to_string() } else { names.join("+") })
    }

    /// Looks up the function name nearest below `addr` through dbghelp (needs the .pdb next to the exe for jj-dlp frames).
    fn symbol(addr: u64) -> Option<(String, u64)> {
        #[repr(C)]
        struct Buf {
            info: SYMBOL_INFO,
            name: [u8; 256],
        }
        unsafe {
            let process = GetCurrentProcess();
            SYMBOLS.call_once(|| {
                SymSetOptions(0x2 | 0x4);
                SymInitialize(process, std::ptr::null(), 1);
            });
            let mut buf: Buf = std::mem::zeroed();
            buf.info.SizeOfStruct = std::mem::size_of::<SYMBOL_INFO>() as u32;
            buf.info.MaxNameLen = 255;
            let mut disp = 0u64;
            if SymFromAddr(process, addr, &mut disp, &mut buf.info) == 0 {
                return None;
            }
            let name = std::ffi::CStr::from_ptr(buf.info.Name.as_ptr() as *const std::ffi::c_char).to_string_lossy();
            Some((name.chars().take(110).collect(), disp))
        }
    }

    /// Names the code locations on the registered thread's stack, innermost first.
    pub fn sample() -> Option<String> {
        let handle = UI_THREAD.load(Ordering::Relaxed) as *mut c_void;
        if handle.is_null() {
            return None;
        }
        let mut words = [0u64; WORDS];
        let mut got = 0usize;
        let mut rip = 0u64;
        // Nothing may allocate or lock while the thread is suspended, or it could deadlock on the heap.
        unsafe {
            let mut ctx: CONTEXT = std::mem::zeroed();
            ctx.ContextFlags = 0x0010_0001;
            if SuspendThread(handle) == u32::MAX {
                return None;
            }
            if GetThreadContext(handle, &mut ctx) != 0 {
                rip = ctx.Rip;
                let mut read = 0usize;
                ReadProcessMemory(GetCurrentProcess(), ctx.Rsp as *const c_void, words.as_mut_ptr() as *mut c_void, WORDS * 8, &mut read);
                got = read / 8;
            }
            ResumeThread(handle);
        }
        let mut frames: Vec<String> = Vec::new();
        if let Some(at) = resolve(rip) {
            frames.push(format!("at {at}"));
        }
        for &w in &words[..got] {
            if frames.len() >= MAX_FRAMES {
                break;
            }
            if let Some(f) = resolve(w) {
                if frames.last() != Some(&f) {
                    frames.push(f);
                }
            }
        }
        (!frames.is_empty()).then(|| frames.join(" <- "))
    }

    /// Turns an address inside executable module code into `module+offset`.
    fn resolve(addr: u64) -> Option<String> {
        if addr < 0x10000 {
            return None;
        }
        unsafe {
            let mut mbi: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
            if VirtualQuery(addr as *const c_void, &mut mbi, std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) == 0 {
                return None;
            }
            if mbi.State != 0x1000 || mbi.Protect & 0xF0 == 0 {
                return None;
            }
            let mut module: HMODULE = std::ptr::null_mut();
            let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
            if GetModuleHandleExW(flags, addr as *const u16, &mut module) == 0 {
                return None;
            }
            let mut name = [0u16; 260];
            let len = (GetModuleFileNameW(module, name.as_mut_ptr(), 260) as usize).min(260);
            let full = String::from_utf16_lossy(&name[..len]);
            let base = full.rsplit(['\\', '/']).next().unwrap_or(&full);
            match symbol(addr) {
                Some((name, disp)) => Some(format!("{base}!{name}+{disp:#x}")),
                None => Some(format!("{base}+{:#x}", addr - module as usize as u64)),
            }
        }
    }
}

#[cfg(not(all(windows, target_arch = "x86_64")))]
mod stack {
    pub fn register_ui_thread() {}
    pub fn sample() -> Option<String> {
        None
    }
    pub fn modal_state() -> Option<String> {
        None
    }
}

/// CPU time used so far by the calling thread, in milliseconds.
#[cfg(windows)]
fn thread_cpu_ms() -> Option<u64> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentThread, GetThreadTimes};
    let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
    let ok = unsafe { GetThreadTimes(GetCurrentThread(), &mut created, &mut exited, &mut kernel, &mut user) };
    let ms = |f: FILETIME| (((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64) / 10_000;
    (ok != 0).then(|| ms(kernel) + ms(user))
}

/// CPU time used so far by the calling thread, in milliseconds.
#[cfg(unix)]
fn thread_cpu_ms() -> Option<u64> {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    let ok = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut ts) };
    (ok == 0).then(|| ts.tv_sec as u64 * 1000 + ts.tv_nsec as u64 / 1_000_000)
}

#[cfg(not(any(unix, windows)))]
fn thread_cpu_ms() -> Option<u64> {
    None
}

/// Called once per GUI tick; logs when the gap since the previous tick shows the UI thread was stalled.
pub fn heartbeat() {
    if !enabled() {
        return;
    }
    WATCHDOG.call_once(|| {
        stack::register_ui_thread();
        let _ = std::thread::Builder::new().name("perf-watchdog".into()).spawn(watchdog);
    });
    let now = Instant::now();
    let prev = BEAT.lock().unwrap().replace(now);
    let cpu = thread_cpu_ms();
    let prev_cpu = BEAT_CPU.swap(cpu.unwrap_or(u64::MAX), Ordering::Relaxed);
    BEAT_UPDATES.store(UPDATES.load(Ordering::Relaxed), Ordering::Relaxed);
    BEAT_VIEWS.store(VIEWS.load(Ordering::Relaxed), Ordering::Relaxed);
    if let Some(prev) = prev {
        let gap = now.duration_since(prev);
        if gap >= STALL {
            let cpu_note = match cpu {
                Some(c) if prev_cpu != u64::MAX => format!(" (ui thread used {} ms cpu)", c.saturating_sub(prev_cpu)),
                _ => String::new(),
            };
            note(&format!("gui stalled: {} ms between 1 s ticks{cpu_note}", gap.as_millis()));
        }
    }
}

/// Background thread that reports, while a stall is still happening, what the UI thread was last doing.
fn watchdog() {
    let mut reported: Option<Instant> = None;
    loop {
        std::thread::sleep(Duration::from_millis(500));
        let Some(beat) = *BEAT.lock().unwrap() else { continue };
        let gap = beat.elapsed();
        if gap < STALL {
            reported = None;
            continue;
        }
        if reported.is_some_and(|r| r.elapsed() < Duration::from_secs(1)) {
            continue;
        }
        reported = Some(Instant::now());
        let sampled = stack::sample();
        let modal = stack::modal_state().unwrap_or_else(|| "unknown".to_string());
        let phase = match &*PHASE.lock().unwrap() {
            Some(p) if p.name == "idle" => format!("idle (outside update/view) for {} ms", p.since.elapsed().as_millis()),
            Some(p) => format!("inside {} for {} ms", p.name, p.since.elapsed().as_millis()),
            None => "unknown".to_string(),
        };
        let updates = UPDATES.load(Ordering::Relaxed).saturating_sub(BEAT_UPDATES.load(Ordering::Relaxed));
        let views = VIEWS.load(Ordering::Relaxed).saturating_sub(BEAT_VIEWS.load(Ordering::Relaxed));
        let context = CONTEXT.lock().unwrap().clone();
        note(&format!(
            "gui stall in progress: no tick for {} ms; ui thread {phase}; since last tick: updates={updates} views={views}; modal loop={modal}; engine stream received {} / delivered {}; {context}",
            gap.as_millis(),
            ago(&STREAM_RECEIVED),
            ago(&STREAM_SENT)
        ));
        if let Some(frames) = sampled {
            note(&format!("gui stall stack (innermost first): {frames}"));
        }
    }
}

/// Runs forever on the async executor, logging when a 100 ms sleep wakes up late.
pub async fn probe_executor() {
    let step = Duration::from_millis(100);
    loop {
        count("probe.executor_100ms");
        let start = Instant::now();
        tokio::time::sleep(step).await;
        let lag = start.elapsed().saturating_sub(step);
        if lag >= Duration::from_millis(300) {
            note(&format!("executor lag: {} ms", lag.as_millis()));
        }
    }
}
