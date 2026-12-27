//! C ABI of a title's page (title_page.rs): a handle that takes events and answers questions, one at a time.

use std::sync::{Mutex, PoisonError};

use crate::abi::{CALL_FAILED, CALL_INVALID_ARGUMENT, CALL_OK, bytes, error_body, hand_out};
use crate::abi_meters::{create, destroy};
use crate::abi_page::{guarded, text};
use crate::catalog::Page;
use crate::title_page::TitlePage;

/// Opens a page that has no title yet. To be released with [`bale_core_title_page_free`].
#[unsafe(no_mangle)]
pub extern "C" fn bale_core_title_page_open() -> *mut Mutex<TitlePage> {
    create(TitlePage::default())
}

/// Takes an event, given as JSON, and answers with the steps that follow as JSON, or with a JSON message on `CALL_FAILED`;
/// either is to be released with `bale_core_free`.
///
/// # Safety
///
/// `page` must be null or an open title page, and `answer`, what a read of it brought, null or an open page; both stay
/// open until this returns. `event` must point to `event_len` readable bytes, and `output` and `output_len` must be null
/// or valid for writes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_title_page_step(
    page: *mut Mutex<TitlePage>,
    answer: *const Page,
    event: *const u8,
    event_len: usize,
    output: *mut *mut u8,
    output_len: *mut usize,
) -> i32 {
    // SAFETY: the caller guarantees the answer is open and the range is readable.
    let (answer, event) = unsafe { (answer.as_ref(), bytes(event, event_len)) };
    let Some(event) = event else {
        return CALL_INVALID_ARGUMENT;
    };
    let step = |page: &mut TitlePage| page.step_json(event, answer);
    // SAFETY: as this function's.
    unsafe { on_page(page, "a title page event", step, output, output_len) }
}

/// Answers a named question about the page: JSON in, JSON out, as `bale_core_call`. A drawing uses up what is for one
/// drawing only.
///
/// # Safety
///
/// `page` must be null or an open title page, which stays open until this returns; the rest as `bale_core_call`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_title_page_call(
    page: *mut Mutex<TitlePage>,
    name: *const u8,
    name_len: usize,
    input: *const u8,
    input_len: usize,
    output: *mut *mut u8,
    output_len: *mut usize,
) -> i32 {
    // SAFETY: the caller guarantees both ranges are readable.
    let (name, input) = unsafe { (text(name, name_len), bytes(input, input_len)) };
    let (Some(name), Some(input)) = (name, input) else {
        return CALL_INVALID_ARGUMENT;
    };
    let call = |page: &mut TitlePage| page.call(name, input);
    // SAFETY: as this function's.
    unsafe { on_page(page, name, call, output, output_len) }
}

/// Hands out the title with this id as the page has it, for a start of the player (`title_page/picks.rs`,
/// `title_to_start`): a page to be released with `bale_core_page_free`, null when the start has to read it.
///
/// # Safety
///
/// `page` must be null or an open title page, which stays open until this returns; `id` must point to `id_len` readable
/// bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_title_page_title(
    page: *mut Mutex<TitlePage>,
    id: *const u8,
    id_len: usize,
) -> *const Page {
    // SAFETY: the caller guarantees the page is open and the range is readable.
    let (page, id) = unsafe { (page.as_ref(), text(id, id_len)) };
    let (Some(page), Some(id)) = (page, id) else {
        return std::ptr::null();
    };
    let page = page.lock().unwrap_or_else(PoisonError::into_inner);
    let title = page.title_to_start(id).cloned();
    title.map_or(std::ptr::null(), |title| {
        Box::into_raw(Box::new(Page::Title(title)))
    })
}

/// Answers how a start of `title` goes, by the viewer's picks and what Auto goes by: JSON, as `bale_core_title_page_call`.
///
/// # Safety
///
/// `page` must be null or an open title page, and `title` null or an open page; both stay open until this returns.
/// `output` and `output_len` must be null or valid for writes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_title_page_launch(
    page: *mut Mutex<TitlePage>,
    title: *const Page,
    output: *mut *mut u8,
    output_len: *mut usize,
) -> i32 {
    // SAFETY: the caller guarantees the title is open.
    let Some(Page::Title(title)) = (unsafe { title.as_ref() }) else {
        return CALL_INVALID_ARGUMENT;
    };
    let launch = |page: &mut TitlePage| {
        serde_json::to_vec(&page.launch(title)).map_err(|_| "a start is no JSON".to_owned())
    };
    // SAFETY: as this function's.
    unsafe { on_page(page, "a start", launch, output, output_len) }
}

/// Hands out what `work` makes of the page, or the message why it can't.
///
/// # Safety
///
/// `page` must be null or an open title page, which stays open until this returns; `output` and `output_len` null or valid
/// for writes.
unsafe fn on_page(
    page: *mut Mutex<TitlePage>,
    name: &str,
    work: impl FnOnce(&mut TitlePage) -> Result<Vec<u8>, String>,
    output: *mut *mut u8,
    output_len: *mut usize,
) -> i32 {
    // SAFETY: the caller guarantees the page is open.
    let page = unsafe { page.as_ref() };
    let Some(page) = page.filter(|_| !output.is_null() && !output_len.is_null()) else {
        return CALL_INVALID_ARGUMENT;
    };
    let worked = guarded(name, || {
        work(&mut page.lock().unwrap_or_else(PoisonError::into_inner))
    });
    let (status, body) = match worked {
        Ok(body) => (CALL_OK, body),
        Err(message) => (CALL_FAILED, error_body(&message)),
    };
    // SAFETY: checked non-null above; the caller guarantees they are writable.
    unsafe { hand_out(body, output, output_len) };
    status
}

/// Releases a page. Null is ignored.
///
/// # Safety
///
/// `page` must be null or an open title page that nothing uses any more, released once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_title_page_free(page: *mut Mutex<TitlePage>) {
    // SAFETY: as this function's.
    unsafe { destroy(page) }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::abi::bale_core_free;
    use crate::abi_page::bale_core_page_free;
    use crate::catalog::title::Title;

    /// Takes the buffer a call just handed out.
    fn taken(output: *mut u8, len: usize) -> String {
        // SAFETY: test: a buffer the library handed out (or null with length 0), released once after the copy.
        unsafe {
            let text = String::from_utf8(bytes(output, len).unwrap().to_vec()).unwrap();
            bale_core_free(output, len);
            text
        }
    }

    fn step(page: *mut Mutex<TitlePage>, answer: *const Page, event: &str) -> (i32, String) {
        let (mut output, mut len) = (std::ptr::null_mut(), 0);
        // SAFETY: test: both pages are null or open, the text outlives the call, and the rest are writable locals.
        let status = unsafe {
            let (event, event_len) = (event.as_ptr(), event.len());
            bale_core_title_page_step(page, answer, event, event_len, &mut output, &mut len)
        };
        (status, taken(output, len))
    }

    fn call(page: *mut Mutex<TitlePage>, name: &str, input: &str) -> (i32, String) {
        let (mut output, mut len) = (std::ptr::null_mut(), 0);
        // SAFETY: test: as in step().
        let status = unsafe {
            bale_core_title_page_call(
                page,
                name.as_ptr(),
                name.len(),
                input.as_ptr(),
                input.len(),
                &mut output,
                &mut len,
            )
        };
        (status, taken(output, len))
    }

    fn title(page: *mut Mutex<TitlePage>, id: &str) -> *const Page {
        // SAFETY: test: the page is null or open, and the text outlives the call.
        unsafe { bale_core_title_page_title(page, id.as_ptr(), id.len()) }
    }

    fn launch(page: *mut Mutex<TitlePage>, title: *const Page) -> (i32, String) {
        let (mut output, mut len) = (std::ptr::null_mut(), 0);
        // SAFETY: test: both pages are null or open, and the rest are writable locals.
        let status = unsafe { bale_core_title_page_launch(page, title, &mut output, &mut len) };
        (status, taken(output, len))
    }

    const OPEN: &str = r#"{"event":"open","id":"m","kind":"movie"}"#;

    #[test]
    fn a_page_takes_events_answers_questions_and_is_freed() {
        let movie = br#"{ "content_id": "m", "type": "movie", "title": "A film" }"#;
        let movie = Page::Title(Arc::new(Title::read(movie, "https://s").unwrap()));
        let page = bale_core_title_page_open();
        let (status, steps) = step(page, std::ptr::null(), OPEN);
        assert_eq!(status, CALL_OK);
        let read = r#"{"step":"read","ask":1,"what":"title","id":"m"}"#;
        assert_eq!(
            steps,
            format!(r#"[{{"step":"state","loading":"movie"}},{read}]"#)
        );

        let (status, steps) = step(page, &movie, r#"{"event":"answer","ask":1}"#);
        assert!(
            status == CALL_OK && steps.ends_with(r#"{"step":"draw","what":"all"}]"#),
            "{steps}"
        );
        let (status, plays) = call(page, "play", "{}");
        assert_eq!(
            (status, plays.as_str()),
            (CALL_OK, r#"{"id":"m","episode_number_end":null}"#)
        );
        let shown = title(page, "m");
        let start = r#"{"file_id":null,"edition_id":null,"audio_index":null,"subtitle_index":null,"starts_over":false}"#;
        assert_eq!(launch(page, shown), (CALL_OK, start.to_owned()));
        assert!(title(page, "other").is_null());
        // SAFETY: test: the pages are open and freed once; null is ignored.
        unsafe {
            bale_core_page_free(shown);
            bale_core_title_page_free(page);
            bale_core_title_page_free(std::ptr::null_mut());
        }
    }

    #[test]
    fn what_a_page_cannot_use_is_an_error_that_quotes_nothing() {
        let page = bale_core_title_page_open();
        step(page, std::ptr::null(), OPEN);
        for bad in [
            "",
            "null",
            r#"{"event":"secret"}"#,
            r#"{"event":"toggle","flag":"secret"}"#,
        ] {
            let (status, error) = step(page, std::ptr::null(), bad);
            assert!(
                status == CALL_FAILED && !error.contains("secret"),
                "{error}"
            );
        }
        for question in ["draw", "secret"] {
            let (status, error) = call(page, question, r#"{"poster_width":"private"}"#);
            assert!(
                status == CALL_FAILED && !error.contains("private"),
                "{error}"
            );
        }
        // Its answer is of another kind than the read's.
        let (status, error) = step(
            page,
            &Page::Seasons(Vec::new()),
            r#"{"event":"answer","ask":1}"#,
        );
        assert_eq!(status, CALL_FAILED, "{error}");

        let nothing = std::ptr::null_mut();
        assert_eq!(
            step(nothing, std::ptr::null(), OPEN).0,
            CALL_INVALID_ARGUMENT
        );
        assert_eq!(call(nothing, "play", "{}").0, CALL_INVALID_ARGUMENT);
        assert!(title(nothing, "m").is_null());
        let seasons = Page::Seasons(Vec::new());
        assert_eq!(launch(page, &seasons).0, CALL_INVALID_ARGUMENT);
        assert_eq!(launch(page, std::ptr::null()).0, CALL_INVALID_ARGUMENT);
        // SAFETY: test: as above.
        unsafe { bale_core_title_page_free(page) };
    }
}
