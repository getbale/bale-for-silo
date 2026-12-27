//! What the debug commands ask of the player's subtitles. Only in test builds (`debug-probes`).

use super::super::{E_INVALIDARG, E_POINTER, OK, text};
use super::{Now, optional_text, with, with_now};

/// A font for `bale_ui_subtitles_load`.
#[repr(C)]
pub struct Font {
    name: *const u8,
    name_length: usize,
    data: *const u8,
    length: usize,
}

/// Draws a text given by hand over the film that plays. Answers the layer's result.
///
/// # Safety
/// `script` points to `length` readable bytes and `fonts` to `count` fonts, whose names are UTF-8 and readable like their
/// data. `now` is readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_subtitles_load(
    handle: u64,
    format: u32,
    script: *const u8,
    length: usize,
    fonts: *const Font,
    count: usize,
    now: *const Now,
) -> i32 {
    if script.is_null() || (fonts.is_null() && count != 0) {
        return E_POINTER;
    }
    let mut named = Vec::new();
    for index in 0..count {
        // SAFETY: the caller's promise.
        let font = unsafe { &*fonts.add(index) };
        // SAFETY: as above.
        let Some(name) = (unsafe { text(font.name, font.name_length) }) else {
            return E_INVALIDARG;
        };
        if font.data.is_null() {
            return E_POINTER;
        }
        // SAFETY: as above.
        named.push((name, unsafe {
            std::slice::from_raw_parts(font.data, font.length)
        }));
    }
    // SAFETY: as above.
    unsafe {
        let script = std::slice::from_raw_parts(script, length);
        with_now(handle, now, |subtitles, now| {
            subtitles.load_by_hand(format, script, &named, now)
        })
    }
}

/// What draws and how it does. Give the text back to `bale_ui_free`.
///
/// # Safety
/// `report` and `length` are writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_subtitles_report(
    handle: u64,
    report: *mut *mut u8,
    length: *mut usize,
) -> i32 {
    // SAFETY: the caller's promise.
    with(handle, |subtitles| unsafe {
        give(subtitles.overlay_report(), report, length)
    })
}

/// How the closed captions do. `route`: how the film plays, in the page's words, or null without a mount. Give the text back
/// to `bale_ui_free`.
///
/// # Safety
/// `route` is null or points to `route_length` bytes of UTF-8; `report` and `length` are writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_subtitles_captions_report(
    handle: u64,
    route: *const u8,
    route_length: usize,
    report: *mut *mut u8,
    length: *mut usize,
) -> i32 {
    // SAFETY: the caller's promise.
    with(handle, |subtitles| unsafe {
        let route = optional_text(route, route_length);
        give(subtitles.captions_report(route), report, length)
    })
}

/// # Safety
/// `given` and `length` are null or writable.
unsafe fn give(text: String, given: *mut *mut u8, length: *mut usize) -> i32 {
    if given.is_null() || length.is_null() {
        return E_POINTER;
    }
    let text = text.into_bytes().into_boxed_slice();
    // SAFETY: checked non-null; writable as the caller promises.
    unsafe {
        length.write(text.len());
        given.write(Box::into_raw(text).cast());
    }
    OK
}
