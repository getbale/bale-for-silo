//! C ABI of a viewer's player with the server (player_session.rs). C# opens it for the viewer who is signed in, asks
//! numbered questions and hears the answer to each once.

use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use serde::Serialize;

use crate::abi::{CALL_FAILED, CALL_INVALID_ARGUMENT, CALL_OK, bytes, error_body, hand_out};
use crate::abi_api::{ApiSession, Failed};
use crate::abi_page::guarded;
use crate::catalog::Page;
use crate::playback_progress::PROGRESS_REPORT_INTERVAL;
use crate::player_session::asks::{Answer, Asks};
use crate::player_session::connection::Connection;
use crate::player_session::ended::session_over;
use crate::player_session::viewer::{Viewer, ViewerArguments};

/// An answer, as JSON that is readable during the call only. `failed`: 0 for a result, 1 for an error as
/// `bale_core_api_result` gives one. From any thread, also from within the question's own call.
type Hear =
    extern "C" fn(context: *mut c_void, number: u64, failed: i32, json: *const u8, json_len: usize);

/// Opens the player of a viewer, who must be the one who is signed in for its requests to be sent. `json` is a
/// `ViewerArguments`. Null when it can't be read.
///
/// # Safety
///
/// `session` must be open and `json` point to `json_len` readable bytes. `hear` and `context` must stay
/// valid as long as the program runs: a request under way outlives the viewer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_player_open(
    session: *const ApiSession,
    json: *const u8,
    json_len: usize,
    hear: Option<Hear>,
    context: *mut c_void,
) -> *const Viewer {
    // SAFETY: the caller guarantees the range is readable.
    let json = unsafe { bytes(json, json_len) };
    let (false, Some(json), Some(hear)) = (session.is_null(), json, hear) else {
        return std::ptr::null();
    };
    let Ok(arguments) = serde_json::from_slice::<ViewerArguments>(json) else {
        return std::ptr::null();
    };
    // SAFETY: the session is open, so this takes one more reference to it.
    let session = unsafe {
        Arc::increment_strong_count(session);
        Arc::from_raw(session)
    };
    let address = context as usize;
    let Some(connection) = Connection::new(session, arguments.viewer) else {
        return std::ptr::null();
    };
    let asks = Asks::new(move |number, answer| tell(hear, address, number, answer));
    let viewer = Viewer::open(connection, arguments, PROGRESS_REPORT_INTERVAL, asks);
    Box::into_raw(Box::new(viewer))
}

#[derive(Serialize)]
struct PlayFailed {
    #[serde(flatten)]
    failed: Failed,
    #[serde(skip_serializing_if = "Option::is_none")]
    session_over: Option<&'static str>,
}

fn tell(hear: Hear, context: usize, number: u64, answer: Answer) {
    let (failed, json) = match answer {
        Ok(json) => (0, json),
        Err(error) => {
            let session_over = session_over(&error);
            let failed = Failed::from(error);
            let error = serde_json::to_vec(&PlayFailed {
                failed,
                session_over,
            });
            (1, error.unwrap_or_default())
        }
    };
    hear(
        context as *mut c_void,
        number,
        failed,
        json.as_ptr(),
        json.len(),
    );
}

/// Asks the question `json` (viewer.rs's `Question`) under a number that no open question has. 0 when it was asked;
/// its answer then comes for certain.
///
/// # Safety
///
/// `viewer` must be open and `json` point to `json_len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_player_ask(
    viewer: *const Viewer,
    number: u64,
    json: *const u8,
    json_len: usize,
) -> i32 {
    // SAFETY: a non-null viewer is open and the range readable by the ABI contract.
    let (viewer, json) = unsafe { (viewer.as_ref(), bytes(json, json_len)) };
    let (Some(viewer), Some(json)) = (viewer, json) else {
        return -1;
    };
    let ask = AssertUnwindSafe(|| viewer.ask(number, json));
    catch_unwind(ask).map_or(-1, |()| 0)
}

/// The tracks that the viewer picked and that the play `attempt` plays now, once each: JSON of `PlayerTrackPlayed`, with what
/// remembers them for `title`. None once the play is over. Results as `bale_core_call`.
///
/// # Safety
///
/// `viewer` and `title` must be null or open, and `output` and `output_len` valid for writes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_player_played_tracks(
    viewer: *const Viewer,
    attempt: u64,
    title: *const Page,
    output: *mut *mut u8,
    output_len: *mut usize,
) -> i32 {
    if output.is_null() || output_len.is_null() {
        return CALL_INVALID_ARGUMENT;
    }
    // SAFETY: the caller guarantees that what isn't null is open.
    let (Some(viewer), Some(Page::Title(title))) = (unsafe { (viewer.as_ref(), title.as_ref()) })
    else {
        return CALL_INVALID_ARGUMENT;
    };
    let name = "the played tracks";
    let played = guarded(name, || {
        let played = viewer.played_tracks(attempt, &title.played());
        serde_json::to_vec(&played).map_err(|error| format!("{name}: {error}"))
    });
    let (status, body) = match played {
        Ok(body) => (CALL_OK, body),
        Err(message) => (CALL_FAILED, error_body(&message)),
    };
    // SAFETY: checked non-null above; the caller guarantees they are writable.
    unsafe { hand_out(body, output, output_len) };
    status
}

/// Nobody waits for the answer anymore. It comes as the error `stopped`, unless it is already on its way.
///
/// # Safety
///
/// A non-null `viewer` must be open.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_player_call_off(viewer: *const Viewer, number: u64) {
    // SAFETY: a non-null viewer is open by the ABI contract.
    if let Some(viewer) = unsafe { viewer.as_ref() } {
        viewer.call_off(number);
    }
}

/// Calls off every open question and closes the viewer's player.
///
/// # Safety
///
/// A non-null `viewer` must come from [`bale_core_player_open`] and be closed once, when no call with it runs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_player_close(viewer: *const Viewer) {
    if !viewer.is_null() {
        // SAFETY: open handed the viewer to the caller.
        drop(unsafe { Box::from_raw(viewer.cast_mut()) });
    }
}
