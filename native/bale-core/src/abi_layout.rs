//! Allocation-free C ABI for TV layout tokens and formulas (docs/rust-port.md, slice 12).
//! Mirrors `BaleCoreLayout.cs`.

use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::layout_helpers;
use crate::layout_tokens::{self, LayoutError, LayoutPlatform, LayoutTokensTable};

pub const LAYOUT_OK: i32 = 0;
pub const LAYOUT_ERR_INVALID_WIDTH: i32 = 1;
pub const LAYOUT_ERR_INVALID_HEIGHT: i32 = 2;
pub const LAYOUT_ERR_INVALID_STEP: i32 = 3;
pub const LAYOUT_ERR_INVALID_SAFE_SIDE: i32 = 4;
pub const LAYOUT_ERR_INVALID_SAFE_TOP: i32 = 5;
pub const LAYOUT_ERR_NON_FINITE: i32 = 6;
pub const LAYOUT_ERR_TOO_LITTLE_ROOM: i32 = 7;

unsafe fn utf16_slice<'a>(chars: *const u16, len: i32) -> Option<&'a [u16]> {
    if len < 0 {
        return None;
    }
    if len == 0 {
        return Some(&[]);
    }
    if chars.is_null() {
        return None;
    }
    // SAFETY: caller guarantees `len` readable UTF-16 code units at `chars`.
    Some(unsafe { std::slice::from_raw_parts(chars, len as usize) })
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_layout_abi_version() -> u32 {
    1
}

/// Computes the full `LayoutTokensTable` for `platform` once into `out`.
///
/// # Safety
/// `out` must point to writable memory for a `LayoutTokensTable`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_layout_tokens_compute(
    platform: LayoutPlatform,
    out: *mut LayoutTokensTable,
) -> i32 {
    if out.is_null() {
        return -1;
    }
    catch_unwind(AssertUnwindSafe(|| {
        match layout_tokens::compute(platform) {
            Ok(table) => {
                // SAFETY: caller guarantees `out` is valid and writable.
                unsafe { *out = table };
                LAYOUT_OK
            }
            Err(LayoutError::InvalidWidth) => LAYOUT_ERR_INVALID_WIDTH,
            Err(LayoutError::InvalidHeight) => LAYOUT_ERR_INVALID_HEIGHT,
            Err(LayoutError::InvalidStep) => LAYOUT_ERR_INVALID_STEP,
            Err(LayoutError::InvalidSafeSide) => LAYOUT_ERR_INVALID_SAFE_SIDE,
            Err(LayoutError::InvalidSafeTop) => LAYOUT_ERR_INVALID_SAFE_TOP,
            Err(LayoutError::NonFinite) => LAYOUT_ERR_NON_FINITE,
            Err(LayoutError::TooLittleRoomForCard) => LAYOUT_ERR_TOO_LITTLE_ROOM,
        }
    }))
    .unwrap_or(-1)
}

/// Fills `count` card slot left positions into `out`.
///
/// # Safety
/// When `count > 0`, `out` must point to `count` writable `f64` elements.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_layout_fill_positions(
    first_left: f64,
    pitch: f64,
    out: *mut f64,
    count: i32,
) {
    if out.is_null() || count <= 0 {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: caller guarantees `out` has `count` writable `f64` elements.
        let slice = unsafe { std::slice::from_raw_parts_mut(out, count as usize) };
        layout_tokens::fill_card_positions(first_left, pitch, slice);
    }));
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_layout_snap(value: f64, step: f64) -> f64 {
    catch_unwind(|| layout_tokens::snap(value, step)).unwrap_or(f64::NAN)
}

// ---- AccentMark ----

/// Parses `#RGB` or `#RRGGBB` into `out_argb`, returning 1 when valid or 0 otherwise.
///
/// # Safety
/// When `len > 0`, `chars` must point to `len` readable `u16` values. `out_argb` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_layout_accent_parse(
    chars: *const u16,
    len: i32,
    out_argb: *mut u32,
) -> u8 {
    if out_argb.is_null() {
        return 0;
    }
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: caller guarantees `chars`/`len` validity.
        let input = unsafe { utf16_slice(chars, len) };
        match input.and_then(layout_helpers::accent_parse_utf16) {
            Some(argb) => {
                // SAFETY: `out_argb` was checked non-null and caller guarantees writability.
                unsafe { *out_argb = argb };
                1
            }
            None => 0,
        }
    }))
    .unwrap_or(0)
}

/// Derives the 3:1 non-text accent mark ARGB value from a server color string (`len < 0` for null).
///
/// # Safety
/// When `len > 0`, `chars` must point to `len` readable `u16` values.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_layout_accent_from_server_color(
    chars: *const u16,
    len: i32,
) -> u32 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: caller guarantees `chars`/`len` validity.
        layout_helpers::accent_from_server_color(unsafe { utf16_slice(chars, len) })
    }))
    .unwrap_or(0xFFE3_B54B)
}

/// Derives the 4.5:1 accent text ARGB value from a server color string (`len < 0` for null).
///
/// # Safety
/// When `len > 0`, `chars` must point to `len` readable `u16` values.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_layout_accent_text_from_server_color(
    chars: *const u16,
    len: i32,
) -> u32 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: caller guarantees `chars`/`len` validity.
        layout_helpers::accent_text_from_server_color(unsafe { utf16_slice(chars, len) })
    }))
    .unwrap_or(0xFFE3_B54B)
}

/// Derives the accent backdrop ARGB value from a server color string (`len < 0` for null).
///
/// # Safety
/// When `len > 0`, `chars` must point to `len` readable `u16` values.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_layout_accent_backdrop_from_server_color(
    chars: *const u16,
    len: i32,
) -> u32 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: caller guarantees `chars`/`len` validity.
        layout_helpers::accent_backdrop_from_server_color(unsafe { utf16_slice(chars, len) })
    }))
    .unwrap_or(0xFF0C_0D10)
}
