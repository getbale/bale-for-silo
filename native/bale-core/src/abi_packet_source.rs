//! C ABI for the app's single reference to a packet source.

use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;

use crate::abi_progressive::bytes;
use crate::abi_stream::{RefreshCallback, RefreshContext};
use crate::packet_source::{Api, INTERNAL, INVALID, Info, OK, PacketSource, Stats};
use crate::range_stream::StreamError;

/// # Safety
/// The API table must be readable for its declared size and its library must stay loaded. Input
/// slices must be readable, and out_handle must be writable and disjoint.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn bale_core_packet_source_create(
    api: *const c_void,
    url: *const u8,
    url_len: usize,
    server: *const u8,
    server_len: usize,
    headers_json: *const u8,
    headers_len: usize,
    start_us: i64,
    tolerance_us: u64,
    out_handle: *mut *mut PacketSource,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if out_handle.is_null() {
            return INVALID;
        }
        // SAFETY: the caller provides the readable table and byte slices.
        let (Some(api), Some(url), Some(server), Some(json)) = (
            unsafe { Api::copy_checked(api) },
            unsafe { bytes(url, url_len) },
            unsafe { bytes(server, server_len) },
            unsafe { bytes(headers_json, headers_len) },
        ) else {
            return INVALID;
        };
        let (Ok(url), Ok(server), Ok(headers)) = (
            std::str::from_utf8(url),
            std::str::from_utf8(server),
            serde_json::from_slice(json),
        ) else {
            return INVALID;
        };
        match PacketSource::create(api, url, server, headers, start_us, tolerance_us) {
            Ok(source) => {
                // SAFETY: out_handle is writable and non-null.
                unsafe { *out_handle = Box::into_raw(Box::new(source)) };
                OK
            }
            Err(status) => status,
        }
    }))
    .unwrap_or(INTERNAL)
}

/// # Safety
/// The handle must be live, and out_info must be writable and disjoint.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_packet_source_wait_open(
    handle: *const PacketSource,
    out_info: *mut Info,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller keeps the handle and output live.
        let Some(handle) = (unsafe { handle.as_ref() }) else {
            return INVALID;
        };
        if out_info.is_null() {
            return INVALID;
        }
        let mut info = Info::default();
        let status = handle.wait_open(&mut info);
        if status == OK {
            // SAFETY: the caller provides a writable output; it may be uninitialized.
            unsafe { out_info.write(info) };
        }
        status
    }))
    .unwrap_or(INTERNAL)
}

/// Returns a borrowed pointer. The consumer must acquire its own reference before destroying the handle.
///
/// # Safety
/// The handle must be live through this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_packet_source_pointer(
    handle: *const PacketSource,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller keeps the handle live.
        unsafe { handle.as_ref() }.map_or(ptr::null_mut(), PacketSource::pointer)
    }))
    .unwrap_or(ptr::null_mut())
}

/// # Safety
/// The handle must be live, and out_stats must be writable and disjoint.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_packet_source_stats(
    handle: *const PacketSource,
    out_stats: *mut Stats,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller keeps the handle live.
        let Some(handle) = (unsafe { handle.as_ref() }) else {
            return INVALID;
        };
        if out_stats.is_null() {
            return INVALID;
        }
        // SAFETY: the caller provides a writable output.
        unsafe { out_stats.write(handle.stats()) };
        OK
    }))
    .unwrap_or(INTERNAL)
}

/// # Safety
/// The handle must be live and headers must be readable for len bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_packet_source_set_headers(
    handle: *const PacketSource,
    headers: *const u8,
    len: usize,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller provides the live handle and readable slice.
        let (Some(handle), Some(json)) =
            (unsafe { handle.as_ref() }, unsafe { bytes(headers, len) })
        else {
            return INVALID;
        };
        let Ok(headers) = serde_json::from_slice(json) else {
            return INVALID;
        };
        handle.client().set_headers(headers);
        OK
    }))
    .unwrap_or(INTERNAL)
}

/// # Safety
/// The handle must be live. Context and callback must be valid until close returns.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_packet_source_set_refresh(
    handle: *const PacketSource,
    callback: Option<RefreshCallback>,
    context: *mut c_void,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller keeps the handle live.
        let (Some(handle), Some(callback)) = (unsafe { handle.as_ref() }, callback) else {
            return INVALID;
        };
        let context = RefreshContext::new(context);
        if handle.client().set_refresher(Box::new(move |generation| {
            // SAFETY: AuthClient removes the callback under its lock before close returns.
            unsafe { callback(context.get(), generation) }
        })) {
            OK
        } else {
            StreamError::Disposed as i32
        }
    }))
    .unwrap_or(INTERNAL)
}

/// # Safety
/// The handle must remain live throughout this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_packet_source_close(handle: *const PacketSource) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller keeps the handle live.
        if let Some(handle) = unsafe { handle.as_ref() } {
            handle.close();
        }
    }));
}

/// # Safety
/// A non-null handle must come from create. All other calls must have returned before destroy.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_packet_source_destroy(handle: *mut PacketSource) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if !handle.is_null() {
            // SAFETY: this is the unique owning pointer from create.
            drop(unsafe { Box::from_raw(handle) });
        }
    }));
}
