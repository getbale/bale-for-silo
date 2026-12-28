//! What the player's page in C# calls (ABI 115): it opens a visit when it is navigated to, with what the window made ready
//! (`prepared`), and tells it of its elements, its keys (`controls_abi.rs`) and the app's life. Everything comes from the UI
//! thread, and may come from inside a call to the page ([`HostCalls`]).
//!
//! A visit ends by itself once its film is gone and it isn't on screen any more: it says so ([`Ask::Over`]) and never calls
//! the page again. Until then the page keeps itself callable.
//!
//! [`Ask::Over`]: bale_app::player_host::Ask::Over

use std::ffi::c_void;
use std::rc::Rc;
use std::sync::Arc;

use bale_app::player_face::{Console, Opened, PlayerFace};
use bale_app::player_flow::order::{Answer, Event, Leave};
use bale_app::player_host::{Answer as HostAnswer, Opening};
use bale_core::abi_api::ApiSession;
use bale_core::player_subtitles::layout::Panel;
use bale_core::title_choice::AudioCapabilities;
use ui::win::UiThread;
use windows::UI::Composition::ContainerVisual;
use windows_core::{IInspectable, Interface};

use super::super::app_abi::window::session as login;
use super::super::{E_HANDLE, E_INVALIDARG, E_POINTER, E_UNEXPECTED, OK, S_FALSE, text};
use super::controls::Controls;
use super::host::{Host, HostCalls};
use super::prepared::{self, Prepared};
use super::subtitles::Subtitles;
use super::visit::{Beginning, Visit};
use super::{add, guarded, happen, next_number, visit, with};
use crate::console;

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
    let Some(prepared) = prepared::take() else {
        return S_FALSE;
    };
    let opened = guarded(|| open(prepared, opening, host, (panel.cloned(), *size)));
    match opened {
        Some(Ok(number)) => {
            // SAFETY: checked non-null; writable as the caller promises.
            unsafe { player.write(number) };
            OK
        }
        Some(Err(error)) => error.code().0,
        None => E_UNEXPECTED,
    }
}

fn open(
    prepared: Prepared,
    opening: Opening,
    host: Host,
    (panel, size): (Option<IInspectable>, Panel),
) -> windows_core::Result<u64> {
    let ui = UiThread::current()?;
    let session = login::open();
    let server = session.as_ref().map(|session| session.address().to_owned());
    let session = session.unwrap_or_else(|| Arc::new(ApiSession::of_nobody()));
    let request = &prepared.request;
    let opened = Opened {
        title: Arc::clone(&prepared.title),
        library: prepared.library.clone(),
        file: request.launch.file_id.clone(),
        override_position: request.place,
        keeps_place: request.keeps_place,
        episode_number_end: prepared.episode_number_end,
        is_debug_url: request.debug_file.is_some(),
    };
    let console = Console {
        clock: opening.clock,
        server: server
            .as_ref()
            .map_or_else(String::new, |server| format!("{server}/")),
        display: console::here().and_then(console::Console::display_match),
        audio: AudioCapabilities::of_bale(),
    };
    let face = PlayerFace::new(opened, console, session.memory.settings.clone());
    let number = next_number();
    let beginning = Beginning {
        number,
        host,
        ui: ui.clone(),
        session,
        title: prepared.title,
        library: prepared.library,
        request: prepared.request,
        controls: Controls::new(face),
        subtitles: Subtitles::new(number, ui, host, panel, size),
    };
    add(Rc::new(Visit::new(beginning, server)));
    Ok(number)
}

/// Whether there is such a visit, which now hears of the event.
fn tell(player: u64, event: Event) -> i32 {
    if visit(player).is_none() {
        return E_HANDLE;
    }
    happen(player, event);
    OK
}

/// The page is on screen: the film starts.
#[unsafe(no_mangle)]
pub extern "C" fn bale_player_loaded(player: u64) -> i32 {
    tell(player, Event::Loaded)
}

/// The page left the screen. The visit ends on its own from here.
#[unsafe(no_mangle)]
pub extern "C" fn bale_player_left(player: u64) -> i32 {
    super::left(player);
    tell(player, Event::LeaveScreen)
}

/// Windows suspends the app, and waits until the page is told that it can (`Ask::FinishSuspend`). E_HANDLE: there is nothing
/// to wait for.
#[unsafe(no_mangle)]
pub extern "C" fn bale_player_suspend(player: u64) -> i32 {
    tell(player, Event::Suspend(Leave::Suspended))
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_player_resume(player: u64, is_in_background: i32) -> i32 {
    let is_in_background = is_in_background != 0;
    tell(player, Event::Resume { is_in_background })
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
        tell(player, Event::Answered(number, Answer::Is(false)));
        return E_INVALIDARG;
    };
    let told = with(player, |visit| visit.page_answered(number, answer));
    told.map_or(E_HANDLE, |()| OK)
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
    let shown = with(player, |visit| {
        let visual: ContainerVisual = visual.cast()?;
        visit.show_film(film, visual, (width, height));
        windows_core::Result::Ok(())
    });
    shown.map_or(E_HANDLE, |shown| {
        shown.map_or_else(|error| error.code().0, |()| OK)
    })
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
    let resized = with(player, |visit| {
        visit.subtitles.resized(*size);
        // After whatever is under way.
        visit.lay_out_subtitles();
    });
    resized.map_or(E_HANDLE, |()| OK)
}
