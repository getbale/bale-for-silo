//! What Bale, the program (native/bale-xbox), is made of on Windows; it calls [`program`] alone.
//!
//! - `drawn_page.rs` has the pages that are drawn (native/bale-ui) and gives them their keys, sizes and focus; `pages/` has the pages'
//!   state machines (native/bale-app) and the one window that they are in.
//! - `player/` is the player as the viewer has it, and `film/` the film itself.
//! - `console/` is what this Xbox can do and what the viewer set in Windows.
//! - `debug_server/` is only in debug builds.
//! - bale_gpu.dll is found and called by `gpu_library.rs`, `gpu_layer.rs` and `gpu_probes.rs`.
//!
//! Elsewhere than on Windows there is only what the tests need.

#![cfg_attr(not(windows), allow(dead_code))]

#[cfg(windows)]
mod app_log;
#[cfg(any(windows, test))]
mod busy;
#[cfg(any(windows, test))]
mod console;
#[cfg(all(windows, feature = "debug-probes"))]
mod debug_server;
#[cfg(windows)]
mod drawn_page;
#[cfg(any(windows, test))]
mod film;
#[cfg(any(windows, test))]
mod gpu_layer;
#[cfg(windows)]
mod gpu_library;
#[cfg(any(all(windows, feature = "debug-probes"), all(test, not(windows))))]
mod gpu_probes;
#[cfg(windows)]
mod pages;
#[cfg(windows)]
mod player;
#[cfg(windows)]
pub mod program;

/// What became of a key. The debug server's history has it as a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    /// Not one of the page's keys.
    NotHandled = 0,
    /// The page's, edges included, so that nothing else moves the focus for it.
    Handled = 1,
    /// Up at the top of the page: the host may take focus.
    LeaveUp = 2,
    /// Back with nothing left to go back to on the page: the host goes back.
    LeaveBack = 3,
    /// Select on the page's Back: the host goes back, as for the Back key.
    GoBack = 4,
}
