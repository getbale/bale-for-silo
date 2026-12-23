//! The ABI for the rail model (`rail.rs`, docs/rust-port.md "Rail model (phase 1)"). Rails ask on every focus move and
//! layout pass, so the calls take `#[repr(C)]` structs and numbers, never JSON. They keep nothing: the caller passes its
//! [`SlotLayout`] by pointer.

use crate::rail::layout::{self, MeasureError, SlotMetrics};
use crate::rail::{ArtworkWindow, SlotLayout};

// ---- reading arguments ----

unsafe fn slice<'a, T>(ptr: *const T, len: i32) -> &'a [T] {
    match usize::try_from(len) {
        // SAFETY: the caller guarantees `len` readable elements at a non-null `ptr`.
        Ok(len) if len > 0 && !ptr.is_null() => unsafe { std::slice::from_raw_parts(ptr, len) },
        _ => &[],
    }
}

unsafe fn layout_at(layout: *const SlotLayout) -> Option<SlotLayout> {
    // SAFETY: the caller of this unsafe fn passes `layout` null or pointing to a readable SlotLayout; as_ref() turns
    // null into None.
    unsafe { layout.as_ref() }.copied()
}

// ---- slot layout ----

/// 0 and `out` written, or the rejected argument: 1 visibleSlots, 2 gap, 3 minBreathing, 4 heightOverWidth,
/// 5 canvasWidth, 6 safeInset, 7 does not fit (C# names visibleSlots), −1 for a null `out`.
///
/// # Safety
/// `out` is null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_layout_measure(
    visible_slots: i32,
    gap: f64,
    min_breathing: f64,
    height_over_width: f64,
    canvas_width: f64,
    safe_inset: f64,
    out: *mut SlotLayout,
) -> i32 {
    if out.is_null() {
        return -1;
    }
    match SlotLayout::measure(
        visible_slots,
        gap,
        min_breathing,
        height_over_width,
        canvas_width,
        safe_inset,
    ) {
        Ok(layout) => {
            // SAFETY: checked non-null; the caller guarantees it is writable.
            unsafe { out.write(layout) };
            0
        }
        Err(error) => match error {
            MeasureError::VisibleSlots => 1,
            MeasureError::Gap => 2,
            MeasureError::MinBreathing => 3,
            MeasureError::HeightOverWidth => 4,
            MeasureError::CanvasWidth => 5,
            MeasureError::SafeInset => 6,
            MeasureError::DoesNotFit => 7,
        },
    }
}

/// 1 and `out` written; 0 for a null pointer.
///
/// # Safety
/// `layout` readable, `out` writable (either may be null).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_layout_metrics(
    layout: *const SlotLayout,
    out: *mut SlotMetrics,
) -> u8 {
    // SAFETY: the caller passes `layout` null or pointing to a readable SlotLayout (# Safety above); layout_at() copies
    // it after a null check.
    match unsafe { layout_at(layout) } {
        Some(layout) if !out.is_null() => {
            // SAFETY: `out` was checked non-null (match guard or early return above); the caller guarantees it is
            // writable.
            unsafe { out.write(layout.metrics()) };
            1
        }
        _ => 0,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_rail_floor_to_half(value: f64) -> f64 {
    layout::floor_to_half(value)
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_rail_round_to_half(value: f64) -> f64 {
    layout::round_to_half(value)
}

/// # Safety
/// `layout` null or readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_layout_focused_start(
    layout: *const SlotLayout,
    focus_scale: f64,
    ring_outset: f64,
) -> f64 {
    // SAFETY: the caller passes `layout` null or pointing to a readable SlotLayout (# Safety above); layout_at() copies
    // it after a null check.
    unsafe { layout_at(layout) }.map_or(f64::NAN, |l| l.focused_start(focus_scale, ring_outset))
}

/// # Safety
/// `layout` null or readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_layout_focused_end(
    layout: *const SlotLayout,
    focus_scale: f64,
    ring_outset: f64,
) -> f64 {
    // SAFETY: the caller passes `layout` null or pointing to a readable SlotLayout (# Safety above); layout_at() copies
    // it after a null check.
    unsafe { layout_at(layout) }.map_or(f64::NAN, |l| l.focused_end(focus_scale, ring_outset))
}

/// # Safety
/// `layout` null or readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_layout_fits(
    layout: *const SlotLayout,
    focus_scale: f64,
    ring_outset: f64,
) -> u8 {
    // SAFETY: the caller passes `layout` null or pointing to a readable SlotLayout (# Safety above); layout_at() copies
    // it after a null check.
    unsafe { layout_at(layout) }
        .is_some_and(|l| l.fits_within_safe_lines(focus_scale, ring_outset))
        .into()
}

/// # Safety
/// `layout` null or readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_layout_snap_offset(
    layout: *const SlotLayout,
    item_count: i32,
    offset: f64,
) -> f64 {
    // SAFETY: the caller passes `layout` null or pointing to a readable SlotLayout (# Safety above); layout_at() copies
    // it after a null check.
    unsafe { layout_at(layout) }.map_or(f64::NAN, |l| l.snap_offset(item_count, offset))
}

/// # Safety
/// `layout` null or readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_layout_max_offset(
    layout: *const SlotLayout,
    item_count: i32,
) -> f64 {
    // SAFETY: the caller passes `layout` null or pointing to a readable SlotLayout (# Safety above); layout_at() copies
    // it after a null check.
    unsafe { layout_at(layout) }.map_or(f64::NAN, |l| l.max_offset(item_count))
}

/// # Safety
/// `layout` null or readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_layout_extent_width(
    layout: *const SlotLayout,
    item_count: i32,
) -> f64 {
    // SAFETY: the caller passes `layout` null or pointing to a readable SlotLayout (# Safety above); layout_at() copies
    // it after a null check.
    unsafe { layout_at(layout) }.map_or(f64::NAN, |l| l.extent_width(item_count))
}

/// # Safety
/// `layout` null or readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_layout_scroll_offset(
    layout: *const SlotLayout,
    item_index: i32,
    item_count: i32,
    current_offset: f64,
) -> f64 {
    // SAFETY: the caller passes `layout` null or pointing to a readable SlotLayout (# Safety above); layout_at() copies
    // it after a null check.
    unsafe { layout_at(layout) }.map_or(f64::NAN, |l| {
        l.scroll_offset(item_index, item_count, current_offset)
    })
}

/// 1 and `out` written, or 0 for "not yet" (C#'s null).
///
/// # Safety
/// `layout` null or readable, `out` null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_layout_restore_offset(
    layout: *const SlotLayout,
    saved_offset: f64,
    item_index: i32,
    item_count: i32,
    scrollable_width: f64,
    force: u8,
    out: *mut f64,
) -> u8 {
    // SAFETY: the caller passes `layout` null or pointing to a readable SlotLayout (# Safety above); layout_at() copies
    // it after a null check.
    let target = unsafe { layout_at(layout) }.and_then(|l| {
        l.restore_offset(
            saved_offset,
            item_index,
            item_count,
            scrollable_width,
            force != 0,
        )
    });
    match target {
        Some(target) if !out.is_null() => {
            // SAFETY: `out` was checked non-null (match guard or early return above); the caller guarantees it is
            // writable.
            unsafe { out.write(target) };
            1
        }
        _ => 0,
    }
}

/// # Safety
/// `layout` null or readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_artwork_window(
    layout: *const SlotLayout,
    count: i32,
    offset: f64,
    viewport_width: f64,
) -> ArtworkWindow {
    // SAFETY: the caller passes `layout` null or pointing to a readable SlotLayout (# Safety above); layout_at() copies
    // it after a null check.
    unsafe { layout_at(layout) }.map_or_else(ArtworkWindow::default, |l| {
        ArtworkWindow::for_rail(&l, count, offset, viewport_width)
    })
}

// ---- PM-Series-3/4/6: continuous episode rail ----

/// Writes wanted and contiguous loaded bounds (exclusive end), in that order.
///
/// # Safety
/// `counts` points to `count` readable integers; `bounds` has four writable integers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_season_window(
    counts: *const i32,
    count: i32,
    shown: i32,
    bounds: *mut i32,
) {
    use crate::rail::seasons;
    // SAFETY: the caller guarantees `count` readable elements at `counts` (# Safety above); slice() returns empty for
    // null or a non-positive length.
    let counts = unsafe { slice(counts, count) };
    let shown = shown.clamp(0, count.saturating_sub(1).max(0)) as usize;
    let wanted = seasons::wanted(counts.len(), shown);
    let loaded = seasons::loaded(counts, shown);
    // SAFETY: the caller supplies four writable elements.
    unsafe {
        bounds.copy_from_nonoverlapping(
            [
                wanted.start as i32,
                wanted.end as i32,
                loaded.start as i32,
                loaded.end as i32,
            ]
            .as_ptr(),
            4,
        );
    }
}

/// Writes a season's card range; returns zero for an unloaded or invalid season.
///
/// # Safety
/// `counts` points to `count` readable integers; `bounds` has two writable integers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_season_cards(
    counts: *const i32,
    count: i32,
    season: i32,
    bounds: *mut i32,
) -> i32 {
    // SAFETY: the caller guarantees `count` readable elements at `counts` (# Safety above); slice() returns empty for
    // null or a non-positive length.
    let Some(range) = crate::rail::seasons::cards(unsafe { slice(counts, count) }, season as usize)
    else {
        return 0;
    };
    // SAFETY: the caller supplies two writable elements.
    unsafe { bounds.copy_from_nonoverlapping([range.start, range.end].as_ptr(), 2) };
    1
}

/// The season that contains an episode index, or −1.
///
/// # Safety
/// `counts` points to `count` readable integers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_season_at(
    counts: *const i32,
    count: i32,
    index: i32,
) -> i32 {
    // SAFETY: the caller guarantees `count` readable elements at `counts` (# Safety above); slice() returns empty for
    // null or a non-positive length.
    crate::rail::seasons::season_at(unsafe { slice(counts, count) }, index)
        .map_or(-1, |season| season as i32)
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_rail_season_offset_delta(
    old_index: i32,
    new_index: i32,
    pitch: f64,
) -> f64 {
    crate::rail::seasons::offset_delta(old_index, new_index, pitch)
}
