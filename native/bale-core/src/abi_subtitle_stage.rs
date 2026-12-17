//! Fixed-layout `#[repr(C)]` handle ABI for subtitle and font-bundle staging
//! (`subtitle_stage.rs`).
//!
//! Lifetime:
//! - `StagedSubtitle` is owned by a `SafeHandle` in C# (`BaleCoreSubtitleStage`) and freed by
//!   `bale_core_subtitle_stage_destroy`.
//! - `SubtitleSlice` and `SubtitleFontSlice` return borrowed pointers into the live
//!   `StagedSubtitle`; the C# caller holds `DangerousAddRef` on the `SafeHandle` for the duration
//!   of the borrow (e.g. while handing the pointer straight to `bale_gpu`'s `SubtitleOverlay`).
//! - `SubtitleCancel` is a thread-safe cancellation flag (`Arc<SubtitleCancel>`): `trigger` may
//!   be called from any thread while `fetch` is in flight; `destroy` drops the caller's handle
//!   after `fetch` has returned (the `SafeHandle` guarantees that).

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;

use crate::subtitle_stage::{
    NormalizedText, StageError, StageStatus, StagedSubtitle, SubtitleCancel, fetch_binary_staged,
    fetch_staged, normalize_text, normalize_text_owned, parse_font_bundle,
};

pub const SUBTITLE_STAGE_ABI_VERSION: u32 = 1;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct SubtitleSlice {
    pub ptr: *const u8,
    pub len: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct SubtitleFontSlice {
    pub name_ptr: *const u8,
    pub name_len: usize,
    pub data_ptr: *const u8,
    pub data_len: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct SubtitleFetchResult {
    pub handle: *mut StagedSubtitle,
    pub status: u32,
    pub font_status: u32,
    pub http_status: u16,
    pub font_http_status: u16,
    /// Non-zero when `from_bytes` kept `text` unchanged (no BOM stripped or transcoded).
    pub text_unchanged: u8,
    pub _pad0: u8,
    pub _pad1: u8,
    pub _pad2: u8,
}

impl SubtitleFetchResult {
    fn error(err: StageError) -> Self {
        Self {
            handle: ptr::null_mut(),
            status: err.status as u32,
            font_status: StageStatus::Ok as u32,
            http_status: err.http_status,
            font_http_status: 0,
            text_unchanged: 0,
            _pad0: 0,
            _pad1: 0,
            _pad2: 0,
        }
    }
}

/// # Safety
/// `pointer` must point to `len` readable bytes unless `len` is 0.
unsafe fn bytes<'a>(pointer: *const u8, len: usize) -> Option<&'a [u8]> {
    if len == 0 {
        Some(&[])
    } else if pointer.is_null() {
        None
    } else {
        // SAFETY: non-null, and the caller guarantees `len` readable bytes.
        Some(unsafe { std::slice::from_raw_parts(pointer, len) })
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_subtitle_stage_abi_version() -> u32 {
    SUBTITLE_STAGE_ABI_VERSION
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_subtitle_cancel_create() -> *mut SubtitleCancel {
    Box::into_raw(Box::new(SubtitleCancel::new()))
}

/// Signals cancellation; safe to call concurrently with `bale_core_subtitle_stage_fetch`.
///
/// # Safety
/// `cancel` must be null or a live handle from [`bale_core_subtitle_cancel_create`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_subtitle_cancel_trigger(cancel: *const SubtitleCancel) {
    // SAFETY: caller guarantees `cancel` is null or live for the call.
    if let Some(cancel) = unsafe { cancel.as_ref() } {
        cancel.trigger();
    }
}

/// # Safety
/// `cancel` must be null or a handle from [`bale_core_subtitle_cancel_create`] with no active
/// borrows remaining.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_subtitle_cancel_destroy(cancel: *mut SubtitleCancel) {
    if !cancel.is_null() {
        // SAFETY: owned pointer from `Box::into_raw`.
        unsafe { drop(Box::from_raw(cancel)) };
    }
}

/// Fetches a text/ASS subtitle and optional font bundle directly into native memory.
///
/// # Safety
/// `text_url`, `font_url` (when `font_url_len > 0`) and `headers_json` must point to readable
/// UTF-8 bytes of the given lengths; `cancel` is null or a live handle; `out_result` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_subtitle_stage_fetch(
    text_url: *const u8,
    text_url_len: usize,
    font_url: *const u8,
    font_url_len: usize,
    headers_json: *const u8,
    headers_len: usize,
    timeout_ms: u32,
    cancel: *const SubtitleCancel,
    out_result: *mut SubtitleFetchResult,
) -> u32 {
    if out_result.is_null() {
        return StageStatus::InvalidArg as u32;
    }
    // SAFETY: caller guarantees readable slices.
    let (Some(text_url), Some(font_url), Some(headers_json)) = (
        unsafe { bytes(text_url, text_url_len) },
        unsafe { bytes(font_url, font_url_len) },
        unsafe { bytes(headers_json, headers_len) },
    ) else {
        let res = SubtitleFetchResult::error(StageError::new(StageStatus::InvalidArg));
        // SAFETY: `out_result` was checked non-null just above; the caller guarantees it is writable (# Safety).
        unsafe { *out_result = res };
        return res.status;
    };
    let (Ok(text_url), Ok(font_url)) =
        (std::str::from_utf8(text_url), std::str::from_utf8(font_url))
    else {
        let res = SubtitleFetchResult::error(StageError::new(StageStatus::InvalidArg));
        // SAFETY: `out_result` was checked non-null just above; the caller guarantees it is writable (# Safety).
        unsafe { *out_result = res };
        return res.status;
    };
    if text_url.is_empty() {
        let res = SubtitleFetchResult::error(StageError::new(StageStatus::InvalidArg));
        // SAFETY: `out_result` was checked non-null just above; the caller guarantees it is writable (# Safety).
        unsafe { *out_result = res };
        return res.status;
    }
    let headers: Vec<(String, String)> = if headers_json.is_empty() {
        Vec::new()
    } else {
        match serde_json::from_slice(headers_json) {
            Ok(h) => h,
            Err(_) => {
                let res = SubtitleFetchResult::error(StageError::new(StageStatus::InvalidArg));
                // SAFETY: `out_result` was checked non-null just above; the caller guarantees it is writable (#
                // Safety).
                unsafe { *out_result = res };
                return res.status;
            }
        }
    };
    let font_url = (!font_url.is_empty()).then_some(font_url);
    // SAFETY: caller guarantees `cancel` is null or live during the fetch.
    let cancel = unsafe { cancel.as_ref() };

    let res = match catch_unwind(AssertUnwindSafe(|| {
        fetch_staged(text_url, font_url, &headers, timeout_ms, cancel)
    })) {
        Ok(Ok(outcome)) => SubtitleFetchResult {
            handle: Box::into_raw(Box::new(outcome.staged)),
            status: StageStatus::Ok as u32,
            font_status: outcome.font_error.status as u32,
            http_status: 0,
            font_http_status: outcome.font_error.http_status,
            text_unchanged: 0,
            _pad0: 0,
            _pad1: 0,
            _pad2: 0,
        },
        Ok(Err(err)) => SubtitleFetchResult::error(err),
        Err(_) => SubtitleFetchResult::error(StageError::new(StageStatus::Network)),
    };
    // SAFETY: checked non-null.
    unsafe { *out_result = res };
    res.status
}

/// Fetches a raw binary subtitle payload (such as a windowed PGS `.sup` track) capped at
/// `max_bytes` directly into native memory with no BOM stripping or text conversion.
///
/// # Safety
/// `url` and `headers_json` must point to readable UTF-8 bytes of the given lengths; `cancel` is
/// null or a live handle; `out_result` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_subtitle_stage_fetch_binary(
    url: *const u8,
    url_len: usize,
    headers_json: *const u8,
    headers_len: usize,
    max_bytes: usize,
    timeout_ms: u32,
    cancel: *const SubtitleCancel,
    out_result: *mut SubtitleFetchResult,
) -> u32 {
    if out_result.is_null() {
        return StageStatus::InvalidArg as u32;
    }
    // SAFETY: caller guarantees readable slices.
    let (Some(url), Some(headers_json)) = (unsafe { bytes(url, url_len) }, unsafe {
        bytes(headers_json, headers_len)
    }) else {
        let res = SubtitleFetchResult::error(StageError::new(StageStatus::InvalidArg));
        // SAFETY: `out_result` was checked non-null just above; the caller guarantees it is writable (# Safety).
        unsafe { *out_result = res };
        return res.status;
    };
    let Ok(url) = std::str::from_utf8(url) else {
        let res = SubtitleFetchResult::error(StageError::new(StageStatus::InvalidArg));
        // SAFETY: `out_result` was checked non-null just above; the caller guarantees it is writable (# Safety).
        unsafe { *out_result = res };
        return res.status;
    };
    if url.is_empty() || max_bytes == 0 {
        let res = SubtitleFetchResult::error(StageError::new(StageStatus::InvalidArg));
        // SAFETY: `out_result` was checked non-null just above; the caller guarantees it is writable (# Safety).
        unsafe { *out_result = res };
        return res.status;
    }
    let headers: Vec<(String, String)> = if headers_json.is_empty() {
        Vec::new()
    } else {
        match serde_json::from_slice(headers_json) {
            Ok(h) => h,
            Err(_) => {
                let res = SubtitleFetchResult::error(StageError::new(StageStatus::InvalidArg));
                // SAFETY: `out_result` was checked non-null just above; the caller guarantees it is writable (#
                // Safety).
                unsafe { *out_result = res };
                return res.status;
            }
        }
    };
    // SAFETY: caller guarantees `cancel` is null or live during the fetch.
    let cancel = unsafe { cancel.as_ref() };

    let res = match catch_unwind(AssertUnwindSafe(|| {
        fetch_binary_staged(url, &headers, max_bytes, timeout_ms, cancel)
    })) {
        Ok(Ok(staged)) => SubtitleFetchResult {
            handle: Box::into_raw(Box::new(staged)),
            status: StageStatus::Ok as u32,
            font_status: StageStatus::Ok as u32,
            http_status: 0,
            font_http_status: 0,
            text_unchanged: 1,
            _pad0: 0,
            _pad1: 0,
            _pad2: 0,
        },
        Ok(Err(err)) => SubtitleFetchResult::error(err),
        Err(_) => SubtitleFetchResult::error(StageError::new(StageStatus::Network)),
    };
    // SAFETY: checked non-null.
    unsafe { *out_result = res };
    res.status
}

/// Stages raw binary bytes into a `StagedSubtitle` handle with no BOM stripping or text conversion.
///
/// # Safety
/// `data` must point to `data_len` readable bytes unless `data_len == 0`; `out_result` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_subtitle_stage_from_raw_bytes(
    data: *const u8,
    data_len: usize,
    out_result: *mut SubtitleFetchResult,
) -> u32 {
    if out_result.is_null() {
        return StageStatus::InvalidArg as u32;
    }
    // SAFETY: caller guarantees a readable slice.
    let Some(data) = (unsafe { bytes(data, data_len) }) else {
        let res = SubtitleFetchResult::error(StageError::new(StageStatus::InvalidArg));
        // SAFETY: `out_result` was checked non-null just above; the caller guarantees it is writable (# Safety).
        unsafe { *out_result = res };
        return res.status;
    };

    let res = match catch_unwind(AssertUnwindSafe(|| {
        StagedSubtitle::new(data.to_vec(), 0, Vec::new())
    })) {
        Ok(staged) => SubtitleFetchResult {
            handle: Box::into_raw(Box::new(staged)),
            status: StageStatus::Ok as u32,
            font_status: StageStatus::Ok as u32,
            http_status: 0,
            font_http_status: 0,
            text_unchanged: 1,
            _pad0: 0,
            _pad1: 0,
            _pad2: 0,
        },
        Err(_) => SubtitleFetchResult::error(StageError::new(StageStatus::InvalidArg)),
    };
    // SAFETY: checked non-null.
    unsafe { *out_result = res };
    res.status
}

/// Stages in-memory subtitle text and/or font-bundle JSON into a `StagedSubtitle` handle.
/// Either slice may be empty (`len == 0`). When `fonts_json_len > 0` and the JSON is malformed,
/// returns `StageStatus::InvalidJson` with a null handle.
///
/// # Safety
/// `text` and `fonts_json` point to readable bytes of the given lengths; `out_result` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_subtitle_stage_from_bytes(
    text: *const u8,
    text_len: usize,
    fonts_json: *const u8,
    fonts_json_len: usize,
    out_result: *mut SubtitleFetchResult,
) -> u32 {
    if out_result.is_null() {
        return StageStatus::InvalidArg as u32;
    }
    // SAFETY: caller guarantees readable slices.
    let (Some(text), Some(fonts_json)) = (unsafe { bytes(text, text_len) }, unsafe {
        bytes(fonts_json, fonts_json_len)
    }) else {
        let res = SubtitleFetchResult::error(StageError::new(StageStatus::InvalidArg));
        // SAFETY: `out_result` was checked non-null just above; the caller guarantees it is writable (# Safety).
        unsafe { *out_result = res };
        return res.status;
    };

    let res = match catch_unwind(AssertUnwindSafe(|| {
        let fonts = if fonts_json.is_empty() {
            Vec::new()
        } else {
            parse_font_bundle(fonts_json)?
        };
        let unchanged = matches!(normalize_text(text), NormalizedText::Unchanged);
        let (text_buf, text_offset) = normalize_text_owned(text.to_vec());
        Ok::<_, StageError>((StagedSubtitle::new(text_buf, text_offset, fonts), unchanged))
    })) {
        Ok(Ok((staged, unchanged))) => SubtitleFetchResult {
            handle: Box::into_raw(Box::new(staged)),
            status: StageStatus::Ok as u32,
            font_status: StageStatus::Ok as u32,
            http_status: 0,
            font_http_status: 0,
            text_unchanged: u8::from(unchanged),
            _pad0: 0,
            _pad1: 0,
            _pad2: 0,
        },
        Ok(Err(err)) => SubtitleFetchResult::error(err),
        Err(_) => SubtitleFetchResult::error(StageError::new(StageStatus::InvalidJson)),
    };
    // SAFETY: checked non-null.
    unsafe { *out_result = res };
    res.status
}

/// Returns a borrowed slice over the normalized UTF-8 subtitle text.
///
/// # Safety
/// `handle` must be a live handle; `out_slice` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_subtitle_stage_text(
    handle: *const StagedSubtitle,
    out_slice: *mut SubtitleSlice,
) -> u32 {
    if out_slice.is_null() {
        return StageStatus::InvalidArg as u32;
    }
    // SAFETY: caller guarantees a live handle.
    let Some(staged) = (unsafe { handle.as_ref() }) else {
        return StageStatus::InvalidArg as u32;
    };
    let text = staged.text();
    // SAFETY: checked non-null.
    unsafe {
        *out_slice = SubtitleSlice {
            ptr: text.as_ptr(),
            len: text.len(),
        };
    }
    StageStatus::Ok as u32
}

/// Returns the number of decoded fonts in `handle` (0 for null).
///
/// # Safety
/// `handle` must be null or a live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_subtitle_stage_font_count(handle: *const StagedSubtitle) -> u32 {
    // SAFETY: caller guarantees null or live handle.
    unsafe { handle.as_ref() }.map_or(0, |staged| staged.fonts().len() as u32)
}

/// Returns borrowed slices for font `index` (UTF-8 name and raw font bytes).
///
/// # Safety
/// `handle` must be a live handle; `out_font` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_subtitle_stage_font(
    handle: *const StagedSubtitle,
    index: u32,
    out_font: *mut SubtitleFontSlice,
) -> u32 {
    if out_font.is_null() {
        return StageStatus::InvalidArg as u32;
    }
    // SAFETY: caller guarantees a live handle.
    let Some(staged) = (unsafe { handle.as_ref() }) else {
        return StageStatus::InvalidArg as u32;
    };
    let Some(font) = staged.fonts().get(index as usize) else {
        return StageStatus::InvalidArg as u32;
    };
    // SAFETY: checked non-null.
    unsafe {
        *out_font = SubtitleFontSlice {
            name_ptr: font.name.as_ptr(),
            name_len: font.name.len(),
            data_ptr: font.data.as_ptr(),
            data_len: font.data.len(),
        };
    }
    StageStatus::Ok as u32
}

/// Frees a `StagedSubtitle` handle.
///
/// # Safety
/// `handle` must be null or a handle from `bale_core_subtitle_stage_fetch` /
/// `bale_core_subtitle_stage_from_bytes` with no active borrows remaining.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_subtitle_stage_destroy(handle: *mut StagedSubtitle) {
    if !handle.is_null() {
        // SAFETY: owned pointer from `Box::into_raw`.
        unsafe { drop(Box::from_raw(handle)) };
    }
}

#[cfg(test)]
mod tests {
    use std::mem::{align_of, offset_of, size_of};

    use super::*;

    #[test]
    fn abi_layouts_are_fixed_and_padding_free() {
        assert_eq!(size_of::<SubtitleSlice>(), 2 * size_of::<usize>());
        assert_eq!(align_of::<SubtitleSlice>(), align_of::<usize>());
        assert_eq!(size_of::<SubtitleFontSlice>(), 4 * size_of::<usize>());
        assert_eq!(size_of::<SubtitleFetchResult>(), size_of::<usize>() + 16);
        assert_eq!(offset_of!(SubtitleFetchResult, status), size_of::<usize>());
        assert_eq!(
            offset_of!(SubtitleFetchResult, font_status),
            size_of::<usize>() + 4
        );
        assert_eq!(
            offset_of!(SubtitleFetchResult, http_status),
            size_of::<usize>() + 8
        );
        assert_eq!(
            offset_of!(SubtitleFetchResult, font_http_status),
            size_of::<usize>() + 10
        );
        assert_eq!(
            offset_of!(SubtitleFetchResult, text_unchanged),
            size_of::<usize>() + 12
        );
    }

    #[test]
    fn from_bytes_roundtrips_text_and_fonts() {
        let text = b"\xEF\xBB\xBF[Script Info]\n";
        let fonts = br#"{"items":[{"name":"A.ttf","data":"AQID"}]}"#;
        let mut res = SubtitleFetchResult::error(StageError::new(StageStatus::InvalidArg));
        // SAFETY: test: byte pointers come from slices that outlive the call, with their own lengths; `res` is a
        // writable local.
        let status = unsafe {
            bale_core_subtitle_stage_from_bytes(
                text.as_ptr(),
                text.len(),
                fonts.as_ptr(),
                fonts.len(),
                &mut res,
            )
        };
        assert_eq!(status, StageStatus::Ok as u32);
        assert_eq!(res.text_unchanged, 0);
        assert!(!res.handle.is_null());

        let mut slice = SubtitleSlice {
            ptr: ptr::null(),
            len: 0,
        };
        assert_eq!(
            // SAFETY: test: arguments are a live stage handle (or null with length 0) and out-pointers to locals that
            // outlive the call.
            unsafe { bale_core_subtitle_stage_text(res.handle, &mut slice) },
            StageStatus::Ok as u32
        );
        // SAFETY: test: `slice` was just filled by a successful stage call and points into the stage, which stays alive
        // until its destroy call below.
        let staged_text = unsafe { std::slice::from_raw_parts(slice.ptr, slice.len) };
        assert_eq!(staged_text, b"[Script Info]\n");

        assert_eq!(
            // SAFETY: test: arguments are a live stage handle (or null with length 0) and out-pointers to locals that
            // outlive the call.
            unsafe { bale_core_subtitle_stage_font_count(res.handle) },
            1
        );
        let mut font = SubtitleFontSlice {
            name_ptr: ptr::null(),
            name_len: 0,
            data_ptr: ptr::null(),
            data_len: 0,
        };
        assert_eq!(
            // SAFETY: test: arguments are a live stage handle (or null with length 0) and out-pointers to locals that
            // outlive the call.
            unsafe { bale_core_subtitle_stage_font(res.handle, 0, &mut font) },
            StageStatus::Ok as u32
        );
        assert_eq!(
            // SAFETY: test: `font` was just filled by a successful stage call and points into the stage, which stays
            // alive until its destroy call below.
            unsafe { std::slice::from_raw_parts(font.name_ptr, font.name_len) },
            b"A.ttf"
        );
        assert_eq!(
            // SAFETY: test: `font` was just filled by a successful stage call and points into the stage, which stays
            // alive until its destroy call below.
            unsafe { std::slice::from_raw_parts(font.data_ptr, font.data_len) },
            &[1, 2, 3]
        );

        // SAFETY: test: the handle came from a successful stage call above and is destroyed once.
        unsafe { bale_core_subtitle_stage_destroy(res.handle) };
    }

    #[test]
    fn from_raw_bytes_preserves_binary_bom_and_empty_slices() {
        let raw = [0xFFu8, 0xFE, 0x00, 0x01, 0xEF, 0xBB, 0xBF];
        let mut res = SubtitleFetchResult::error(StageError::new(StageStatus::InvalidArg));
        let status =
            // SAFETY: test: arguments are a live stage handle (or null with length 0) and out-pointers to locals that
            // outlive the call.
            unsafe { bale_core_subtitle_stage_from_raw_bytes(raw.as_ptr(), raw.len(), &mut res) };
        assert_eq!(status, StageStatus::Ok as u32);
        assert_eq!(res.text_unchanged, 1);
        assert!(!res.handle.is_null());

        let mut slice = SubtitleSlice {
            ptr: ptr::null(),
            len: 0,
        };
        assert_eq!(
            // SAFETY: test: arguments are a live stage handle (or null with length 0) and out-pointers to locals that
            // outlive the call.
            unsafe { bale_core_subtitle_stage_text(res.handle, &mut slice) },
            StageStatus::Ok as u32
        );
        assert_eq!(
            // SAFETY: test: `slice` was just filled by a successful stage call and points into the stage, which stays
            // alive until its destroy call below.
            unsafe { std::slice::from_raw_parts(slice.ptr, slice.len) },
            &raw
        );
        // SAFETY: test: the handle came from a successful stage call above and is destroyed once.
        unsafe { bale_core_subtitle_stage_destroy(res.handle) };

        let mut empty_res = SubtitleFetchResult::error(StageError::new(StageStatus::InvalidArg));
        assert_eq!(
            // SAFETY: test: arguments are a live stage handle (or null with length 0) and out-pointers to locals that
            // outlive the call.
            unsafe { bale_core_subtitle_stage_from_raw_bytes(ptr::null(), 0, &mut empty_res) },
            StageStatus::Ok as u32
        );
        assert!(!empty_res.handle.is_null());
        assert_eq!(
            // SAFETY: test: arguments are a live stage handle (or null with length 0) and out-pointers to locals that
            // outlive the call.
            unsafe { bale_core_subtitle_stage_text(empty_res.handle, &mut slice) },
            StageStatus::Ok as u32
        );
        assert_eq!(slice.len, 0);
        // SAFETY: test: the handle came from a successful stage call above and is destroyed once.
        unsafe { bale_core_subtitle_stage_destroy(empty_res.handle) };
    }
}
