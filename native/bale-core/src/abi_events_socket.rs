//! C ABI for the Home events socket.

use crate::abi_progressive::bytes;
use crate::events_socket::{Event, EventsSocket};
use std::{ffi::c_void, panic::catch_unwind};

type Callback = extern "C" fn(*mut c_void, i32, i32, *const u8, usize);

/// # Safety
/// The request buffer and output pointer must be valid for the call. The callback and context
/// must remain valid through the terminal event, which can run before this function returns.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_events_open(
    request_json: *const u8,
    len: usize,
    event: Option<Callback>,
    context: *mut c_void,
    out: *mut *mut EventsSocket,
) -> i32 {
    let context = context as usize;
    catch_unwind(|| {
        let Some(event) = event else { return -1 };
        if out.is_null() {
            return -1;
        }
        // SAFETY: The caller provides the request bytes for the duration of this call.
        let Some(request) = (unsafe { bytes(request_json, len) })
            .and_then(|json| serde_json::from_slice(json).ok())
        else {
            return -1;
        };
        let Ok(socket) = EventsSocket::start(request, move |message| {
            let (kind, code, text) = match message {
                Event::Opened(protocol) => (0, 0, protocol),
                Event::Failed(status) => (1, status, None),
                Event::Text(text) => (2, 0, Some(text)),
                Event::Ended(code) => (3, code, None),
            };
            let (pointer, length) =
                text.map_or((std::ptr::null(), 0), |text| (text.as_ptr(), text.len()));
            event(context as *mut c_void, kind, code, pointer, length);
        }) else {
            return -1;
        };
        // SAFETY: The caller provides writable storage for the handle.
        unsafe { out.write(Box::into_raw(Box::new(socket))) };
        0
    })
    .unwrap_or(-1)
}

/// # Safety
/// The handle and text buffer must be valid during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_events_send(
    socket: *const EventsSocket,
    text: *const u8,
    len: usize,
) -> i32 {
    catch_unwind(|| {
        // SAFETY: The caller keeps the handle and buffer alive for the call.
        let (Some(socket), Some(text)) = (unsafe { (socket.as_ref(), bytes(text, len)) }) else {
            return -1;
        };
        match std::str::from_utf8(text) {
            Ok(text) if socket.send(text.to_owned()) => 0,
            _ => -1,
        }
    })
    .unwrap_or(-1)
}

/// # Safety
/// The handle must be valid during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_events_close(socket: *const EventsSocket) {
    let _ = catch_unwind(|| {
        // SAFETY: The caller keeps the handle alive for the call.
        if let Some(socket) = unsafe { socket.as_ref() } {
            socket.close();
        }
    });
}

/// # Safety
/// A non-null handle must be owned by the caller and must not be used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_events_free(socket: *mut EventsSocket) {
    let _ = catch_unwind(|| {
        if !socket.is_null() {
            // SAFETY: The caller transfers ownership of the handle.
            drop(unsafe { Box::from_raw(socket) });
        }
    });
}
