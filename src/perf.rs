//! Optional timing log: start with --perf to write slow operations, counts and GUI stall diagnostics to perf.log in the config folder.

use crate::{persist, settings};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, Once};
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
        if reported.is_some_and(|r| r.elapsed() < Duration::from_secs(3)) {
            continue;
        }
        reported = Some(Instant::now());
        let phase = match &*PHASE.lock().unwrap() {
            Some(p) if p.name == "idle" => format!("idle (outside update/view) for {} ms", p.since.elapsed().as_millis()),
            Some(p) => format!("inside {} for {} ms", p.name, p.since.elapsed().as_millis()),
            None => "unknown".to_string(),
        };
        let updates = UPDATES.load(Ordering::Relaxed).saturating_sub(BEAT_UPDATES.load(Ordering::Relaxed));
        let views = VIEWS.load(Ordering::Relaxed).saturating_sub(BEAT_VIEWS.load(Ordering::Relaxed));
        let context = CONTEXT.lock().unwrap().clone();
        note(&format!(
            "gui stall in progress: no tick for {} ms; ui thread {phase}; since last tick: updates={updates} views={views}; {context}",
            gap.as_millis()
        ));
    }
}

/// Runs forever on the async executor, logging when a 100 ms sleep wakes up late.
pub async fn probe_executor() {
    let step = Duration::from_millis(100);
    loop {
        let start = Instant::now();
        tokio::time::sleep(step).await;
        let lag = start.elapsed().saturating_sub(step);
        if lag >= Duration::from_millis(300) {
            note(&format!("executor lag: {} ms", lag.as_millis()));
        }
    }
}
