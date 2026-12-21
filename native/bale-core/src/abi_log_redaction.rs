//! Text ABI for the log masking (`log_redaction.rs`): one call per log line, UTF-16 in and out. Every failure is a
//! negative number and never holds any of the line; C# then withholds the line.

use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::log_redaction::{for_production, mask_credentials};

/// A null line, a panic, or a result too long to count.
const FAILED: i32 = -1;
/// Nothing to mask: the caller keeps its own string.
const UNCHANGED: i32 = -2;

/// Masks credentials. Returns the masked line's length, and writes it when `capacity` holds it.
///
/// # Safety
/// `text` valid for `len` reads and `out` for `capacity` writes, unless null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_log_mask_credentials(
    text: *const u16,
    len: usize,
    out: *mut u16,
    capacity: usize,
) -> i32 {
    // SAFETY: the caller guarantees both buffers (# Safety).
    unsafe { mask(mask_credentials, text, len, out, capacity) }
}

/// Masks credentials, URLs, query strings and addresses; otherwise as [`bale_core_log_mask_credentials`].
///
/// # Safety
/// `text` valid for `len` reads and `out` for `capacity` writes, unless null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_log_for_production(
    text: *const u16,
    len: usize,
    out: *mut u16,
    capacity: usize,
) -> i32 {
    // SAFETY: the caller guarantees both buffers (# Safety).
    unsafe { mask(for_production, text, len, out, capacity) }
}

/// # Safety
/// `text` valid for `len` reads and `out` for `capacity` writes, unless null.
unsafe fn mask(
    rule: fn(&[u16]) -> Option<Vec<u16>>,
    text: *const u16,
    len: usize,
    out: *mut u16,
    capacity: usize,
) -> i32 {
    if text.is_null() {
        return FAILED;
    }
    // SAFETY: non-null; the caller guarantees `len` readable units for this call.
    let text = unsafe { std::slice::from_raw_parts(text, len) };
    let masked = match catch_unwind(AssertUnwindSafe(|| rule(text))) {
        Ok(Some(masked)) => masked,
        Ok(None) => return UNCHANGED,
        Err(_) => return FAILED,
    };
    if !out.is_null() && masked.len() <= capacity {
        // SAFETY: non-null and large enough; the caller guarantees `capacity` writable units.
        unsafe { std::ptr::copy_nonoverlapping(masked.as_ptr(), out, masked.len()) };
    }
    i32::try_from(masked.len()).unwrap_or(FAILED)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_or_a_small_buffer_writes_nothing() {
        let line: Vec<u16> = "st=x".encode_utf16().collect();
        let mut out = [7u16; 13];
        let mut call = |rule, text: *const u16, capacity| {
            // SAFETY: `text` is null or `line`; `capacity` never passes `out`'s length.
            let result = unsafe { mask(rule, text, line.len(), out.as_mut_ptr(), capacity) };
            (result, out[0])
        };
        assert_eq!(call(mask_credentials, std::ptr::null(), 13), (FAILED, 7));
        assert_eq!(call(|_| panic!("test"), line.as_ptr(), 13), (FAILED, 7));
        assert_eq!(call(|_| None, line.as_ptr(), 13), (UNCHANGED, 7));
        assert_eq!(call(mask_credentials, line.as_ptr(), 12), (13, 7));
        assert_eq!(
            call(mask_credentials, line.as_ptr(), 13),
            (13, u16::from(b's'))
        );
    }
}
