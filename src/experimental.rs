//! The `--experimental` switch that unlocks features still hidden from the main UI.

use std::sync::atomic::{AtomicBool, Ordering};

static ON: AtomicBool = AtomicBool::new(false);

/// Turns experimental features on for this run.
pub fn enable() {
    ON.store(true, Ordering::Relaxed);
}

/// True when the app was started with `--experimental`.
#[allow(dead_code)]
pub fn enabled() -> bool {
    ON.load(Ordering::Relaxed)
}
