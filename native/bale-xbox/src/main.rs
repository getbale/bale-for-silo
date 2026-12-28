//! Bale as a program in Rust: README.md.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod failure;
#[cfg(windows)]
mod film_memory;
#[cfg(windows)]
mod film_picture;
#[cfg(windows)]
mod hdmi;
#[cfg(windows)]
mod host;
#[cfg(windows)]
mod keys;
#[cfg(windows)]
mod leaving;
#[cfg(windows)]
mod log;
#[cfg(windows)]
mod narrator;
#[cfg(windows)]
mod player;
#[cfg(windows)]
mod player_host;
#[cfg(windows)]
mod player_layers;
#[cfg(windows)]
mod players;
#[cfg(windows)]
mod thread;
#[cfg(windows)]
mod view;
#[cfg(windows)]
mod window;

#[cfg(windows)]
fn main() {
    use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
    // Before anything else: a panic is in the log.
    bale_native::program::log::install_panic_hook();
    // SAFETY: the main thread's first call into the Windows Runtime, which it uses until the process ends.
    let started = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
    if let Err(error) = started.and_then(|()| view::run()) {
        log::failed("the program", &error);
    }
    ui::win::end_process(0);
}

#[cfg(not(windows))]
fn main() {
    eprintln!("bale-xbox runs on Windows and Xbox only; package/build.sh makes its package.");
}
