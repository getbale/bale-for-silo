//! C ABI of the cards a grid has loaded (catalog/grid_list.rs): a handle that takes named steps, one at a time.

use std::sync::{Mutex, PoisonError};

use crate::abi::{CALL_FAILED, CALL_INVALID_ARGUMENT, CALL_OK, bytes, error_body, hand_out};
use crate::abi_meters::{create, destroy, with};
use crate::abi_page::guarded;
use crate::catalog::Page;
use crate::catalog::grid_list::GridList;

/// Opens an empty list, or with `on_screen` a second one that reads the pages of that list again. To be released with
/// [`bale_core_grid_list_free`].
///
/// # Safety
///
/// `on_screen` must be null or an open list, which stays open until this returns.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_grid_list_open(
    on_screen: *mut Mutex<GridList>,
) -> *mut Mutex<GridList> {
    // SAFETY: as this function's.
    create(unsafe { with(on_screen, GridList::default(), |list| list.refresh()) })
}

/// Takes a step, given as JSON, and answers with the list's state as JSON, or with a JSON message on `CALL_FAILED`; either
/// is to be released with `bale_core_free`. Writes to `cards` a new page of all cards if the step changed them, to be
/// released with `bale_core_page_free`, else null.
///
/// # Safety
///
/// `list` must be null or an open list, and `page`, the cards of the answer the step brings, null or an open page; both
/// stay open until this returns. `step` must point to `step_len` readable bytes, and `cards`, `output` and `output_len`
/// must be valid for writes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_grid_list_step(
    list: *mut Mutex<GridList>,
    page: *const Page,
    step: *const u8,
    step_len: usize,
    cards: *mut *const Page,
    output: *mut *mut u8,
    output_len: *mut usize,
) -> i32 {
    if cards.is_null() || output.is_null() || output_len.is_null() {
        return CALL_INVALID_ARGUMENT;
    }
    // SAFETY: the caller guarantees the list and the page are open and the range is readable.
    let (list, page, step) = unsafe { (list.as_ref(), page.as_ref(), bytes(step, step_len)) };
    let (Some(list), Some(step)) = (list, step) else {
        return CALL_INVALID_ARGUMENT;
    };
    let stepped = guarded("a grid list step", || {
        let page = match page {
            Some(Page::Landing(cards)) => Some(cards),
            Some(Page::Title(_) | Page::Calendar(_)) => {
                return Err("this page has no cards for a list".to_owned());
            }
            None => None,
        };
        let mut list = list.lock().unwrap_or_else(PoisonError::into_inner);
        list.step(step, page)
    });
    let (status, body, new) = match stepped {
        Ok(stepped) => (CALL_OK, stepped.state, stepped.cards),
        Err(message) => (CALL_FAILED, error_body(&message), None),
    };
    let new = new.map_or(std::ptr::null(), |cards| {
        Box::into_raw(Box::new(Page::Landing(cards))).cast_const()
    });
    // SAFETY: checked non-null above; the caller guarantees they are writable.
    unsafe {
        cards.write(new);
        hand_out(body, output, output_len);
    }
    status
}

/// Releases a list. Null is ignored.
///
/// # Safety
///
/// `list` must be null or an open list that nothing uses any more, released once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_grid_list_free(list: *mut Mutex<GridList>) {
    // SAFETY: as this function's.
    unsafe { destroy(list) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::abi::bale_core_free;
    use crate::abi_page::bale_core_page_free;
    use crate::catalog::title::Title;

    fn step(
        list: *mut Mutex<GridList>,
        page: *const Page,
        step: &str,
    ) -> (i32, *const Page, String) {
        let (mut cards, mut output, mut len) = (std::ptr::null(), std::ptr::null_mut(), 0);
        // SAFETY: test: `list` and `page` are null or open, the text outlives the call, and the rest are writable locals.
        let status = unsafe {
            bale_core_grid_list_step(
                list,
                page,
                step.as_ptr(),
                step.len(),
                &mut cards,
                &mut output,
                &mut len,
            )
        };
        // SAFETY: test: a buffer the library just handed out (or null with length 0), released once after the copy.
        let text = unsafe {
            let text = String::from_utf8(bytes(output, len).unwrap().to_vec()).unwrap();
            bale_core_free(output, len);
            text
        };
        (status, cards, text)
    }

    #[test]
    fn a_list_takes_steps_hands_out_its_cards_and_is_freed() {
        let page = Page::of_rows(Vec::new());
        // SAFETY: test: every handle is null or open, and freed once.
        unsafe {
            let list = bale_core_grid_list_open(std::ptr::null_mut());
            let (status, cards, state) = step(list, &page, r#"{"step":"begin","keep":false}"#);
            assert!(status == CALL_OK && cards.is_null(), "{state}");
            let answer =
                r#"{"step":"apply","generation":1,"next":null,"digest":"d","unchanged":false}"#;
            let (status, cards, state) = step(list, &page, answer);
            assert!(status == CALL_OK && !cards.is_null(), "{state}");
            assert!(state.contains(r#""accepted":true"#), "{state}");

            let second = bale_core_grid_list_open(list);
            bale_core_grid_list_free(list);
            let (status, again, state) = step(second, std::ptr::null(), r#"{"step":"stop"}"#);
            assert!(status == CALL_OK && !again.is_null(), "{state}");
            assert!(state.contains(r#""has_page":true"#), "{state}");
            for page in [cards, again] {
                bale_core_page_free(page);
            }
            bale_core_grid_list_free(second);
            bale_core_grid_list_free(std::ptr::null_mut());
        }
    }

    #[test]
    fn a_title_is_no_page_of_cards() {
        let title = Page::Title(Box::new(Title::read(b"{}", "https://s").unwrap()));
        // SAFETY: test: as above.
        unsafe {
            let list = bale_core_grid_list_open(std::ptr::null_mut());
            step(list, std::ptr::null(), r#"{"step":"begin","keep":false}"#);
            let answer =
                r#"{"step":"apply","generation":1,"next":null,"digest":"d","unchanged":false}"#;
            let (status, cards, error) = step(list, &title, answer);
            assert!(status == CALL_FAILED && cards.is_null(), "{error}");
            bale_core_grid_list_free(list);
        }
    }

    #[test]
    fn a_bad_step_is_an_error_that_quotes_nothing() {
        // SAFETY: test: as above.
        unsafe {
            let list = bale_core_grid_list_open(std::ptr::null_mut());
            for bad in [
                "",
                "null",
                r#"{"step":"secret"}"#,
                r#"{"step":"more","retry":"secret"}"#,
            ] {
                let (status, cards, error) = step(list, std::ptr::null(), bad);
                assert!(status == CALL_FAILED && cards.is_null(), "{error}");
                assert!(!error.is_empty() && !error.contains("secret"), "{error}");
            }
            let (status, ..) = step(std::ptr::null_mut(), std::ptr::null(), r#"{"step":"stop"}"#);
            assert_eq!(status, CALL_INVALID_ARGUMENT);
            bale_core_grid_list_free(list);
        }
    }
}
