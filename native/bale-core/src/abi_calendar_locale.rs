//! Text ABI for the Calendar's labels, dates and times (`calendar_locale.rs`). C# looks a culture's
//! table index up once; each text is then one call that writes UTF-16 to the caller's buffer.

use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::calendar_locale::{self as locale, CalendarCopy, DateText, Label};

/// An unknown index or text number, or an invalid date or time.
const NO_TEXT: i32 = -1;
/// The region's clock differs from the language's: C# formats the time itself.
const REGIONAL_CLOCK: i32 = -2;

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

/// # Safety
/// `am` and `pm` valid for their lengths unless null; `out` valid for `capacity` writes unless null.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn bale_core_calendar_locale_time(
    index: i32,
    hour: u32,
    minute: u32,
    regional_twelve_hour: u8,
    am: *const u16,
    am_len: usize,
    pm: *const u16,
    pm_len: usize,
    out: *mut u16,
    capacity: usize,
) -> i32 {
    // SAFETY: the caller guarantees both designators (# Safety).
    let (am, pm) = unsafe { (units(am, am_len), units(pm, pm_len)) };
    let text = catch_unwind(AssertUnwindSafe(|| {
        if hour > 23 || minute > 59 {
            return None;
        }
        let copy = copy(index)?;
        Some(locale::time(
            copy,
            hour,
            minute,
            regional_twelve_hour != 0,
            am,
            pm,
        ))
    }));
    match text {
        // SAFETY: the caller guarantees the buffer (# Safety).
        Ok(Some(Some(text))) => unsafe { put(&text, out, capacity) },
        Ok(Some(None)) => REGIONAL_CLOCK,
        _ => NO_TEXT,
    }
}
