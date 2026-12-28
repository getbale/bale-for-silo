//! The window's thread. The system says some things from others.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::OnceLock;
use std::thread::ThreadId;

use ui::win::UiThread;
use windows_core::Result;

use crate::log;

static WINDOWS: OnceLock<(ThreadId, UiThread)> = OnceLock::new();

/// The calling thread is the window's.
pub fn is_this_one() -> Result<()> {
    if WINDOWS.get().is_none() {
        let ui = UiThread::current()?;
        _ = WINDOWS.set((std::thread::current().id(), ui));
    }
    Ok(())
}

/// None before the view is there.
pub fn ui() -> Option<UiThread> {
    WINDOWS.get().map(|(_, ui)| ui.clone())
}

/// Runs `work` on the window's thread: now if this is it, else in turn with what waits there. Before there is one, it is
/// dropped.
pub fn run(what: &'static str, work: impl FnOnce() + Send + 'static) {
    match WINDOWS.get() {
        Some((id, _)) if *id == std::thread::current().id() => _ = guarded(what, work),
        Some(_) => post(what, work),
        None => log::write(&format!("{what}: there is no window's thread yet")),
    }
}

/// Runs `work` on the window's thread after this turn.
pub fn post(what: &'static str, work: impl FnOnce() + Send + 'static) {
    match ui() {
        Some(ui) => ui.post(move || _ = guarded(what, work)),
        None => log::write(&format!("{what}: there is no window's thread yet")),
    }
}

/// A panic ends here: it must not cross into the system. The hook has written it down.
pub fn guarded<T>(what: &str, work: impl FnOnce() -> T) -> Option<T> {
    let done = catch_unwind(AssertUnwindSafe(work));
    done.inspect_err(|_| log::write(&format!("{what}: panicked")))
        .ok()
}
