//! The film's picture on the page: the engine's swap chain on the page's SwapChainPanel.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use windows_core::{IInspectable, Interface};

use super::shared::{Shared, lock};

thread_local! {
    /// The panels of the open films, by their numbers. A panel belongs to the UI thread.
    static PANELS: RefCell<HashMap<u64, IInspectable>> = RefCell::default();
}

/// Longer than any work of the UI thread's.
const PATIENCE: Duration = Duration::from_secs(5);
const E_POINTER: i32 = 0x8000_4003_u32.cast_signed();
const E_UNEXPECTED: i32 = 0x8000_FFFF_u32.cast_signed();
const E_ABORT: i32 = 0x8000_4004_u32.cast_signed();

type SetSwapChain = unsafe extern "C" fn(*mut c_void, isize) -> i32;

/// UI thread.
pub fn show_on(film: u64, panel: IInspectable) {
    PANELS.with_borrow_mut(|panels| panels.insert(film, panel));
}

/// UI thread. What is still on its way to the panel doesn't arrive.
pub fn take_down(film: u64) {
    PANELS.with_borrow_mut(|panels| panels.remove(&film));
}

/// What [`attach`] needs to know.
pub struct Attaching {
    film: Arc<Shared>,
    set: SetSwapChain,
}

impl Attaching {
    pub fn new(film: &Arc<Shared>, set: SetSwapChain) -> Self {
        Self {
            film: Arc::clone(film),
            set,
        }
    }

    fn attach(&self, handle: isize) -> i32 {
        let (sends, answer) = channel();
        let gives_up = sends.clone();
        self.film.cancel.when_cancelled(move || {
            let _ = gives_up.send(E_ABORT);
        });
        // The handle is lent for this call only, so it is taken back before the call ends.
        let lent = Arc::new(Mutex::new(Some(handle)));
        let (taken, film, set) = (Arc::clone(&lent), self.film.number, self.set);
        self.film.urgently_on_ui_thread(move || {
            let handle = lock(&taken);
            let panel = PANELS.with_borrow(|panels| panels.get(&film).cloned());
            let answer = match (*handle, panel) {
                // SAFETY: a live panel on its own thread, and the handle is open while the lock is held.
                (Some(handle), Some(panel)) => unsafe { set(panel.as_raw(), handle) },
                _ => E_POINTER,
            };
            let _ = sends.send(answer);
        });
        let answer = answer.recv_timeout(PATIENCE).unwrap_or(E_UNEXPECTED);
        *lock(&lent) = None;
        answer
    }
}

/// The engine's callback, on the thread that opens it: puts its swap chain on the page.
///
/// # Safety
/// `context` is an [`Attaching`] that lives until this returns, and `handle` a swap chain's that is open until then.
pub unsafe extern "C" fn attach(context: *mut c_void, handle: isize) -> i32 {
    // SAFETY: the caller's promise.
    let attaching = unsafe { &*context.cast::<Attaching>() };
    catch_unwind(AssertUnwindSafe(|| attaching.attach(handle))).unwrap_or(E_UNEXPECTED)
}
