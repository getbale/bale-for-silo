//! The handle ABI for the rail model (`rail.rs`, docs/rust-port.md "Rail model (phase 1)"). Rails ask on every
//! focus move and layout pass, so the calls take `#[repr(C)]` structs, numbers and UTF-16 ids (C#'s own strings,
//! compared ordinally), never JSON; only the debug read-out of the focus store's zones comes back as JSON.
//!
//! Layout math is stateless: the caller passes its [`SlotLayout`] by pointer. The focus store lives
//! behind a handle (`create`/`with`/`destroy` from `abi_meters`), a `Mutex`; a null handle or a caught panic
//! returns the call's fallback (NaN, 0 or −1).

use std::sync::Mutex;

use serde::Serialize;

use crate::abi_meters::{create, destroy, with};
use crate::rail::layout::{self, MeasureError, SlotMetrics};
use crate::rail::{ArtworkWindow, FocusMemory, FocusPosition, Id, SlotLayout};

/// A UTF-16 string: `len` code units at `chars` (dangling allowed when `len` is 0). A null `chars` with `len` −1 is
/// C#'s null.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Utf16 {
    pub chars: *const u16,
    pub len: i32,
}

/// `count` strings, back to back in `chars`, the i-th `lengths[i]` code units long.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Utf16List {
    pub chars: *const u16,
    pub lengths: *const i32,
    pub count: i32,
}

// ---- reading arguments ----

unsafe fn slice<'a, T>(ptr: *const T, len: i32) -> &'a [T] {
    match usize::try_from(len) {
        // SAFETY: the caller guarantees `len` readable elements at a non-null `ptr`.
        Ok(len) if len > 0 && !ptr.is_null() => unsafe { std::slice::from_raw_parts(ptr, len) },
        _ => &[],
    }
}

unsafe fn text(value: Utf16) -> Option<Id> {
    if value.len < 0 {
        return None;
    }
    // SAFETY: the caller's Utf16List keeps the sum of `lengths` code units at `chars` (this fn's contract); slice()
    // returns empty for null or a non-positive total.
    Some(unsafe { slice(value.chars, value.len) }.to_vec())
}

unsafe fn list(value: &Utf16List) -> Vec<Id> {
    // SAFETY: the caller's Utf16List keeps `count` lengths at `lengths` (this fn's contract); slice() returns empty for
    // null or a non-positive count.
    let lengths = unsafe { slice(value.lengths, value.count) };
    let total: i64 = lengths.iter().map(|&l| i64::from(l.max(0))).sum();
    // SAFETY: the caller's Utf16List keeps the sum of `lengths` code units at `chars` (this fn's contract); slice()
    // returns empty for null or a non-positive total.
    let chars = unsafe { slice(value.chars, i32::try_from(total).unwrap_or(0)) };
    let mut at = 0usize;
    lengths
        .iter()
        .map(|&len| {
            let len = usize::try_from(len).unwrap_or(0);
            let end = (at + len).min(chars.len());
            let id = chars[at.min(end)..end].to_vec();
            at = end;
            id
        })
        .collect()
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

// ---- focus memory ----

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_rail_memory_create() -> *mut Mutex<FocusMemory> {
    create(FocusMemory::default())
}

/// # Safety
/// A handle from `bale_core_rail_memory_create`, released once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_memory_destroy(handle: *mut Mutex<FocusMemory>) {
    // SAFETY: the caller passes a handle from the matching create call and releases it exactly once (# Safety above);
    // destroy() ignores null.
    unsafe { destroy(handle) }
}

/// # Safety
/// A live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_memory_note_input(handle: *mut Mutex<FocusMemory>) {
    // SAFETY: `handle` is null or a live handle from the matching create call, per this function's # Safety contract;
    // with() turns null into the fallback and locks the handle's Mutex.
    unsafe { with(handle, (), FocusMemory::note_input) }
}

/// # Safety
/// A live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_memory_has_input(handle: *mut Mutex<FocusMemory>) -> u8 {
    // SAFETY: `handle` is null or a live handle from the matching create call, per this function's # Safety contract;
    // with() turns null into the fallback and locks the handle's Mutex.
    unsafe { with(handle, 0, |m| u8::from(m.has_input())) }
}

/// Remembers a card of a rail by its id, place and slot; `focused` says that focus is in this rail.
///
/// # Safety
/// A live handle, readable UTF-16 ids and layout.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_memory_remember_card(
    handle: *mut Mutex<FocusMemory>,
    zone: Utf16,
    item: Utf16,
    index: i32,
    slot: i32,
    layout: *const SlotLayout,
    focused: u8,
) -> u8 {
    // SAFETY: the caller passes `layout` null or pointing to a readable SlotLayout (# Safety above); layout_at() copies
    // it after a null check.
    let Some(layout) = (unsafe { layout_at(layout) }) else {
        return 0;
    };
    // SAFETY: the caller's Utf16 arguments point to `len` readable code units or carry len -1 for null (# Safety
    // above); text() checks len first.
    let (Some(zone), Some(item)) = (unsafe { text(zone) }, unsafe { text(item) }) else {
        return 0;
    };
    // SAFETY: `handle` is null or a live handle from the matching create call, per this function's # Safety contract;
    // with() turns null into the fallback and locks the handle's Mutex.
    unsafe {
        with(handle, 0, |memory| {
            memory.remember_card(&zone, item, index, slot, &layout, focused != 0);
            1
        })
    }
}

/// Resolve an already ordered rail, including its identity-less placeholder slots.
///
/// # Safety
/// A live handle, readable UTF-16 ids and layout; `out` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_memory_resolve_cards(
    handle: *mut Mutex<FocusMemory>,
    zone: Utf16,
    ids: *const Utf16List,
    layout: *const SlotLayout,
    out: *mut FocusPosition,
) -> u8 {
    let (Some(zone), Some(ids), Some(layout), false) = (
        // SAFETY: the caller's Utf16 arguments point to `len` readable code units or carry len -1 for null (# Safety
        // above); text() checks len first.
        unsafe { text(zone) },
        // SAFETY: the caller passes `ids` null or pointing to a readable value for the length of this call (# Safety);
        // as_ref() turns null into None.
        unsafe { ids.as_ref() },
        // SAFETY: the caller passes `layout` null or pointing to a readable SlotLayout (# Safety above); layout_at()
        // copies it after a null check.
        unsafe { layout_at(layout) },
        out.is_null(),
    ) else {
        return 0;
    };
    // SAFETY: the Utf16List came from the caller's argument, which keeps `count` lengths and their code units readable
    // for this call; list() reads through slice(), which ignores null.
    let items = unsafe { list(ids) };
    // SAFETY: `handle` is null or a live handle from the matching create call, per this function's # Safety contract;
    // with() turns null into the fallback and locks the handle's Mutex.
    unsafe {
        with(handle, 0, |memory| {
            if memory.zone(&zone).is_none() || items.is_empty() {
                return 0;
            }
            out.write(memory.resolve_item(&zone, &items, &layout));
            1
        })
    }
}

/// The focused zone's id as UTF-16LE bytes in a buffer for `bale_core_free`: 1, or 0 when there is none.
///
/// # Safety
/// A live handle; `output` and `output_len` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_memory_focused_zone(
    handle: *mut Mutex<FocusMemory>,
    output: *mut *mut u8,
    output_len: *mut usize,
) -> u8 {
    // SAFETY: `handle` is null or a live handle from the matching create call, per this function's # Safety contract;
    // with() turns null into the fallback and locks the handle's Mutex.
    let zone = unsafe { with(handle, None, |m| m.focused_zone().cloned()) };
    match zone {
        Some(zone) if !output.is_null() && !output_len.is_null() => {
            let bytes: Vec<u8> = zone.iter().flat_map(|unit| unit.to_le_bytes()).collect();
            // SAFETY: both out-pointers were checked non-null in the match guard, and the caller guarantees they are
            // writable.
            unsafe { give(bytes, output, output_len) };
            1
        }
        _ => 0,
    }
}

#[derive(Serialize)]
struct ZoneJson {
    zone: String,
    item_id: String,
    index_hint: i32,
    slot_hint: i32,
}

/// The remembered zones as JSON (`[{zone, item_id, index_hint, slot_hint}]`), for the debug read-out (§6.7 rule 7): a
/// buffer for `bale_core_free`. Ids with unpaired surrogates come out with U+FFFD. 1, or 0.
///
/// # Safety
/// A live handle; `output` and `output_len` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_memory_zones(
    handle: *mut Mutex<FocusMemory>,
    output: *mut *mut u8,
    output_len: *mut usize,
) -> u8 {
    // SAFETY: `handle` is null or a live handle from the matching create call, per this function's # Safety contract;
    // with() turns null into the fallback and locks the handle's Mutex.
    let zones = unsafe {
        with(handle, None, |m| {
            let zones: Vec<ZoneJson> = m
                .zones()
                .iter()
                .map(|(zone, item)| ZoneJson {
                    zone: String::from_utf16_lossy(zone),
                    item_id: String::from_utf16_lossy(&item.item_id),
                    index_hint: item.index_hint,
                    slot_hint: item.slot_hint,
                })
                .collect();
            serde_json::to_vec(&zones).ok()
        })
    };
    match zones {
        Some(json) if !output.is_null() && !output_len.is_null() => {
            // SAFETY: both out-pointers were checked non-null in the match guard, and the caller guarantees they are
            // writable.
            unsafe { give(json, output, output_len) };
            1
        }
        _ => 0,
    }
}

unsafe fn give(bytes: Vec<u8>, output: *mut *mut u8, output_len: *mut usize) {
    let bytes = bytes.into_boxed_slice();
    // SAFETY: the caller checked both are non-null and writable.
    unsafe {
        *output_len = bytes.len();
        *output = Box::into_raw(bytes).cast();
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// `value` lives as long as what the result is passed to.
    fn text_of(value: &[u16]) -> Utf16 {
        Utf16 {
            chars: value.as_ptr(),
            len: value.len() as i32,
        }
    }

    #[test]
    fn the_memory_handle_remembers_by_utf16_identity() {
        let layout = SlotLayout::home_poster();
        let zone: Vec<u16> = "recent".encode_utf16().collect();
        // Two different unpaired surrogates are two ids.
        let cards = [vec![0x61], vec![0xD800], vec![0xD801]];
        let (joined, lengths) = (cards.concat(), [1, 1, 1]);
        let ids = Utf16List {
            chars: joined.as_ptr(),
            lengths: lengths.as_ptr(),
            count: 3,
        };
        let (zone, card) = (text_of(&zone), text_of(&cards[2]));
        // SAFETY: test: every handle comes from the matching create call above and is destroyed once at the end;
        // pointer arguments point to locals that outlive each call.
        unsafe {
            let memory = bale_core_rail_memory_create();
            let mut position = FocusPosition::default();
            let resolve =
                |out| bale_core_rail_memory_resolve_cards(memory, zone, &ids, &layout, out);
            assert_eq!(resolve(&mut position), 0, "nothing is remembered yet");
            let remembered =
                bale_core_rail_memory_remember_card(memory, zone, card, 0, 2, &layout, 1);
            assert_eq!(remembered, 1);
            assert_eq!(resolve(&mut position), 1);
            assert_eq!(
                (position.index, position.slot, position.offset),
                (2, 2, 0.0)
            );
            let (mut buffer, mut len) = (std::ptr::null_mut(), 0usize);
            assert_eq!(
                bale_core_rail_memory_focused_zone(memory, &mut buffer, &mut len),
                1
            );
            assert_eq!(len, 12);
            crate::abi::bale_core_free(buffer, len);
            assert_eq!(
                bale_core_rail_memory_zones(memory, &mut buffer, &mut len),
                1
            );
            let json = std::str::from_utf8(std::slice::from_raw_parts(buffer, len))
                .unwrap()
                .to_owned();
            crate::abi::bale_core_free(buffer, len);
            assert_eq!(
                json,
                "[{\"zone\":\"recent\",\"item_id\":\"\u{fffd}\",\"index_hint\":0,\"slot_hint\":2}]"
            );
            bale_core_rail_memory_destroy(memory);
        }
    }
}
