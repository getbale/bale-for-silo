//! C ABI of a page's data (catalog.rs): a handle that is opened from the server's answer, asked named questions, and
//! freed. A page never changes, so any number of threads may use one at once.

use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::abi::{CALL_FAILED, CALL_INVALID_ARGUMENT, CALL_OK, bytes, error_body, hand_out};
use crate::catalog::Page;

/// Runs `work`, turning a panic into an error so it never unwinds into C#. The message names only the call.
pub(crate) fn guarded<T>(
    name: &str,
    work: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| Err(format!("{name} panicked")))
}

/// # Safety
///
/// `name` must point to `len` readable bytes unless `len` is 0.
pub(crate) unsafe fn text<'a>(name: *const u8, len: usize) -> Option<&'a str> {
    // SAFETY: as this function's.
    std::str::from_utf8(unsafe { bytes(name, len) }?).ok()
}

/// Hands a new page to the caller, or the message why there is none.
///
/// # Safety
///
/// The three pointers must be valid for writes.
unsafe fn hand_out_page(
    result: Result<Page, String>,
    out: *mut *const Page,
    error: *mut *mut u8,
    error_len: *mut usize,
) -> i32 {
    match result {
        Ok(page) => {
            // SAFETY: the caller guarantees `out` is writable.
            unsafe { out.write(Box::into_raw(Box::new(page))) };
            CALL_OK
        }
        Err(message) => {
            // SAFETY: the caller guarantees both are writable.
            unsafe { hand_out(error_body(&message), error, error_len) };
            CALL_FAILED
        }
    }
}

/// Opens the page `name` from the server's answer, with JSON `options`. On `CALL_OK` writes a page to `out`, to be
/// released with [`bale_core_page_free`]; on `CALL_FAILED` a JSON message to `error`, to be released with
/// `bale_core_free`. What isn't written is left as it was.
///
/// # Safety
///
/// `name`, `options` and `answer` must point to as many readable bytes as their lengths say (a pointer may dangle when
/// its length is 0), and `out`, `error` and `error_len` must be valid for writes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_page_open(
    name: *const u8,
    name_len: usize,
    options: *const u8,
    options_len: usize,
    answer: *const u8,
    answer_len: usize,
    out: *mut *const Page,
    error: *mut *mut u8,
    error_len: *mut usize,
) -> i32 {
    if out.is_null() || error.is_null() || error_len.is_null() {
        return CALL_INVALID_ARGUMENT;
    }
    // SAFETY: the caller guarantees the three ranges are readable.
    let arguments = unsafe {
        (
            text(name, name_len),
            bytes(options, options_len),
            bytes(answer, answer_len),
        )
    };
    let (Some(name), Some(options), Some(answer)) = arguments else {
        return CALL_INVALID_ARGUMENT;
    };
    let page = guarded(name, || Page::open(name, options, answer));
    // SAFETY: checked non-null above; the caller guarantees they are writable.
    unsafe { hand_out_page(page, out, error, error_len) }
}

/// Answers a named question about the page: JSON in, JSON out, as `bale_core_call`.
///
/// # Safety
///
/// `page` must be null or an open page, which stays open until this returns; the rest as `bale_core_call`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_page_call(
    page: *const Page,
    name: *const u8,
    name_len: usize,
    input: *const u8,
    input_len: usize,
    output: *mut *mut u8,
    output_len: *mut usize,
) -> i32 {
    if output.is_null() || output_len.is_null() {
        return CALL_INVALID_ARGUMENT;
    }
    // SAFETY: the caller guarantees the page is open and both ranges are readable.
    let arguments = unsafe { (page.as_ref(), text(name, name_len), bytes(input, input_len)) };
    let (Some(page), Some(name), Some(input)) = arguments else {
        return CALL_INVALID_ARGUMENT;
    };
    let (status, body) = match guarded(name, || page.call(name, input)) {
        Ok(body) => (CALL_OK, body),
        Err(message) => (CALL_FAILED, error_body(&message)),
    };
    // SAFETY: checked non-null above; the caller guarantees they are writable.
    unsafe { hand_out(body, output, output_len) };
    status
}

/// Makes a new page with the edit `name` applied to `page`, which stays as it is. Results as [`bale_core_page_open`].
///
/// # Safety
///
/// `page` must be null or an open page, which stays open until this returns. The rest as [`bale_core_page_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_page_edit(
    page: *const Page,
    name: *const u8,
    name_len: usize,
    input: *const u8,
    input_len: usize,
    out: *mut *const Page,
    error: *mut *mut u8,
    error_len: *mut usize,
) -> i32 {
    if out.is_null() || error.is_null() || error_len.is_null() {
        return CALL_INVALID_ARGUMENT;
    }
    // SAFETY: the caller guarantees the page is open and both ranges are readable.
    let arguments = unsafe { (page.as_ref(), text(name, name_len), bytes(input, input_len)) };
    let (Some(page), Some(name), Some(input)) = arguments else {
        return CALL_INVALID_ARGUMENT;
    };
    let edited = guarded(name, || page.edit(name, input));
    // SAFETY: checked non-null above; the caller guarantees they are writable.
    unsafe { hand_out_page(edited, out, error, error_len) }
}

/// Releases a page. Null is ignored.
///
/// # Safety
///
/// `page` must be null or an open page that nothing uses any more, released once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_page_free(page: *const Page) {
    if !page.is_null() {
        // SAFETY: hand_out_page leaked this box; the caller hands it back exactly once.
        drop(unsafe { Box::from_raw(page.cast_mut()) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::abi::bale_core_free;
    use crate::calendar_calls::tests::{a_month, art_of};
    use serde_json::json;

    fn open(name: &str, options: &str, answer: &str) -> (i32, *const Page, String) {
        let (mut page, mut error, mut error_len) = (std::ptr::null(), std::ptr::null_mut(), 0);
        // SAFETY: test: the texts outlive the call and their lengths are passed with them; the rest are writable locals.
        let status = unsafe {
            bale_core_page_open(
                name.as_ptr(),
                name.len(),
                options.as_ptr(),
                options.len(),
                answer.as_ptr(),
                answer.len(),
                &mut page,
                &mut error,
                &mut error_len,
            )
        };
        (status, page, take(error, error_len))
    }

    fn call(page: *const Page, name: &str, input: &str) -> (i32, String) {
        let (mut output, mut output_len) = (std::ptr::null_mut(), 0);
        // SAFETY: test: as in open(); `page` is null or open.
        let status = unsafe {
            bale_core_page_call(
                page,
                name.as_ptr(),
                name.len(),
                input.as_ptr(),
                input.len(),
                &mut output,
                &mut output_len,
            )
        };
        (status, take(output, output_len))
    }

    fn edit(page: *const Page, name: &str, input: &str) -> (i32, *const Page, String) {
        let (mut out, mut error, mut error_len) = (std::ptr::null(), std::ptr::null_mut(), 0);
        // SAFETY: test: as in open(); `page` is null or open.
        let status = unsafe {
            bale_core_page_edit(
                page,
                name.as_ptr(),
                name.len(),
                input.as_ptr(),
                input.len(),
                &mut out,
                &mut error,
                &mut error_len,
            )
        };
        (status, out, take(error, error_len))
    }

    fn take(buffer: *mut u8, len: usize) -> String {
        // SAFETY: test: a buffer the library just handed out (or null with length 0), released once after the copy.
        unsafe {
            let text = String::from_utf8(bytes(buffer, len).unwrap().to_vec()).unwrap();
            bale_core_free(buffer, len);
            text
        }
    }

    #[test]
    fn a_page_opens_answers_and_is_freed() {
        let answer = r#"{"items": [{"key": "k", "items": [{"title": "T"}]}]}"#;
        let (status, page, error) = open("landing.discover", r#"{"server": "https://s"}"#, answer);
        assert_eq!((status, error.as_str()), (CALL_OK, ""));
        let (status, rows) = call(page, "rows", "null");
        assert!(status == CALL_OK && rows.contains(r#""id":"k""#), "{rows}");
        assert_eq!(call(page, "nope", "null").0, CALL_FAILED);

        let (status, none, error) = edit(page, "nope", "null");
        assert!(status == CALL_FAILED && none.is_null() && !error.is_empty());
        // SAFETY: test: the page is open and not used again.
        unsafe { bale_core_page_free(page) };
    }

    #[test]
    fn an_edited_page_lives_on_without_the_one_it_was_made_from() {
        let month: *const Page = Box::into_raw(Box::new(Page::Calendar(a_month())));
        let art = art_of("wide", "https://s/a.jpg", None);
        let art = json!({ "day": 0, "id": "a", "art": art }).to_string();
        let (status, edited, error) = edit(month, "art", &art);
        assert_eq!((status, error.as_str()), (CALL_OK, ""));
        // SAFETY: test: the month is open and not used again.
        unsafe { bale_core_page_free(month) };
        // It has its art, so it wants none.
        let day = json!({ "day": 0, "now": 0 }).to_string();
        assert_eq!(call(edited, "wanted", &day), (CALL_OK, "[]".to_owned()));
        // SAFETY: as above.
        unsafe { bale_core_page_free(edited) };
    }

    #[test]
    fn bad_arguments_give_no_page() {
        let (status, page, error) = open("landing.discover", "{}", "{}");
        assert!(status == CALL_FAILED && page.is_null() && !error.is_empty());
        assert_eq!(
            call(std::ptr::null(), "rows", "null").0,
            CALL_INVALID_ARGUMENT
        );
        assert_eq!(
            edit(std::ptr::null(), "art", "null").0,
            CALL_INVALID_ARGUMENT
        );
        // SAFETY: test: null is allowed.
        unsafe { bale_core_page_free(std::ptr::null()) };
    }
}
