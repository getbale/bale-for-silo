//! The part of the C ABI about what a session remembers of its titles (title_calls/memory.rs): the writes, which count
//! from the moment C# starts them, and the few questions that need no thread.

use super::{Answer, ApiSession, Failed, Start, arguments, broken, plain};
use crate::abi::bytes;
use crate::api::Stop;
use crate::title_calls::{self, TitleMemory, Write};

/// The write a call makes begins; None: it makes none.
pub(super) fn begin(titles: &TitleMemory, call: &str) -> Option<Write> {
    match call {
        "title.flag" => Some(titles.begin_flag()),
        "title.track_choice" => Some(titles.begin_track()),
        _ => None,
    }
}

/// A call that C# started without headers: it asks for the login itself when it needs one, and keeps its place among the
/// writes while a refused login is renewed.
pub(super) fn run(
    session: &ApiSession,
    start: &Start,
    stop: &Stop,
    write: Option<&Write>,
) -> Result<Answer, Failed> {
    let titles = &session.memory.titles;
    if let Some(write) = write {
        write.wait_for_turn();
    }
    if stop.is_stopped() {
        return Err(Failed::Stopped);
    }
    match start.call.as_str() {
        "title.flag" => {
            let flag = arguments(start)?;
            plain(&session.with_login(stop, |api| title_calls::set_flag(api, &flag))?)
        }
        "title.track_choice" => {
            let choice = arguments(start)?;
            plain(&session.with_login(stop, |api| title_calls::choose_track(api, &choice))?)
        }
        "title.settle" => plain(&titles.settle()),
        "title.settle_tracks" => plain(&titles.settle_tracks()),
        name => Err(broken(format!("{name} needs the login's headers"))),
    }
}

/// Drops the title with this id (UTF-8) from those read lately, or every title for a null `id`.
///
/// # Safety
///
/// A non-null `session` must be open, and `id` null or point to `id_len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_titles_forget(
    session: *const ApiSession,
    id: *const u8,
    id_len: usize,
) {
    // SAFETY: a non-null session is open by the ABI contract.
    let Some(session) = (unsafe { session.as_ref() }) else {
        return;
    };
    if id.is_null() {
        session.memory.titles.forget_all();
        return;
    }
    // SAFETY: the caller guarantees the range is readable.
    let id = unsafe { bytes(id, id_len) }.and_then(|id| std::str::from_utf8(id).ok());
    if let Some(id) = id {
        session.memory.titles.forget(id);
    }
}

/// What the viewer has changed so far, as a number: another one than before says that a page may show something old.
/// `note` other than 0: something has just played.
///
/// # Safety
///
/// A non-null `session` must be open.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_titles_changes(session: *const ApiSession, note: i32) -> u64 {
    // SAFETY: a non-null session is open by the ABI contract.
    let Some(session) = (unsafe { session.as_ref() }) else {
        return 0;
    };
    let titles = &session.memory.titles;
    if note != 0 {
        titles.note_change();
    }
    titles.changes()
}
