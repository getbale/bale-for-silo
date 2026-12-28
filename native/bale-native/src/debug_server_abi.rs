//! The debug server for the program (`crate::abi::debug_server`).
//!
//! - `bale_debug_server_start(host, collections)`: it listens from now on. `host` answers what isn't answered in Rust, and
//!   `collections` says what .NET's garbage collector did so far, from any thread; null: nobody does.
//! - `bale_debug_server_answer(number, status, length, type, length, body, length)`: the host's answer to a question, from any
//!   thread. A 404 without a body says that the host doesn't know the command.
//! - `bale_debug_server_probe(what)`: the host's probes ask here, since only one runs at a time. 0: one begins (1: it may, 0:
//!   another runs). 1: it has ended. 2: whether `mem-pressure` holds anything. From any thread.
//! - `bale_debug_server_note_back(how, length)`: the viewer goes back, for `navlog`. UI thread.
//! - `bale_debug_server_note(kind, length, detail, length)`: an entry for `navlog`. From any thread.
//! - `bale_debug_server_rows(text, length)`: the labels of the statistics' rows, which are read anew, as JSON, for the host's
//!   `stats-rows`. S_FALSE: there is no player. UI thread.
//! - `bale_debug_server_hide_rows(only, labels, length)`: these rows, as JSON, are left out of the pane; with `only`, all but
//!   these. UI thread.
//! - `bale_debug_server_frame_trace(resets, text, length)`: the pictures of the film that came late, for the host's
//!   `frame-trace`. S_FALSE: there is no player. UI thread.
//! - `bale_debug_server_measure(text, length)`: what is measured of what Rust draws, for the host's `rust-home`. UI thread.

use std::panic::catch_unwind;

use bale_app::debug_server::answer::Answer;
use bale_app::debug_server::drawn::measurements;

use bale_core::app_log::Level;

use super::app_abi::give;
use super::{E_INVALIDARG, OK, text};
use crate::abi::debug_server::machine::PRESSURE;
use crate::abi::debug_server::media::{HIDDEN_ROWS, PROBES};
use crate::abi::debug_server::stage::OnScreen;
use crate::abi::debug_server::{self, host};
use crate::abi::player;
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
        2 => u32::from(PRESSURE.held_bytes() > 0),
        _ => 0,
    }
}

/// # Safety
/// `text` and `length` are writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_debug_server_rows(text: *mut *mut u8, length: *mut usize) -> i32 {
    let labels = || {
        let rows = player::rows()?;
        let labels: Vec<_> = rows.iter().map(|(label, _)| label).collect();
        serde_json::to_string(&labels).ok()
    };
    // SAFETY: the caller's promise.
    unsafe { give(text, length, labels) }
}

/// # Safety
/// `labels` points to `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_debug_server_hide_rows(
    only: u32,
    labels: *const u8,
    length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let labels = unsafe { text(labels, length) };
    let labels = labels.and_then(|labels| serde_json::from_str(labels).ok());
    let Some(labels) = labels else {
        return E_INVALIDARG;
    };
    HIDDEN_ROWS.set(only != 0, labels);
    _ = catch_unwind(player::show_other_rows);
    OK
}

/// # Safety
/// `text` and `length` are writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_debug_server_frame_trace(
    resets: u32,
    text: *mut *mut u8,
    length: *mut usize,
) -> i32 {
    // SAFETY: the caller's promise.
    unsafe { give(text, length, || player::frame_trace(resets != 0)) }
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
