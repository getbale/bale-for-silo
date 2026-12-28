//! What the player's page in C# calls (ABI 116): it opens a visit when it is navigated to, with what the window made ready
//! (`prepared`), and tells it of its elements, its keys (`controls_abi.rs`) and the app's life. Everything comes from the UI
//! thread, and may come from inside a call to the page ([`HostCalls`]).
//!
//! A visit ends by itself once its film is gone and it isn't on screen any more: it says so ([`Ask::Over`]) and never calls
//! the page again. Until then the page keeps itself callable.
//!
//! [`Ask::Over`]: bale_app::player_host::Ask::Over

use std::ffi::c_void;

use bale_app::player_host::{Answer as HostAnswer, Opening};
use bale_core::player_subtitles::layout::Panel;
use windows::UI::Composition::ContainerVisual;
use windows_core::{IInspectable, Interface};

use super::super::{E_INVALIDARG, E_POINTER, OK, S_FALSE, text};
use super::from_host;
use super::host::{Host, HostCalls};
use super::subtitle_place::SubtitlePlace;

/// Opens the visit that the window made ready. `panel`: the page's SwapChainPanel for the subtitles, of `size`. S_FALSE:
/// nothing was made ready, and there is nothing to play.
///
/// # Safety
/// `json` points to the `length` bytes of an [`Opening`]; `calls` and `size` are readable, `player` is writable; `panel` is a
/// live object of the page. What is in `calls` stays callable until [`Ask::Over`](bale_app::player_host::Ask::Over).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_player_open(
    json: *const u8,
    length: usize,
    calls: *const HostCalls,
    panel: *mut c_void,
    size: *const Panel,
    player: *mut u64,
) -> i32 {
    // SAFETY: the caller's promise.
    let (json, calls, size, panel) = unsafe {
        (
            text(json, length),
            calls.as_ref(),
            size.as_ref(),
            IInspectable::from_raw_borrowed(&panel),
        )
    };
    let (Some(host), Some(size), false) =
        (calls.copied().and_then(Host::of), size, player.is_null())
    else {
        return E_POINTER;
    };
    let Some(Ok(opening)) = json.map(serde_json::from_str::<Opening>) else {
        return E_INVALIDARG;
    };
    let place = SubtitlePlace::Panel(panel.cloned());
    match from_host::open(opening, host, place, *size) {
        Ok(Some(number)) => {
            // SAFETY: checked non-null; writable as the caller promises.
            unsafe { player.write(number) };
            OK
        }
        Ok(None) => S_FALSE,
        Err(code) => code,
    }
}

fn code(done: Result<(), i32>) -> i32 {
    done.err().unwrap_or(OK)
}

/// The page is on screen: the film starts.
#[unsafe(no_mangle)]
pub extern "C" fn bale_player_loaded(player: u64) -> i32 {
    code(from_host::loaded(player))
}

/// The page left the screen. The visit ends on its own from here.
#[unsafe(no_mangle)]
pub extern "C" fn bale_player_left(player: u64) -> i32 {
    code(from_host::left(player))
}

/// Windows suspends the app, and waits until the page is told that it can (`Ask::FinishSuspend`). E_HANDLE: there is nothing
/// to wait for.
#[unsafe(no_mangle)]
pub extern "C" fn bale_player_suspend(player: u64) -> i32 {
    code(from_host::suspend(player))
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_player_resume(player: u64, is_in_background: i32) -> i32 {
    code(from_host::resume(player, is_in_background != 0))
}

/// The answer to the question with this `number`. Each gets one, from inside the question's call or later.
///
/// # Safety
/// `json` points to the `length` bytes of an [`HostAnswer`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_player_answer(
    player: u64,
    number: u64,
    json: *const u8,
    length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let answer = unsafe { text(json, length) }.map(serde_json::from_str::<HostAnswer>);
    let Some(Ok(answer)) = answer else {
        // The question must not wait for ever.
        _ = from_host::answered(player, number, HostAnswer::Is(false));
        return E_INVALIDARG;
    };
    code(from_host::answered(player, number, answer))
}

/// The page's visual for the film's picture (`Ask::ShowPicture`), of this size in pixels.
///
/// # Safety
/// `visual` is a live container visual of the window.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_player_show_film(
    player: u64,
    film: u64,
    visual: *mut c_void,
    width: u32,
    height: u32,
) -> i32 {
    // SAFETY: the caller's promise.
    let Some(visual) = (unsafe { IInspectable::from_raw_borrowed(&visual) }) else {
        return E_POINTER;
    };
    let visual = visual.cast::<ContainerVisual>();
    let shown = visual.map_err(|error| error.code().0);
    code(shown.and_then(|visual| from_host::show_film(player, film, visual, (width, height))))
}

/// The page's panel for the subtitles has another size or scale. The film's size in it isn't read.
///
/// # Safety
/// `size` is readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_player_resize_subtitles(player: u64, size: *const Panel) -> i32 {
    // SAFETY: the caller's promise.
    let Some(size) = (unsafe { size.as_ref() }) else {
        return E_POINTER;
    };
    code(from_host::resize_subtitles(player, *size))
}
