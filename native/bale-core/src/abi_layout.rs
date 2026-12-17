//! Allocation-free C ABI for TV layout tokens and formulas (docs/rust-port.md, slice 12).
//! Mirrors `BaleCoreLayout.cs`.

use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::layout_helpers::{
    self, AZ_ENTRY_COUNT, NativeAzColumnRow, NativeEdgeFadeMask, NativeOverlayMenuLayout,
    NativeOverlayMenuViewport, NativeTopBarMark, NativeTopBarTabState,
};
use crate::layout_tokens::{self, LayoutBand, LayoutError, LayoutPlatform, LayoutTokensTable};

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

unsafe fn f64_slice<'a>(ptr: *const f64, len: i32) -> &'a [f64] {
    if len <= 0 || ptr.is_null() {
        return &[];
    }
    // SAFETY: caller guarantees `len` readable `f64` elements at `ptr`.
    unsafe { std::slice::from_raw_parts(ptr, len as usize) }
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

// ---- EdgeFadeMask ----

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_layout_edge_ramp_opacity(
    opaque: f64,
    clear: f64,
    position: f64,
) -> f64 {
    catch_unwind(|| layout_helpers::edge_ramp_opacity(opaque, clear, position)).unwrap_or(1.0)
}

/// Computes `EdgeFadeMask.Opacity(position)`.
///
/// # Safety
/// `mask` must point to a valid `NativeEdgeFadeMask`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_layout_edge_fade_opacity(
    mask: *const NativeEdgeFadeMask,
    position: f64,
) -> f64 {
    // SAFETY: the caller passes `mask` null or pointing to a readable value for the length of this call (# Safety);
    // as_ref() turns null into None.
    let Some(mask) = (unsafe { mask.as_ref() }) else {
        return 1.0;
    };
    catch_unwind(AssertUnwindSafe(|| {
        layout_helpers::edge_fade_opacity(mask, position)
    }))
    .unwrap_or(1.0)
}

/// Computes `EdgeFadeMask.ForRow`.
///
/// # Safety
/// `tokens` must point to a valid `LayoutTokensTable`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_layout_edge_fade_for_row(
    tokens: *const LayoutTokensTable,
    left: f64,
    width: f64,
) -> NativeEdgeFadeMask {
    // SAFETY: the caller passes `tokens` null or pointing to a readable value for the length of this call (# Safety);
    // as_ref() turns null into None.
    let Some(tokens) = (unsafe { tokens.as_ref() }) else {
        return NativeEdgeFadeMask::default();
    };
    catch_unwind(AssertUnwindSafe(|| {
        layout_helpers::edge_fade_for_row(tokens, left, width)
    }))
    .unwrap_or_default()
}

/// Computes `EdgeFadeMask.ForGrid(..., alignedGrid)`.
///
/// # Safety
/// `tokens` must point to a valid `LayoutTokensTable`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_layout_edge_fade_for_grid(
    tokens: *const LayoutTokensTable,
    top: f64,
    height: f64,
    aligned_grid: u8,
) -> NativeEdgeFadeMask {
    // SAFETY: the caller passes `tokens` null or pointing to a readable value for the length of this call (# Safety);
    // as_ref() turns null into None.
    let Some(tokens) = (unsafe { tokens.as_ref() }) else {
        return NativeEdgeFadeMask::default();
    };
    catch_unwind(AssertUnwindSafe(|| {
        layout_helpers::edge_fade_for_grid(tokens, top, height, aligned_grid != 0)
    }))
    .unwrap_or_default()
}

/// Computes `EdgeFadeMask.ForGrid(..., LayoutBand topFade)`.
///
/// # Safety
/// `tokens` must point to a valid `LayoutTokensTable`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_layout_edge_fade_for_grid_band(
    tokens: *const LayoutTokensTable,
    top: f64,
    height: f64,
    top_fade: LayoutBand,
) -> NativeEdgeFadeMask {
    // SAFETY: the caller passes `tokens` null or pointing to a readable value for the length of this call (# Safety);
    // as_ref() turns null into None.
    let Some(tokens) = (unsafe { tokens.as_ref() }) else {
        return NativeEdgeFadeMask::default();
    };
    catch_unwind(AssertUnwindSafe(|| {
        layout_helpers::edge_fade_for_grid_band(tokens, top, height, top_fade)
    }))
    .unwrap_or_default()
}

// ---- OverlayMenuLayout ----

/// Computes `OverlayMenuLayout.ForDetail`.
///
/// # Safety
/// `tokens` must point to a valid `LayoutTokensTable`; when `row_count > 0`, `row_heights` must
/// point to `row_count` readable `f64` elements.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_layout_overlay_for_detail(
    tokens: *const LayoutTokensTable,
    opener_bottom: f64,
    row_heights: *const f64,
    row_count: i32,
    has_header: u8,
    divider_height: f64,
) -> NativeOverlayMenuLayout {
    // SAFETY: the caller passes `tokens` null or pointing to a readable value for the length of this call (# Safety);
    // as_ref() turns null into None.
    let Some(tokens) = (unsafe { tokens.as_ref() }) else {
        return NativeOverlayMenuLayout::default();
    };
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: caller guarantees `row_heights`/`row_count` validity.
        let rows = unsafe { f64_slice(row_heights, row_count) };
        layout_helpers::overlay_for_detail(
            tokens,
            opener_bottom,
            rows,
            has_header != 0,
            divider_height,
        )
    }))
    .unwrap_or_default()
}

/// Computes `OverlayMenuLayout.ForCalendarFilter`.
///
/// # Safety
/// `tokens` must point to a valid `LayoutTokensTable`; when `row_count > 0`, `row_heights` must
/// point to `row_count` readable `f64` elements.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_layout_overlay_for_calendar_filter(
    tokens: *const LayoutTokensTable,
    opener_bottom: f64,
    row_heights: *const f64,
    row_count: i32,
    has_header: u8,
) -> NativeOverlayMenuLayout {
    // SAFETY: the caller passes `tokens` null or pointing to a readable value for the length of this call (# Safety);
    // as_ref() turns null into None.
    let Some(tokens) = (unsafe { tokens.as_ref() }) else {
        return NativeOverlayMenuLayout::default();
    };
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: caller guarantees `row_heights`/`row_count` validity.
        let rows = unsafe { f64_slice(row_heights, row_count) };
        layout_helpers::overlay_for_calendar_filter(tokens, opener_bottom, rows, has_header != 0)
    }))
    .unwrap_or_default()
}

/// Computes `OverlayMenuLayout.ForCard`.
///
/// # Safety
/// `tokens` must point to a valid `LayoutTokensTable`; when `row_count > 0`, `row_heights` must
/// point to `row_count` readable `f64` elements.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_layout_overlay_for_card(
    tokens: *const LayoutTokensTable,
    card_left: f64,
    card_top: f64,
    card_width: f64,
    row_heights: *const f64,
    row_count: i32,
) -> NativeOverlayMenuLayout {
    // SAFETY: the caller passes `tokens` null or pointing to a readable value for the length of this call (# Safety);
    // as_ref() turns null into None.
    let Some(tokens) = (unsafe { tokens.as_ref() }) else {
        return NativeOverlayMenuLayout::default();
    };
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: caller guarantees `row_heights`/`row_count` validity.
        let rows = unsafe { f64_slice(row_heights, row_count) };
        layout_helpers::overlay_for_card(tokens, card_left, card_top, card_width, rows)
    }))
    .unwrap_or_default()
}

/// Computes `OverlayMenuLayout.Viewport`.
///
/// # Safety
/// When `row_count > 0`, `row_heights` must point to `row_count` readable `f64` elements.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_layout_overlay_viewport(
    is_capped: u8,
    rows_height: f64,
    step: f64,
    row_heights: *const f64,
    row_count: i32,
    previous_first: i32,
    focused_row: i32,
) -> NativeOverlayMenuViewport {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: caller guarantees `row_heights`/`row_count` validity.
        let rows = unsafe { f64_slice(row_heights, row_count) };
        layout_helpers::overlay_viewport(
            is_capped != 0,
            rows_height,
            step,
            rows,
            previous_first,
            focused_row,
        )
    }))
    .unwrap_or_default()
}

// ---- AzColumnLayout ----

/// Computes all 28 rows of `AzColumnLayout.Rows(tokens, highlight)` into `out_rows`.
/// Returns 0 on success, 1 when `highlight` is out of range, or -1 on null pointer / panic.
///
/// # Safety
/// `tokens` must point to a valid `LayoutTokensTable` and `out_rows` to 28 writable `NativeAzColumnRow`s.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_layout_az_column_rows(
    tokens: *const LayoutTokensTable,
    highlight: i32,
    out_rows: *mut NativeAzColumnRow,
) -> i32 {
    // SAFETY: the caller passes `tokens` null or pointing to a readable value for the length of this call (# Safety);
    // as_ref() turns null into None.
    let Some(tokens) = (unsafe { tokens.as_ref() }) else {
        return -1;
    };
    if out_rows.is_null() {
        return -1;
    }
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: caller guarantees `out_rows` has `AZ_ENTRY_COUNT` writable elements.
        let slice = unsafe { &mut *(out_rows as *mut [NativeAzColumnRow; AZ_ENTRY_COUNT]) };
        if layout_helpers::az_column_rows(tokens, highlight, slice) {
            LAYOUT_OK
        } else {
            1
        }
    }))
    .unwrap_or(-1)
}

// ---- TopBarTab / TopBarLayout ----

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_layout_top_bar_tab_state_resolve(
    tab: i32,
    current: i32,
    focused: i32,
    bar_focused: u8,
) -> NativeTopBarTabState {
    catch_unwind(|| {
        layout_helpers::top_bar_tab_state_resolve(
            tab,
            (current >= 0).then_some(current),
            (focused >= 0).then_some(focused),
            bar_focused != 0,
        )
    })
    .unwrap_or_default()
}

/// Computes `TopBarLayout.Destination(page, library)`. Pass `page_len < 0` for null `page` and
/// `library < 0` for null `library`.
///
/// # Safety
/// When `page_len > 0`, `page_chars` must point to `page_len` readable `u16` values.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_layout_top_bar_destination(
    page_chars: *const u16,
    page_len: i32,
    library: i32,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: caller guarantees `page_chars`/`page_len` validity.
        let page = unsafe { utf16_slice(page_chars, page_len) };
        layout_helpers::top_bar_destination(page, (library >= 0).then_some(library))
    }))
    .unwrap_or(layout_helpers::TOP_BAR_TAB_HOME)
}

/// Computes `TopBarLayout.IconInset(tokens)`.
///
/// # Safety
/// `tokens` must point to a valid `LayoutTokensTable`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_layout_top_bar_icon_inset(
    tokens: *const LayoutTokensTable,
) -> f64 {
    // SAFETY: the caller passes `tokens` null or pointing to a readable value for the length of this call (# Safety);
    // as_ref() turns null into None.
    let Some(tokens) = (unsafe { tokens.as_ref() }) else {
        return f64::NAN;
    };
    catch_unwind(AssertUnwindSafe(|| {
        layout_helpers::top_bar_icon_inset(tokens)
    }))
    .unwrap_or(f64::NAN)
}

/// Computes `TopBarLayout.LabelLeft(tokens)`.
///
/// # Safety
/// `tokens` must point to a valid `LayoutTokensTable`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_layout_top_bar_label_left(
    tokens: *const LayoutTokensTable,
) -> f64 {
    // SAFETY: the caller passes `tokens` null or pointing to a readable value for the length of this call (# Safety);
    // as_ref() turns null into None.
    let Some(tokens) = (unsafe { tokens.as_ref() }) else {
        return f64::NAN;
    };
    catch_unwind(AssertUnwindSafe(|| {
        layout_helpers::top_bar_label_left(tokens)
    }))
    .unwrap_or(f64::NAN)
}

/// Computes `TopBarLayout.Width(tokens, expanded, labelWidth)`.
///
/// # Safety
/// `tokens` must point to a valid `LayoutTokensTable`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_layout_top_bar_width(
    tokens: *const LayoutTokensTable,
    expanded: u8,
    label_width: f64,
) -> f64 {
    // SAFETY: the caller passes `tokens` null or pointing to a readable value for the length of this call (# Safety);
    // as_ref() turns null into None.
    let Some(tokens) = (unsafe { tokens.as_ref() }) else {
        return f64::NAN;
    };
    catch_unwind(AssertUnwindSafe(|| {
        layout_helpers::top_bar_width(tokens, expanded != 0, label_width)
    }))
    .unwrap_or(f64::NAN)
}

/// Computes `TopBarLayout.Mark(tokens, expanded, labelWidth)`.
///
/// # Safety
/// `tokens` must point to a valid `LayoutTokensTable`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_layout_top_bar_mark(
    tokens: *const LayoutTokensTable,
    expanded: u8,
    label_width: f64,
) -> NativeTopBarMark {
    // SAFETY: the caller passes `tokens` null or pointing to a readable value for the length of this call (# Safety);
    // as_ref() turns null into None.
    let Some(tokens) = (unsafe { tokens.as_ref() }) else {
        return NativeTopBarMark::default();
    };
    catch_unwind(AssertUnwindSafe(|| {
        layout_helpers::top_bar_mark(tokens, expanded != 0, label_width)
    }))
    .unwrap_or_default()
}
