//! The debug server for the program (`crate::abi::debug_server`).
//!
//! - `bale_debug_server_start(host, collections)`: it listens from now on. `host` answers what isn't answered in Rust, and
//!   `collections` says what .NET's garbage collector did so far, from any thread; null: nobody does.
//! - `bale_debug_server_answer(number, status, length, type, length, body, length)`: the host's answer to a question, from any
//!   thread. A 404 without a body says that the host doesn't know the command.
//! - `bale_debug_server_probe(what)`: the host's probes ask here, since only one runs at a time. 0: one begins (1: it may, 0:
//!   another runs). 1: it has ended. From any thread.
//! - `bale_debug_server_note_back(how, length)`: the viewer goes back, for `navlog`. UI thread.
//! - `bale_debug_server_note(kind, length, detail, length)`: an entry for `navlog`. From any thread.
//! - `bale_debug_server_measure(text, length)`: what is measured of what Rust draws, for the host's `rust-home`. UI thread.

use std::panic::catch_unwind;

use bale_app::debug_server::answer::Answer;
use bale_app::debug_server::drawn::measurements;

use bale_core::app_log::Level;

use super::app_abi::give;
use super::text;
use crate::abi::debug_server::media::PROBES;
use crate::abi::debug_server::stage::OnScreen;
use crate::abi::debug_server::{self, host};
use crate::app_log;

/// On the window's thread.
///
/// # Safety
/// Both stay callable, from any thread, until the process ends.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_debug_server_start(
    host: Option<host::Asks>,
    collections: Option<host::ReadsCollections>,
) {
    host::knows_collections(collections);
    let started = catch_unwind(|| debug_server::start(host.map(host::Host)));
    if let Ok(Err(error)) = started {
        app_log::write(
            Level::Error,
            &format!("Debug server start 0x{:08X}", error.code().0),
        );
    }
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

/// # Safety
/// `how` points to `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_debug_server_note_back(how: *const u8, length: usize) {
    // SAFETY: the caller's promise.
    if let Some(how) = unsafe { text(how, length) } {
        _ = catch_unwind(|| debug_server::notes::back(how));
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_debug_server_probe(what: u32) -> u32 {
    match what {
        0 => u32::from(PROBES.take()),
        1 => {
            PROBES.release();
            0
        }
        _ => 0,
    }
}

/// What is measured of what Rust draws, for the host's `rust-home`; give the text back to `bale_ui_free`. UI thread.
///
/// # Safety
/// `text` and `length` are writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_debug_server_measure(text: *mut *mut u8, length: *mut usize) -> i32 {
    let measured = || Some(measurements(&OnScreen));
    // SAFETY: the caller's promise.
    unsafe { give(text, length, measured) }
}
