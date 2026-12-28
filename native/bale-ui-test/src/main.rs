//! Bale's Home page as a plain UWP CoreWindow app: see README.md.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod app;
#[cfg(all(windows, feature = "debug-server"))]
mod debug;
#[cfg(all(windows, feature = "debug-server"))]
#[allow(
    non_snake_case,
    non_upper_case_globals,
    non_camel_case_types,
    dead_code,
    clippy::all,
    clippy::undocumented_unsafe_blocks
)]
#[path = "../../bale-core/src/ffmpeginteropx_bindings.rs"]
mod ffmpeginteropx_bindings;
#[cfg(all(windows, feature = "debug-server"))]
mod film;

#[cfg(windows)]
fn main() {
    use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
    bale_ui::log::install_panic_hook(|_| {});
    // SAFETY: the main thread's first call into the Windows Runtime, which it uses until the process ends.
    let started = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
    if let Err(error) = started.and_then(|()| app::run()) {
        bale_ui::log::write(&format!("the app failed: {error}"));
    }
    bale_ui::win::end_process(0);
}

#[cfg(not(windows))]
fn main() {
    eprintln!("bale-ui-test runs on Windows and Xbox only; build.sh makes its package.");
}
