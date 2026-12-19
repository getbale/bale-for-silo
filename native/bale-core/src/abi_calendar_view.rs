//! Number ABI for the Calendar day view (`calendar_view.rs`). Dates cross as .NET day numbers;
//! [`NO_DAY`] stands for a date outside `DateOnly`'s years, and C# throws on it.

use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::calendar_view::{self as view, MonthRange, PickerCell, StripCell};

const NO_DAY: i32 = i32::MIN;
/// The answer of a list call whose dates leave `DateOnly`'s years, or whose buffer is too small.
const NO_LIST: i32 = -1;

/// Copies `items` to `out` and returns their number, or [`NO_LIST`].
///
/// # Safety
/// `out` valid for `capacity` writes unless null.
unsafe fn put<T: Copy>(items: Option<&[T]>, out: *mut T, capacity: usize) -> i32 {
    let Some(items) = items else { return NO_LIST };
    if out.is_null() || items.len() > capacity {
        return NO_LIST;
    }
    // SAFETY: non-null and large enough (checked above); the caller guarantees `capacity` writable items.
    unsafe { std::ptr::copy_nonoverlapping(items.as_ptr(), out, items.len()) };
    i32::try_from(items.len()).unwrap_or(NO_LIST)
}

/// # Safety
/// `days` valid for `len` reads unless null.
unsafe fn cells<'a>(days: *const i32, len: usize) -> &'a [i32] {
    if len == 0 || days.is_null() {
        return &[];
    }
    // SAFETY: non-null; the caller guarantees `len` readable day numbers for this call.
    unsafe { std::slice::from_raw_parts(days, len) }
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_calendar_move(day: i32, direction: i32, week: u8) -> i32 {
    catch_unwind(|| view::step(day, direction, week != 0))
        .ok()
        .flatten()
        .unwrap_or(NO_DAY)
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_calendar_page(shown: i32, level: i32, direction: i32) -> i32 {
    catch_unwind(|| view::page(shown, level, direction))
        .ok()
        .flatten()
        .unwrap_or(NO_DAY)
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_calendar_month(day: i32) -> MonthRange {
    catch_unwind(|| view::month(day))
        .ok()
        .flatten()
        .unwrap_or(MonthRange {
            start: NO_DAY,
            end: NO_DAY,
        })
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_calendar_is_picker_origin(day: i32, origin: i32, level: i32) -> u8 {
    catch_unwind(|| u8::from(view::is_picker_origin(day, origin, level))).unwrap_or(0)
}

/// # Safety
/// `out` valid for `capacity` writes unless null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_calendar_strip(
    selected: i32,
    out: *mut StripCell,
    capacity: usize,
) -> i32 {
    let list = catch_unwind(|| view::strip(selected)).ok().flatten();
    // SAFETY: the caller guarantees the buffer (# Safety).
    unsafe { put(list.as_ref().map(<[_; _]>::as_slice), out, capacity) }
}

/// # Safety
/// `out` valid for `capacity` writes unless null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_calendar_request_months(
    selected: i32,
    out: *mut i32,
    capacity: usize,
) -> i32 {
    let list = catch_unwind(|| view::request_months(selected))
        .ok()
        .flatten();
    // SAFETY: the caller guarantees the buffer (# Safety).
    unsafe { put(list.as_deref(), out, capacity) }
}

/// # Safety
/// `out` valid for `capacity` writes unless null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_calendar_cache_months(
    selected: i32,
    out: *mut i32,
    capacity: usize,
) -> i32 {
    let list = catch_unwind(|| view::cache_months(selected)).ok().flatten();
    // SAFETY: the caller guarantees the buffer (# Safety).
    unsafe { put(list.as_deref(), out, capacity) }
}

/// # Safety
/// `out` valid for `capacity` writes unless null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_calendar_picker(
    shown: i32,
    level: i32,
    today: i32,
    out: *mut PickerCell,
    capacity: usize,
) -> i32 {
    let list = catch_unwind(|| view::picker(shown, level, today))
        .ok()
        .flatten();
    // SAFETY: the caller guarantees the buffer (# Safety).
    unsafe { put(list.as_deref(), out, capacity) }
}

/// # Safety
/// `days` valid for `len` reads unless null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_calendar_picker_entry(
    days: *const i32,
    len: usize,
    shown: i32,
    level: i32,
) -> i32 {
    // SAFETY: the caller guarantees the day numbers (# Safety).
    let days = unsafe { cells(days, len) };
    catch_unwind(AssertUnwindSafe(|| view::picker_entry(days, shown, level)))
        .ok()
        .and_then(|index| i32::try_from(index).ok())
        .unwrap_or(0)
}

/// The index of the nearest selectable cell, or -1 when there is none.
///
/// # Safety
/// `days` valid for `len` reads unless null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_calendar_closest_picker_cell(
    days: *const i32,
    len: usize,
    index: i32,
    columns: i32,
) -> i32 {
    // SAFETY: the caller guarantees the day numbers (# Safety).
    let days = unsafe { cells(days, len) };
    catch_unwind(AssertUnwindSafe(|| {
        view::closest_picker_cell(days, index, columns)
    }))
    .ok()
    .flatten()
    .and_then(|index| i32::try_from(index).ok())
    .unwrap_or(-1)
}
