//! The memory that films use, and leave behind.

use bale_native::program::films;

use crate::log;
use crate::window::window;

/// What nobody uses goes back to the system, unless a player is there. `why` is for the log.
pub fn release_idle(why: &str) {
    if !window().is_some_and(|window| window.resources.borrow().is_idle()) {
        return;
    }
    let hr = films::trim();
    if hr < 0 {
        log::write(&format!("player: idle trim hr=0x{hr:08X}"));
    }
    note(why, hr);
}

#[cfg(feature = "debug-probes")]
fn note(why: &str, hr: i32) {
    films::note_idle_release();
    let (trimmed, devices) = films::counts().unwrap_or_default();
    log::write(&format!(
        "player resources: {why} idle-release=zc,driver-caches trim_hr=0x{hr:08X} trimmed={trimmed} owned_d3d11={devices}"
    ));
}

#[cfg(not(feature = "debug-probes"))]
fn note(_why: &str, _hr: i32) {}
