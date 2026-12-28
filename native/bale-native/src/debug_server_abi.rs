//! The debug server for the C# side (`crate::debug_server`).
//!
//! - `bale_debug_server_note(kind, length, detail, length)`: an entry for `navlog`. From any thread.
//! - `bale_debug_server_notes(count, &text, &length)`, `bale_debug_server_log(since, &text, &length)`: what `navlog` and `log` answer.
//!   The text is freed with `bale_ui_free`.

use std::panic::catch_unwind;

use super::app_abi::give;
use super::text;
use crate::{app_log, debug_server};

/// # Safety
/// `kind` and `detail` point to as many bytes as they are said to have.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_debug_server_note(
    kind: *const u8,
    kind_length: usize,
    detail: *const u8,
    detail_length: usize,
) {
    // SAFETY: the caller's promise.
    let texts = unsafe { (text(kind, kind_length), text(detail, detail_length)) };
    if let (Some(kind), Some(detail)) = texts {
        _ = catch_unwind(|| debug_server::note(kind, detail));
    }
}

/// # Safety
/// `answer` and `length` are writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_debug_server_notes(
    count: usize,
    answer: *mut *mut u8,
    length: *mut usize,
) -> i32 {
    // SAFETY: the caller's promise.
    unsafe { give(answer, length, || Some(debug_server::notes(count))) }
}

/// # Safety
/// `answer` and `length` are writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_debug_server_log(
    since: i64,
    answer: *mut *mut u8,
    length: *mut usize,
) -> i32 {
    let lines = || {
        let (lines, next) = app_log::log().since(since);
        let lines: String = lines.iter().map(|line| format!("{line}\n")).collect();
        Some(format!("{next}\n{lines}"))
    };
    // SAFETY: the caller's promise.
    unsafe { give(answer, length, lines) }
}
