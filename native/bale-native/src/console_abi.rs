//! What this console is, for the C# side ([`crate::console`]; `Services/ConsoleFacts.cs` declares it):
//!
//! - `bale_console_begin(calls, wrapper, length)`: the first thing at the app's start, on the UI thread, with FFmpegInteropX's
//!   version. Before it nothing else here says or does anything.
//! - `bale_console_launched()`: the window is there. The display is read, and the sound output followed from now on. UI thread.
//! - `bale_console_is_known(asks_rav1g)`: 1 when the claims of a start have nothing to wait for;
//!   `bale_console_wait(asks_rav1g)` waits for it, on any thread but the UI's.
//! - `bale_console_read(question, length, &answer, &answer_length)`: `console/questions.rs`. The answer is freed with
//!   `bale_ui_free`. What has to do with the display is for the UI thread.
//! - `bale_console_is_offline()`: 1 while the console has no network; `bale_console_network_changes()`: how often it was another
//!   one since the shell came. On any thread.
//! - `bale_console_read_sound_output()`: asks for it again and returns at once.

use ui::win::UiThread;

use super::app_abi::{give, tell_display};
use super::{E_INVALIDARG, E_POINTER, E_UNEXPECTED, OK, text};
use crate::console::system::{HostCalls, Windows};
use crate::console::{self, Console};

/// Runs `work` unless nothing has begun. A panic ends here.
fn guarded<T>(work: impl FnOnce(&'static Console) -> T) -> Option<T> {
    let console = console::here()?;
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(console))).ok()
}

/// # Safety
/// `calls` points to functions that stay callable until the process ends, and `wrapper` to `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_console_begin(
    calls: *const HostCalls,
    wrapper: *const u8,
    length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let (calls, wrapper) = unsafe { (calls.as_ref(), text(wrapper, length)) };
    let (Some(calls), Some(wrapper)) = (calls, wrapper) else {
        return E_POINTER;
    };
    let ui = match UiThread::current() {
        Ok(ui) => ui,
        Err(error) => return error.code().0,
    };
    let Some(system) = Windows::new(ui, *calls) else {
        return E_POINTER;
    };
    let begin = || console::begin(Box::new(system), wrapper.to_owned());
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(begin)) {
        Ok(()) => OK,
        Err(_) => E_UNEXPECTED,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_console_launched() {
    guarded(|console| {
        console.refresh_match(tell_display);
        console.follow_sound_output();
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_console_is_known(asks_rav1g: i32) -> i32 {
    // Without a console there is nothing to wait for.
    guarded(|console| console.is_known(asks_rav1g != 0)).map_or(1, i32::from)
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_console_wait(asks_rav1g: i32) {
    guarded(|console| console.wait(asks_rav1g != 0));
}

/// # Safety
/// `question` points to `length` bytes; `answer` and `answer_length` are writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_console_read(
    question: *const u8,
    length: usize,
    answer: *mut *mut u8,
    answer_length: *mut usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let question = unsafe { text(question, length) }.map(serde_json::from_str);
    let Some(Ok(question)) = question else {
        return E_INVALIDARG;
    };
    let mut failed = E_UNEXPECTED;
    let read = || match guarded(|console| console.answer(&question))? {
        Ok(answer) => Some(answer),
        Err(code) => {
            failed = code;
            None
        }
    };
    // SAFETY: the caller's promise.
    let given = unsafe { give(answer, answer_length, read) };
    if given == OK { OK } else { failed }
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_console_is_offline() -> i32 {
    guarded(|console| console.is_offline()).map_or(0, i32::from)
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_console_network_changes() -> i32 {
    guarded(|console| console.network_changes()).map_or(0, u32::cast_signed)
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_console_read_sound_output() {
    guarded(Console::read_sound_output);
}
