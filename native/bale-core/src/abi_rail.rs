//! The handle ABI for the rail model (`rail.rs`, docs/rust-port.md "Rail model (phase 1)"). Rails ask on every
//! focus move and layout pass, so the calls take `#[repr(C)]` structs, numbers and UTF-16 ids (C#'s own strings,
//! compared ordinally), never JSON; only the debug read-out of the focus store's zones comes back as JSON.
//!
//! Layout math is stateless: the caller passes its [`SlotLayout`] by pointer. The focus store and the per-rail model
//! live behind handles (`create`/`with`/`destroy` from `abi_meters`), each a `Mutex`; a null handle or a caught panic
//! returns the call's fallback (NaN, 0 or −1).

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;

use serde::Serialize;

use crate::abi_meters::{create, destroy, with};
use crate::rail::artwork::{self, MenuArtworkPressure};
use crate::rail::focus::{self, Card, Row};
use crate::rail::layout::{self, MeasureError, SlotMetrics};
use crate::rail::{
    ArtworkPlan, ArtworkRow, ArtworkSlot, ArtworkWindow, FocusMemory, FocusPosition, Id, RailModel,
    RailWindows, ReturnPosition, ReturnTarget, SlotLayout, Step,
};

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

/// Rows as C# sees them: `ids` (one per row), `card_counts` and `explore_all` (one per row), and every row's cards in
/// order as `content_ids` and `keys` (`BrowseFocus.CardKey`), `card_counts[i]` of them for row i.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct RowsArg {
    pub ids: Utf16List,
    pub card_counts: *const i32,
    pub explore_all: *const u8,
    pub content_ids: Utf16List,
    pub keys: Utf16List,
}

/// `BrowseReturnTarget`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ReturnTargetArg {
    pub section_id: Utf16,
    pub item_id: Utf16,
    pub section_index: i32,
    pub item_index: i32,
}

/// A rail's numbers that change only with its count or layout, read in one call.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RailState {
    pub count: i32,
    /// −1 without an Explore all tile.
    pub explore_all_index: i32,
    pub focus: i32,
    pub slot: i32,
    pub pool_size: i32,
    pub offset: f64,
    pub extent: f64,
    pub max_offset: f64,
    pub pitch: f64,
    pub card_width: f64,
    pub card_height: f64,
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

unsafe fn rows(value: *const RowsArg) -> Vec<Row> {
    // SAFETY: the caller passes `value` null or pointing to a readable value for the length of this call (# Safety);
    // as_ref() turns null into None.
    let Some(value) = (unsafe { value.as_ref() }) else {
        return Vec::new();
    };
    // SAFETY: the Utf16List came from the caller's argument, which keeps `count` lengths and their code units readable
    // for this call; list() reads through slice(), which ignores null.
    let ids = unsafe { list(&value.ids) };
    let count = i32::try_from(ids.len()).unwrap_or(0);
    // SAFETY: RowsArg's per-row arrays hold one entry per row id, `count` of them (the caller's contract); slice()
    // returns empty for null.
    let card_counts = unsafe { slice(value.card_counts, count) };
    // SAFETY: RowsArg's per-row arrays hold one entry per row id, `count` of them (the caller's contract); slice()
    // returns empty for null.
    let explore = unsafe { slice(value.explore_all, count) };
    // SAFETY: the Utf16List came from the caller's argument, which keeps `count` lengths and their code units readable
    // for this call; list() reads through slice(), which ignores null.
    let mut content_ids = unsafe { list(&value.content_ids) }.into_iter();
    // SAFETY: the Utf16List came from the caller's argument, which keeps `count` lengths and their code units readable
    // for this call; list() reads through slice(), which ignores null.
    let mut keys = unsafe { list(&value.keys) }.into_iter();
    ids.into_iter()
        .enumerate()
        .map(|(i, id)| {
            let cards = (0..card_counts.get(i).copied().unwrap_or(0).max(0))
                .map_while(|_| {
                    Some(Card {
                        content_id: content_ids.next()?,
                        key: keys.next()?,
                    })
                })
                .collect();
            Row {
                id,
                cards,
                explore_all: explore.get(i).is_some_and(|&e| e != 0),
            }
        })
        .collect()
}

fn guarded<R>(fallback: R, f: impl FnOnce() -> R) -> R {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(fallback)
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

// ---- menu artwork ----

/// `pressure`: 0 Normal, 1 High, 2 OverLimit (anything else counts as OverLimit).
#[unsafe(no_mangle)]
pub extern "C" fn bale_core_rail_artwork_capacity(limit: i64, pressure: i32) -> i64 {
    let pressure = match pressure {
        0 => MenuArtworkPressure::Normal,
        1 => MenuArtworkPressure::High,
        _ => MenuArtworkPressure::OverLimit,
    };
    artwork::capacity(limit, pressure)
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_rail_artwork_headroom(limit: i64, usage: i64) -> i64 {
    artwork::headroom(limit, usage)
}

/// The load plan for `rows` (focus only when `has_focus`): `visible_len` and `prefetch_len` are set to the plan's
/// lengths, and the slots are written when they fit `capacity` each (the sum of the rows' counts always fits).
/// 1 when written, 0 when they did not fit or on a panic.
///
/// # Safety
/// `rows` holds `rows_len` readable rows; `visible`/`prefetch` hold `capacity` writable slots; the lengths writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_artwork_plan(
    rows: *const ArtworkRow,
    rows_len: i32,
    has_focus: u8,
    focus: ArtworkSlot,
    visible: *mut ArtworkSlot,
    visible_len: *mut i32,
    prefetch: *mut ArtworkSlot,
    prefetch_len: *mut i32,
    capacity: i32,
) -> u8 {
    // SAFETY: the caller guarantees `rows_len` readable elements at `rows` (# Safety above); slice() returns empty for
    // null or a non-positive length.
    let rows = unsafe { slice(rows, rows_len) };
    let Some(plan) = guarded(None, || {
        Some(ArtworkPlan::for_rows(
            rows,
            (has_focus != 0).then_some(focus),
        ))
    }) else {
        return 0;
    };
    let fits = |n: usize| i32::try_from(n).is_ok_and(|n| n <= capacity);
    if visible_len.is_null() || prefetch_len.is_null() {
        return 0;
    }
    // SAFETY: `visible_len` and `prefetch_len` were checked non-null just above; the caller guarantees they are
    // writable.
    unsafe {
        visible_len.write(i32::try_from(plan.visible.len()).unwrap_or(i32::MAX));
        prefetch_len.write(i32::try_from(plan.prefetch.len()).unwrap_or(i32::MAX));
    }
    if !fits(plan.visible.len())
        || !fits(plan.prefetch.len())
        || (visible.is_null() && !plan.visible.is_empty())
        || (prefetch.is_null() && !plan.prefetch.is_empty())
    {
        // An empty output may come as a null pointer (C#'s `fixed` on an empty array).
        return 0;
    }
    // SAFETY: each list fits `capacity` (fits() above) and a null buffer only passes with an empty list; the caller
    // guarantees `capacity` writable slots in both buffers, which cannot overlap the plan's own Vecs.
    unsafe {
        if !plan.visible.is_empty() {
            std::ptr::copy_nonoverlapping(plan.visible.as_ptr(), visible, plan.visible.len());
        }
        if !plan.prefetch.is_empty() {
            std::ptr::copy_nonoverlapping(plan.prefetch.as_ptr(), prefetch, plan.prefetch.len());
        }
    }
    1
}

// ---- Browse's return ----

/// 1 and `out` written; 0 when no row has cards (C#'s null). A null `target` is C#'s null target.
///
/// # Safety
/// `rows` and `target` null or readable as documented on their types; `out` null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_browse_resolve(
    rows_arg: *const RowsArg,
    target: *const ReturnTargetArg,
    out: *mut ReturnPosition,
) -> u8 {
    // SAFETY: the caller passes `rows_arg` null or a RowsArg whose arrays match its counts (# Safety above); rows()
    // checks null.
    let rows = unsafe { rows(rows_arg) };
    // SAFETY: the caller passes `target` null or pointing to a readable value for the length of this call (# Safety);
    // as_ref() turns null into None.
    let target = unsafe { target.as_ref() }.map(|t| ReturnTarget {
        // SAFETY: the caller's Utf16 arguments point to `len` readable code units or carry len -1 for null (# Safety
        // above); text() checks len first.
        section_id: unsafe { text(t.section_id) }.unwrap_or_default(),
        // SAFETY: the caller's Utf16 arguments point to `len` readable code units or carry len -1 for null (# Safety
        // above); text() checks len first.
        item_id: unsafe { text(t.item_id) }.unwrap_or_default(),
        section_index: t.section_index,
        item_index: t.item_index,
    });
    match guarded(None, || focus::resolve_return(&rows, target.as_ref())) {
        Some(position) if !out.is_null() => {
            // SAFETY: `out` was checked non-null (match guard or early return above); the caller guarantees it is
            // writable.
            unsafe { out.write(position) };
            1
        }
        _ => 0,
    }
}

/// The focusable items of the first row of `rows` (`FocusMemory.ItemCount`): cards deduplicated by key, plus
/// Explore all. 0 without a row.
///
/// # Safety
/// `rows` as [`RowsArg`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_item_count(rows_arg: *const RowsArg) -> i32 {
    // SAFETY: the caller passes `rows_arg` null or a RowsArg whose arrays match its counts (# Safety above); rows()
    // checks null.
    let rows = unsafe { rows(rows_arg) };
    rows.first().map_or(0, |row| {
        i32::try_from(focus::items(row).len()).unwrap_or(i32::MAX)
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

/// Remembers item `item_index` of row `row_index` in `slot`: 0, or −1 for a row index outside `rows`, −2 for an item
/// index outside the row's items, −3 for a null handle, layout or a panic.
///
/// # Safety
/// A live handle; `rows` as [`RowsArg`]; `layout` readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_memory_remember(
    handle: *mut Mutex<FocusMemory>,
    rows_arg: *const RowsArg,
    row_index: i32,
    item_index: i32,
    slot: i32,
    layout: *const SlotLayout,
) -> i32 {
    // SAFETY: the caller passes `layout` null or pointing to a readable SlotLayout (# Safety above); layout_at() copies
    // it after a null check.
    let Some(layout) = (unsafe { layout_at(layout) }) else {
        return -3;
    };
    // SAFETY: the caller passes `rows_arg` null or a RowsArg whose arrays match its counts (# Safety above); rows()
    // checks null.
    let rows = unsafe { rows(rows_arg) };
    let Some(row) = usize::try_from(row_index).ok().and_then(|i| rows.get(i)) else {
        return -1;
    };
    let Some(item) = usize::try_from(item_index)
        .ok()
        .and_then(|i| focus::items(row).into_iter().nth(i))
    else {
        return -2;
    };
    let order: Vec<Id> = rows.iter().map(|r| r.id.clone()).collect();
    // SAFETY: `handle` is null or a live handle from the matching create call, per this function's # Safety contract;
    // with() turns null into the fallback and locks the handle's Mutex.
    unsafe {
        with(handle, -3, |m| {
            m.remember(&order, &row.id, item, item_index, slot, &layout);
            0
        })
    }
}

/// Remember an item in Detail's already ordered rail (no Home card deduplication).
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
            memory.remember_card(&zone, (item, None), index, slot, &layout, focused != 0);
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
    let items: Vec<_> = unsafe { list(ids) }
        .into_iter()
        .map(|id| (id, None))
        .collect();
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

/// # Safety
/// A live handle; `ids` as [`Utf16List`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_memory_observe_rows(
    handle: *mut Mutex<FocusMemory>,
    ids: *const Utf16List,
) {
    // SAFETY: the caller passes `ids` null or pointing to a readable value for the length of this call (# Safety);
    // as_ref() turns null into None.
    let Some(ids) = (unsafe { ids.as_ref() }) else {
        return;
    };
    // SAFETY: the Utf16List came from the caller's argument, which keeps `count` lengths and their code units readable
    // for this call; list() reads through slice(), which ignores null.
    let ids = unsafe { list(ids) };
    // SAFETY: `handle` is null or a live handle from the matching create call, per this function's # Safety contract;
    // with() turns null into the fallback and locks the handle's Mutex.
    unsafe { with(handle, (), |m| m.observe_rows(&ids)) }
}

/// The row index to enter, or −1 for an empty page (C#'s null) or a null handle.
///
/// # Safety
/// A live handle; `ids` as [`Utf16List`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_memory_resolve_zone(
    handle: *mut Mutex<FocusMemory>,
    ids: *const Utf16List,
) -> i32 {
    // SAFETY: the caller passes `ids` null or pointing to a readable value for the length of this call (# Safety);
    // as_ref() turns null into None.
    let ids = unsafe { ids.as_ref() }
        // SAFETY: the Utf16List came from the caller's argument, which keeps `count` lengths and their code units
        // readable for this call; list() reads through slice(), which ignores null.
        .map(|ids| unsafe { list(ids) })
        .unwrap_or_default();
    // SAFETY: `handle` is null or a live handle from the matching create call, per this function's # Safety contract;
    // with() turns null into the fallback and locks the handle's Mutex.
    unsafe { with(handle, -1, |m| m.resolve_zone(&ids).unwrap_or(-1)) }
}

/// The remembered position in the first row of `rows` (only that row is read). 1 and `out` written, else 0.
///
/// # Safety
/// A live handle; `rows` as [`RowsArg`]; `layout` readable; `out` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_memory_resolve_item(
    handle: *mut Mutex<FocusMemory>,
    rows_arg: *const RowsArg,
    layout: *const SlotLayout,
    out: *mut FocusPosition,
) -> u8 {
    // SAFETY: the caller passes `layout` null or pointing to a readable SlotLayout (# Safety above); layout_at() copies
    // it after a null check.
    let (Some(layout), false) = (unsafe { layout_at(layout) }, out.is_null()) else {
        return 0;
    };
    // SAFETY: the caller passes `rows_arg` null or a RowsArg whose arrays match its counts (# Safety above); rows()
    // checks null.
    let rows = unsafe { rows(rows_arg) };
    let Some(row) = rows.first() else {
        return 0;
    };
    let items = focus::items(row);
    // SAFETY: `handle` is null or a live handle from the matching create call, per this function's # Safety contract;
    // with() turns null into the fallback and locks the handle's Mutex.
    let position = unsafe {
        with(handle, None, |m| {
            Some(m.resolve_item(&row.id, &items, &layout))
        })
    };
    match position {
        Some(position) => {
            // SAFETY: `out` was checked non-null (match guard or early return above); the caller guarantees it is
            // writable.
            unsafe { out.write(position) };
            1
        }
        None => 0,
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
    progress_key: Option<String>,
}

/// The remembered zones as JSON (`[{zone, item_id, index_hint, slot_hint, progress_key}]`), for the debug read-out
/// (§6.7 rule 7): a buffer for `bale_core_free`. Ids with unpaired surrogates come out with U+FFFD. 1, or 0.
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
                    progress_key: item.progress_key.as_deref().map(String::from_utf16_lossy),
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

// ---- rail model ----

/// A rail of `cards` media cards (+ Explore all when `explore_all`), focused on its first item at offset 0. Null for
/// a null layout.
///
/// # Safety
/// `layout` null or readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_model_create(
    layout: *const SlotLayout,
    cards: i32,
    explore_all: u8,
) -> *mut Mutex<RailModel> {
    // SAFETY: the caller passes `layout` null or pointing to a readable SlotLayout (# Safety above); layout_at() copies
    // it after a null check.
    match unsafe { layout_at(layout) } {
        Some(layout) => create(RailModel::new(layout, cards, explore_all != 0)),
        None => std::ptr::null_mut(),
    }
}

/// # Safety
/// A handle from `bale_core_rail_model_create`, released once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_model_destroy(handle: *mut Mutex<RailModel>) {
    // SAFETY: the caller passes a handle from the matching create call and releases it exactly once (# Safety above);
    // destroy() ignores null.
    unsafe { destroy(handle) }
}

/// # Safety
/// A live handle; `out` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_model_state(
    handle: *mut Mutex<RailModel>,
    out: *mut RailState,
) -> u8 {
    if out.is_null() {
        return 0;
    }
    // SAFETY: `handle` is null or a live handle from the matching create call, per this function's # Safety contract;
    // with() turns null into the fallback and locks the handle's Mutex.
    let state = unsafe {
        with(handle, None, |rail| {
            Some(RailState {
                count: rail.count(),
                explore_all_index: rail.explore_all_index().unwrap_or(-1),
                focus: rail.focus(),
                slot: rail.slot(),
                pool_size: rail.pool_size(),
                offset: rail.offset(),
                extent: rail.extent(),
                max_offset: rail.max_offset(),
                pitch: rail.pitch(),
                card_width: rail.card_width(),
                card_height: rail.card_height(),
            })
        })
    };
    match state {
        Some(state) => {
            // SAFETY: `out` was checked non-null (match guard or early return above); the caller guarantees it is
            // writable.
            unsafe { out.write(state) };
            1
        }
        None => 0,
    }
}

/// # Safety
/// A live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_model_set_count(
    handle: *mut Mutex<RailModel>,
    cards: i32,
    explore_all: u8,
) {
    // SAFETY: `handle` is null or a live handle from the matching create call, per this function's # Safety contract;
    // with() turns null into the fallback and locks the handle's Mutex.
    unsafe { with(handle, (), |rail| rail.set_count(cards, explore_all != 0)) }
}

/// # Safety
/// A live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_model_x(handle: *mut Mutex<RailModel>, index: i32) -> f64 {
    // SAFETY: `handle` is null or a live handle from the matching create call, per this function's # Safety contract;
    // with() turns null into the fallback and locks the handle's Mutex.
    unsafe { with(handle, f64::NAN, |rail| rail.x(index)) }
}

/// # Safety
/// A live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_model_offset_for(
    handle: *mut Mutex<RailModel>,
    index: i32,
    slot: i32,
) -> f64 {
    // SAFETY: `handle` is null or a live handle from the matching create call, per this function's # Safety contract;
    // with() turns null into the fallback and locks the handle's Mutex.
    unsafe { with(handle, f64::NAN, |rail| rail.offset_for(index, slot)) }
}

/// # Safety
/// A live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_model_focus_at(
    handle: *mut Mutex<RailModel>,
    index: i32,
    slot: i32,
) -> f64 {
    // SAFETY: `handle` is null or a live handle from the matching create call, per this function's # Safety contract;
    // with() turns null into the fallback and locks the handle's Mutex.
    unsafe { with(handle, f64::NAN, |rail| rail.focus_at(index, slot)) }
}

/// # Safety
/// A live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_model_focus_index(
    handle: *mut Mutex<RailModel>,
    index: i32,
) -> f64 {
    // SAFETY: `handle` is null or a live handle from the matching create call, per this function's # Safety contract;
    // with() turns null into the fallback and locks the handle's Mutex.
    unsafe { with(handle, f64::NAN, |rail| rail.focus_index(index)) }
}

/// 1 when focus moved (`index` and `offset` written), 0 at an edge stop (or a null handle).
///
/// # Safety
/// A live handle; `index` and `offset` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_model_step(
    handle: *mut Mutex<RailModel>,
    direction: i32,
    index: *mut i32,
    offset: *mut f64,
) -> u8 {
    if index.is_null() || offset.is_null() {
        return 0;
    }
    // SAFETY: `handle` is null or a live handle from the matching create call, per this function's # Safety contract;
    // with() turns null into the fallback and locks the handle's Mutex.
    match unsafe { with(handle, Step::Edge, |rail| rail.step(direction)) } {
        Step::Moved {
            index: moved,
            offset: to,
        } => {
            // SAFETY: `index` and `offset` were checked non-null at the top; the caller guarantees they are writable.
            unsafe {
                index.write(moved);
                offset.write(to);
            }
            1
        }
        Step::Edge => 0,
    }
}

/// The windows at `offset` (NaN: the model's own offset). 1 and `out` written, else 0.
///
/// # Safety
/// A live handle; `out` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_rail_model_windows(
    handle: *mut Mutex<RailModel>,
    offset: f64,
    out: *mut RailWindows,
) -> u8 {
    if out.is_null() {
        return 0;
    }
    // SAFETY: `handle` is null or a live handle from the matching create call, per this function's # Safety contract;
    // with() turns null into the fallback and locks the handle's Mutex.
    let windows = unsafe {
        with(handle, None, |rail| {
            Some(if offset.is_nan() {
                rail.windows()
            } else {
                rail.windows_at(offset)
            })
        })
    };
    match windows {
        Some(windows) => {
            // SAFETY: `out` was checked non-null (match guard or early return above); the caller guarantees it is
            // writable.
            unsafe { out.write(windows) };
            1
        }
        None => 0,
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

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn the_model_handle_walks_to_explore_all_and_stops() {
        let layout = SlotLayout::home_poster();
        // SAFETY: test: every handle comes from the matching create call above and is destroyed once at the end;
        // pointer arguments point to locals that outlive each call.
        unsafe {
            let rail = bale_core_rail_model_create(&layout, 20, 1);
            let mut state = RailState::default();
            assert_eq!(bale_core_rail_model_state(rail, &mut state), 1);
            assert_eq!(
                (state.count, state.explore_all_index, state.pool_size),
                (21, 20, 11)
            );
            assert_eq!(state.extent, 2364.0);
            assert_eq!(bale_core_rail_model_focus_at(rail, 19, 7), 1296.0);
            let (mut index, mut offset) = (0, 0.0);
            assert_eq!(
                bale_core_rail_model_step(rail, 1, &mut index, &mut offset),
                1
            );
            assert_eq!((index, offset), (20, 1404.0));
            assert_eq!(
                bale_core_rail_model_step(rail, 1, &mut index, &mut offset),
                0
            );
            let mut windows = RailWindows::default();
            assert_eq!(
                bale_core_rail_model_windows(rail, f64::NAN, &mut windows),
                1
            );
            assert_eq!(windows.visible, ArtworkWindow { start: 13, end: 21 });
            bale_core_rail_model_destroy(rail);
            assert!(bale_core_rail_model_x(std::ptr::null_mut(), 0).is_nan());
        }
    }

    #[test]
    fn the_memory_handle_remembers_by_utf16_identity() {
        let layout = SlotLayout::home_poster();
        let ids = [utf16("recent")];
        let lengths: Vec<i32> = ids.iter().map(|id| id.len() as i32).collect();
        let cards = [utf16("a"), utf16("b")];
        let card_lengths: Vec<i32> = cards.iter().map(|id| id.len() as i32).collect();
        let joined: Vec<u16> = ids.concat();
        let joined_cards: Vec<u16> = cards.concat();
        let card_list = Utf16List {
            chars: joined_cards.as_ptr(),
            lengths: card_lengths.as_ptr(),
            count: 2,
        };
        let rows = RowsArg {
            ids: Utf16List {
                chars: joined.as_ptr(),
                lengths: lengths.as_ptr(),
                count: 1,
            },
            card_counts: [2].as_ptr(),
            explore_all: [1u8].as_ptr(),
            content_ids: card_list,
            keys: card_list,
        };
        // SAFETY: test: every handle comes from the matching create call above and is destroyed once at the end;
        // pointer arguments point to locals that outlive each call.
        unsafe {
            let memory = bale_core_rail_memory_create();
            bale_core_rail_memory_note_input(memory);
            assert_eq!(
                bale_core_rail_memory_remember(memory, &rows, 0, 2, 2, &layout),
                0
            );
            assert_eq!(
                bale_core_rail_memory_remember(memory, &rows, 0, 3, 0, &layout),
                -2
            );
            assert_eq!(
                bale_core_rail_memory_remember(memory, &rows, 1, 0, 0, &layout),
                -1
            );
            let mut position = FocusPosition::default();
            assert_eq!(
                bale_core_rail_memory_resolve_item(memory, &rows, &layout, &mut position),
                1
            );
            assert_eq!(
                (position.index, position.slot, position.offset),
                (2, 2, 0.0)
            );
            assert_eq!(bale_core_rail_memory_resolve_zone(memory, &rows.ids), 0);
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
            assert!(json.contains("\\u0000explore-all"), "{json}");
            bale_core_rail_memory_destroy(memory);
        }
    }
}
