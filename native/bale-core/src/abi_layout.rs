//! Allocation-free C ABI for TV layout tokens and formulas (docs/rust-port.md, slice 12).
//! Mirrors `BaleCoreLayout.cs`.

use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::layout_tokens::{self, LayoutError, LayoutPlatform, LayoutTokensTable};

pub const LAYOUT_OK: i32 = 0;
pub const LAYOUT_ERR_INVALID_WIDTH: i32 = 1;
pub const LAYOUT_ERR_INVALID_HEIGHT: i32 = 2;
pub const LAYOUT_ERR_INVALID_STEP: i32 = 3;
pub const LAYOUT_ERR_INVALID_SAFE_SIDE: i32 = 4;
pub const LAYOUT_ERR_INVALID_SAFE_TOP: i32 = 5;
pub const LAYOUT_ERR_NON_FINITE: i32 = 6;
pub const LAYOUT_ERR_TOO_LITTLE_ROOM: i32 = 7;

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

/// Computes `LayoutTokens.DialogButtonWidth(buttonCount)`.
///
/// # Safety
/// `out` must point to a writable `f64`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_layout_dialog_button_width(
    dialog_inner_width: f64,
    gap_medium: f64,
    step: f64,
    button_count: i32,
    out: *mut f64,
) -> i32 {
    if out.is_null() {
        return -1;
    }
    catch_unwind(AssertUnwindSafe(|| {
        match layout_tokens::dialog_button_width(dialog_inner_width, gap_medium, step, button_count)
        {
            Some(width) => {
                // SAFETY: caller guarantees `out` is valid and writable.
                unsafe { *out = width };
                LAYOUT_OK
            }
            None => 1,
        }
    }))
    .unwrap_or(-1)
}
