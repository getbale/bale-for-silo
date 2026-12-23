//! Text ABI for the Calendar's labels and dates (`calendar_locale.rs`). C# looks a culture's table index
//! up once; each text is then one call that writes UTF-16 to the caller's buffer.

use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::calendar_locale::{self as locale, CalendarCopy, DateText, Label};

/// An unknown index or text number, or an invalid date.
const NO_TEXT: i32 = -1;

/// # Safety
/// `units` valid for `len` reads unless null.
unsafe fn units<'a>(units: *const u16, len: usize) -> &'a [u16] {
    if len == 0 || units.is_null() {
        return &[];
    }
    // SAFETY: non-null; the caller guarantees `len` readable units for this call.
    unsafe { std::slice::from_raw_parts(units, len) }
}

/// Returns the text's length, and writes it when `capacity` holds it.
///
/// # Safety
/// `out` valid for `capacity` writes unless null.
unsafe fn put(text: &[u16], out: *mut u16, capacity: usize) -> i32 {
    if !out.is_null() && text.len() <= capacity {
        // SAFETY: non-null and large enough; the caller guarantees `capacity` writable units.
        unsafe { std::ptr::copy_nonoverlapping(text.as_ptr(), out, text.len()) };
    }
    i32::try_from(text.len()).unwrap_or(NO_TEXT)
}

fn copy(index: i32) -> Option<&'static CalendarCopy> {
    locale::copy(usize::try_from(index).ok()?)
}

/// The table index for a culture's name chain: its name, then each parent's, separated by NUL.
///
/// # Safety
/// `names` valid for `len` reads unless null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_calendar_locale_find(names: *const u16, len: usize) -> i32 {
    // SAFETY: the caller guarantees the names (# Safety).
    let names = unsafe { units(names, len) };
    catch_unwind(AssertUnwindSafe(|| {
        let names = String::from_utf16_lossy(names);
        i32::try_from(locale::find(names.split('\0'))).unwrap_or(NO_TEXT)
    }))
    .unwrap_or(NO_TEXT)
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_calendar_locale_year_first(index: i32) -> u8 {
    catch_unwind(|| u8::from(copy(index).is_some_and(locale::year_first))).unwrap_or(0)
}

/// # Safety
/// `out` valid for `capacity` writes unless null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_calendar_locale_label(
    index: i32,
    label: i32,
    out: *mut u16,
    capacity: usize,
) -> i32 {
    let text = catch_unwind(|| {
        let text = locale::label(copy(index)?, Label::from_number(label)?);
        Some(text.encode_utf16().collect::<Vec<_>>())
    });
    match text {
        // SAFETY: the caller guarantees the buffer (# Safety).
        Ok(Some(text)) => unsafe { put(&text, out, capacity) },
        _ => NO_TEXT,
    }
}

/// `day` is a .NET day number.
///
/// # Safety
/// `out` valid for `capacity` writes unless null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_calendar_locale_date(
    index: i32,
    text: i32,
    day: i32,
    out: *mut u16,
    capacity: usize,
) -> i32 {
    let text = catch_unwind(|| {
        let text = DateText::from_number(text)?;
        let copy = copy(index)?;
        (0..=crate::calendar_view::MAX_DAY)
            .contains(&day)
            .then(|| locale::date_text(copy, text, day))
    });
    match text {
        // SAFETY: the caller guarantees the buffer (# Safety).
        Ok(Some(text)) => unsafe { put(&text, out, capacity) },
        _ => NO_TEXT,
    }
}
