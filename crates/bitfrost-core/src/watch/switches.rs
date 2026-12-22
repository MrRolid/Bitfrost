//! Detectors switched off while the program runs (Settings → Detectors).
//!
//! One set for the process: it reaches a running capture, replay or demo
//! at once, whichever thread its Watcher lives on. `[watch] disable` of
//! the config is separate ([`super::WatchConfig::disabled`]).

use std::sync::atomic::{AtomicU32, Ordering};

use super::Detector;

static OFF: AtomicU32 = AtomicU32::new(0);

#[inline]
pub fn is_off(d: Detector) -> bool {
    OFF.load(Ordering::Relaxed) & (1 << d.index()) != 0
}

/// Replace the set of switched-off detectors.
pub fn set_off(off: &[Detector]) {
    let bits = off.iter().fold(0, |b, d| b | 1 << d.index());
    OFF.store(bits, Ordering::Relaxed);
}
