//! The app's log for the C# side (`Services/Log.cs`). From any thread; nothing here fails, for a log must never take the app down.
//!
//! - `bale_app_log_write(is_error, text, length)`: one entry, which may have several lines of text.
//! - `bale_app_log_lines(text, length)`: entries that belong together, one to a line. Only with the debug server.

use std::panic::catch_unwind;

use bale_core::app_log::Level;

use super::text;
use crate::app_log;

/// # Safety
/// `message` points to `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_app_log_write(is_error: i32, message: *const u8, length: usize) {
    // SAFETY: the caller's promise.
    let Some(message) = (unsafe { text(message, length) }) else {
        return;
    };
    let level = if is_error != 0 {
        Level::Error
    } else {
        Level::Info
    };
    _ = catch_unwind(|| app_log::write(level, message));
}

/// # Safety
/// `messages` points to `length` bytes.
#[cfg(feature = "debug-probes")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_app_log_lines(messages: *const u8, length: usize) {
    // SAFETY: the caller's promise.
    if let Some(messages) = unsafe { text(messages, length) } {
        _ = catch_unwind(|| app_log::lines(messages));
    }
}
