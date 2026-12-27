//! Where a culture's language is in the table of `calendar_locale.rs`. C# looks it up once for each culture.

use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::calendar_locale as locale;

/// The table index for a culture's name chain: its name, then each parent's, separated by NUL; -1 on a panic.
///
/// # Safety
/// `names` valid for `len` reads unless null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_calendar_locale_find(names: *const u16, len: usize) -> i32 {
    let names = if len == 0 || names.is_null() {
        &[]
    } else {
        // SAFETY: non-null; the caller guarantees `len` readable units for this call.
        unsafe { std::slice::from_raw_parts(names, len) }
    };
    catch_unwind(AssertUnwindSafe(|| {
        let names = String::from_utf16_lossy(names);
        i32::try_from(locale::find(names.split('\0'))).unwrap_or(-1)
    }))
    .unwrap_or(-1)
}
