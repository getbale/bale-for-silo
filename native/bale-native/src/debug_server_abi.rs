//! The debug server for the program (`crate::debug_server`).
//!
//! - `bale_debug_server_start(host)`: it listens from now on. `host` answers what isn't answered in Rust; null: nobody does.
//! - `bale_debug_server_answer(number, status, length, type, length, body, length)`: the host's answer to a question, from any
//!   thread. A 404 without a body says that the host doesn't know the command.
//! - `bale_debug_server_note(kind, length, detail, length)`: an entry for `navlog`. From any thread.

use std::panic::catch_unwind;

use bale_app::debug_server::answer::Answer;

use super::text;
use crate::debug_server::{self, host};

/// # Safety
/// `host` stays callable, from any thread, until the process ends.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_debug_server_start(host: Option<host::Asks>) {
    _ = catch_unwind(|| debug_server::start(host.map(host::Host)));
}

/// # Safety
/// `status`, `kind` and `body` point to as many bytes as they are said to have.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_debug_server_answer(
    number: u64,
    status: *const u8,
    status_length: usize,
    kind: *const u8,
    kind_length: usize,
    body: *const u8,
    body_length: usize,
) {
    // SAFETY: the caller's promise.
    let (Some(status), Some(kind)) =
        (unsafe { (text(status, status_length), text(kind, kind_length)) })
    else {
        return;
    };
    let body = if body.is_null() {
        Vec::new()
    } else {
        // SAFETY: the caller's promise, and checked non-null.
        unsafe { std::slice::from_raw_parts(body, body_length) }.to_vec()
    };
    let answer = Answer {
        status: status.to_owned().into(),
        kind: kind.to_owned().into(),
        body,
    };
    _ = catch_unwind(|| host::answered(number, answer));
}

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
