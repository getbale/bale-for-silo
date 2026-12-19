//! Handle ABI for catalog grid paging and library browse state (`catalog_browse.rs`), plus the
//! grid's layout and navigation math. Ids cross as UTF-16 code units in one buffer with a length
//! per id; cards never cross. Every state call writes the state's snapshot to `out` (if non-null).

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;

use crate::abi_meters::{create, destroy, with};
use crate::catalog_browse::{
    CatalogGrid, CatalogGridSnapshot, LAYOUT_COLUMNS_RANGE, LAYOUT_OK, LibraryBrowse,
    LibraryBrowseSnapshot, matches_media_scope, measure, move_focus, resting_offset,
};

/// Splits `units` into `count` ids by `lengths`; `None` if the lengths overrun the buffer.
///
/// # Safety
/// `units` valid for `units_len` reads and `lengths` for `count` reads (either may be null when
/// its length is 0).
unsafe fn ids<'a>(
    units: *const u16,
    units_len: usize,
    lengths: *const u32,
    count: usize,
) -> Option<Vec<&'a [u16]>> {
    let units: &[u16] = if units_len == 0 || units.is_null() {
        &[]
    } else {
        // SAFETY: non-null; the caller guarantees `units_len` readable units for this call.
        unsafe { std::slice::from_raw_parts(units, units_len) }
    };
    let lengths: &[u32] = if count == 0 {
        &[]
    } else if lengths.is_null() {
        return None;
    } else {
        // SAFETY: non-null; the caller guarantees `count` readable lengths for this call.
        unsafe { std::slice::from_raw_parts(lengths, count) }
    };
    let mut start = 0usize;
    let mut out = Vec::with_capacity(count);
    for &len in lengths {
        let end = start.checked_add(len as usize)?;
        out.push(units.get(start..end)?);
        start = end;
    }
    Some(out)
}

/// # Safety
/// `text` valid for `len` reads unless null; null means a null string.
unsafe fn text<'a>(text: *const u16, len: usize, present: u8) -> Option<&'a [u16]> {
    if present == 0 {
        return None;
    }
    if len == 0 || text.is_null() {
        return Some(&[]);
    }
    // SAFETY: non-null; the caller guarantees `len` readable units for this call.
    Some(unsafe { std::slice::from_raw_parts(text, len) })
}

/// # Safety
/// `added` valid for `count` writes unless `count` is 0.
unsafe fn added<'a>(added: *mut u8, count: usize) -> Option<&'a mut [u8]> {
    if count == 0 {
        return Some(&mut []);
    }
    if added.is_null() {
        return None;
    }
    // SAFETY: non-null; the caller guarantees `count` writable bytes for this call.
    Some(unsafe { std::slice::from_raw_parts_mut(added, count) })
}

fn put<T>(out: *mut T, value: T) {
    if !out.is_null() {
        // SAFETY: non-null, and every caller's contract makes `out` writable.
        unsafe { out.write(value) };
    }
}

// ---- Catalog grid ----

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_catalog_grid_create() -> *mut Mutex<CatalogGrid> {
    create(CatalogGrid::default())
}

/// # Safety
/// A handle from `bale_core_catalog_grid_create`, released once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_catalog_grid_destroy(handle: *mut Mutex<CatalogGrid>) {
    // SAFETY: the caller passes a handle from the matching create call and releases it once.
    unsafe { destroy(handle) }
}

/// # Safety
/// A live handle; `out` writable or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_catalog_grid_begin(
    handle: *mut Mutex<CatalogGrid>,
    out: *mut CatalogGridSnapshot,
) {
    // SAFETY: `handle` is null or live (# Safety); with() handles null and locks.
    if let Some(snapshot) = unsafe {
        with(handle, None, |g| {
            g.begin();
            Some(g.snapshot())
        })
    } {
        put(out, snapshot);
    }
}

/// Returns 1 when a load-more request may start.
///
/// # Safety
/// A live handle; `out` writable or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_catalog_grid_begin_more(
    handle: *mut Mutex<CatalogGrid>,
    retry: u8,
    out: *mut CatalogGridSnapshot,
) -> u8 {
    // SAFETY: `handle` is null or live (# Safety); with() handles null and locks.
    let result = unsafe {
        with(handle, None, |g| {
            Some((g.begin_more(retry != 0), g.snapshot()))
        })
    };
    result.map_or(0, |(ok, snapshot)| {
        put(out, snapshot);
        u8::from(ok)
    })
}

/// Returns 1 when the page belongs to the current generation; `added[i]` says whether card `i`
/// joined the list.
///
/// # Safety
/// A live handle; `units`/`lengths` as in `ids`; `added` valid for `count` writes; `out` writable or null.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn bale_core_catalog_grid_apply(
    handle: *mut Mutex<CatalogGrid>,
    generation: i32,
    append: u8,
    units: *const u16,
    units_len: usize,
    lengths: *const u32,
    count: usize,
    collection_sections: u8,
    has_continuation: u8,
    added_out: *mut u8,
    out: *mut CatalogGridSnapshot,
) -> u8 {
    // SAFETY: the caller guarantees the buffers (# Safety).
    let Some(list) = (unsafe { ids(units, units_len, lengths, count) }) else {
        return 0;
    };
    // SAFETY: the caller guarantees `count` writable bytes (# Safety).
    let Some(added_slice) = (unsafe { added(added_out, count) }) else {
        return 0;
    };
    // SAFETY: `handle` is null or live (# Safety); with() handles null and locks.
    let result = unsafe {
        with(handle, None, |g| {
            let ok = g.apply(
                generation,
                append != 0,
                &list,
                collection_sections != 0,
                has_continuation != 0,
                added_slice,
            );
            Some((ok, g.snapshot()))
        })
    };
    result.map_or(0, |(ok, snapshot)| {
        put(out, snapshot);
        u8::from(ok)
    })
}

/// Returns `FAIL_STALE`, `FAIL_ACCEPTED` or `FAIL_ERROR_SET` (catalog_browse.rs).
///
/// # Safety
/// A live handle; `out` writable or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_catalog_grid_fail(
    handle: *mut Mutex<CatalogGrid>,
    generation: i32,
    append: u8,
    not_found: u8,
    out: *mut CatalogGridSnapshot,
) -> u8 {
    // SAFETY: `handle` is null or live (# Safety); with() handles null and locks.
    let result = unsafe {
        with(handle, None, |g| {
            Some((
                g.fail(generation, append != 0, not_found != 0),
                g.snapshot(),
            ))
        })
    };
    result.map_or(0, |(outcome, snapshot)| {
        put(out, snapshot);
        outcome
    })
}

/// The first index holding `id`, or -1.
///
/// # Safety
/// A live handle; `id` valid for `len` reads unless null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_catalog_grid_index_of(
    handle: *mut Mutex<CatalogGrid>,
    id: *const u16,
    len: usize,
) -> i32 {
    // SAFETY: the caller guarantees `id` (# Safety).
    let id = unsafe { text(id, len, 1) }.unwrap_or_default();
    // SAFETY: `handle` is null or live (# Safety); with() handles null and locks.
    unsafe { with(handle, -1, |g| g.index_of(id)) }
}

/// # Safety
/// A live handle; `id` valid for `len` reads unless null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_catalog_grid_replace(
    handle: *mut Mutex<CatalogGrid>,
    index: i32,
    id: *const u16,
    len: usize,
) {
    // SAFETY: the caller guarantees `id` (# Safety).
    let id = unsafe { text(id, len, 1) }.unwrap_or_default();
    // SAFETY: `handle` is null or live (# Safety); with() handles null and locks.
    unsafe { with(handle, (), |g| g.replace(index, id)) }
}

/// # Safety
/// A live handle; `out` writable or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_catalog_grid_stop_loading(
    handle: *mut Mutex<CatalogGrid>,
    out: *mut CatalogGridSnapshot,
) {
    // SAFETY: `handle` is null or live (# Safety); with() handles null and locks.
    if let Some(snapshot) = unsafe {
        with(handle, None, |g| {
            g.stop_loading();
            Some(g.snapshot())
        })
    } {
        put(out, snapshot);
    }
}

// ---- Library browse ----

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_library_browse_create() -> *mut Mutex<LibraryBrowse> {
    create(LibraryBrowse::default())
}

/// # Safety
/// A handle from `bale_core_library_browse_create`, released once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_library_browse_destroy(handle: *mut Mutex<LibraryBrowse>) {
    // SAFETY: the caller passes a handle from the matching create call and releases it once.
    unsafe { destroy(handle) }
}

/// # Safety
/// A live handle; `out` writable or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_library_browse_begin(
    handle: *mut Mutex<LibraryBrowse>,
    out: *mut LibraryBrowseSnapshot,
) {
    // SAFETY: `handle` is null or live (# Safety); with() handles null and locks.
    if let Some(snapshot) = unsafe {
        with(handle, None, |s| {
            s.begin();
            Some(s.snapshot())
        })
    } {
        put(out, snapshot);
    }
}

/// # Safety
/// A live handle; `out` writable or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_library_browse_begin_more(
    handle: *mut Mutex<LibraryBrowse>,
    out: *mut LibraryBrowseSnapshot,
) -> u8 {
    // SAFETY: `handle` is null or live (# Safety); with() handles null and locks.
    let result = unsafe { with(handle, None, |s| Some((s.begin_more(), s.snapshot()))) };
    result.map_or(0, |(ok, snapshot)| {
        put(out, snapshot);
        u8::from(ok)
    })
}

/// `library_has_items`: 0 null, 1 false, 2 true.
///
/// # Safety
/// As `bale_core_catalog_grid_apply`.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn bale_core_library_browse_apply(
    handle: *mut Mutex<LibraryBrowse>,
    generation: i32,
    append: u8,
    units: *const u16,
    units_len: usize,
    lengths: *const u32,
    count: usize,
    has_continuation: u8,
    library_has_items: u8,
    added_out: *mut u8,
    out: *mut LibraryBrowseSnapshot,
) -> u8 {
    // SAFETY: the caller guarantees the buffers (# Safety).
    let Some(list) = (unsafe { ids(units, units_len, lengths, count) }) else {
        return 0;
    };
    // SAFETY: the caller guarantees `count` writable bytes (# Safety).
    let Some(added_slice) = (unsafe { added(added_out, count) }) else {
        return 0;
    };
    // SAFETY: `handle` is null or live (# Safety); with() handles null and locks.
    let result = unsafe {
        with(handle, None, |s| {
            let ok = s.apply(
                generation,
                append != 0,
                &list,
                has_continuation != 0,
                library_has_items,
                added_slice,
            );
            Some((ok, s.snapshot()))
        })
    };
    result.map_or(0, |(ok, snapshot)| {
        put(out, snapshot);
        u8::from(ok)
    })
}

/// # Safety
/// A live handle; `out` writable or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_library_browse_fail(
    handle: *mut Mutex<LibraryBrowse>,
    generation: i32,
    out: *mut LibraryBrowseSnapshot,
) -> u8 {
    // SAFETY: `handle` is null or live (# Safety); with() handles null and locks.
    let result = unsafe { with(handle, None, |s| Some((s.fail(generation), s.snapshot()))) };
    result.map_or(0, |(ok, snapshot)| {
        put(out, snapshot);
        u8::from(ok)
    })
}

/// # Safety
/// A live handle; `id` valid for `len` reads unless null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_library_browse_index_of(
    handle: *mut Mutex<LibraryBrowse>,
    id: *const u16,
    len: usize,
) -> i32 {
    // SAFETY: the caller guarantees `id` (# Safety).
    let id = unsafe { text(id, len, 1) }.unwrap_or_default();
    // SAFETY: `handle` is null or live (# Safety); with() handles null and locks.
    unsafe { with(handle, -1, |s| s.index_of(id)) }
}

// ---- Layout, navigation, media scope ----

/// Returns `LAYOUT_OK` and writes the offset, or an error code (catalog_browse.rs) with the clamp
/// bounds in `out_first`/`out_last` for `LAYOUT_CLAMP_RANGE`.
///
/// # Safety
/// `out`, `out_first` and `out_last` writable or null.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn bale_core_catalog_grid_resting_offset(
    index: i32,
    count: i32,
    columns: i32,
    pitch: f64,
    lead: f64,
    current: f64,
    destination: f64,
    has_destination: u8,
    out: *mut f64,
    out_first: *mut i32,
    out_last: *mut i32,
) -> i32 {
    let destination = (has_destination != 0).then_some(destination);
    catch_unwind(|| resting_offset(index, count, columns, pitch, lead, current, destination))
        .map_or(-1, |result| match result {
            Ok(offset) => {
                put(out, offset);
                LAYOUT_OK
            }
            Err((code, first, last)) => {
                put(out_first, first);
                put(out_last, last);
                code
            }
        })
}

/// Returns `LAYOUT_OK` and writes both widths, or `LAYOUT_COLUMNS_RANGE` for columns <= 0.
///
/// # Safety
/// `out_item` and `out_card` writable or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_catalog_grid_measure(
    available_width: f64,
    columns: i32,
    item_margin: f64,
    out_item: *mut f64,
    out_card: *mut f64,
) -> i32 {
    match measure(available_width, columns, item_margin) {
        Some((item, card)) => {
            put(out_item, item);
            put(out_card, card);
            LAYOUT_OK
        }
        None => LAYOUT_COLUMNS_RANGE,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_catalog_grid_move(
    index: i32,
    count: i32,
    columns: i32,
    direction: i32,
) -> i32 {
    move_focus(index, count, columns, direction)
}

/// 1 when a card of type `kind` belongs on a row scoped to `media_scope` (`has_*` 0 = null).
///
/// # Safety
/// Each text valid for its length unless null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_section_matches_media_scope(
    scope: *const u16,
    scope_len: usize,
    has_scope: u8,
    kind: *const u16,
    kind_len: usize,
    has_kind: u8,
) -> u8 {
    // SAFETY: the caller guarantees both texts (# Safety).
    let (scope, kind) = unsafe {
        (
            text(scope, scope_len, has_scope),
            text(kind, kind_len, has_kind),
        )
    };
    catch_unwind(AssertUnwindSafe(|| {
        u8::from(matches_media_scope(scope, kind))
    }))
    .unwrap_or(1)
}
