//! The host's side of the window.
//!
//! - `bale_app_window_open(compositor, container, width, height, scale, assets, assets_length, asks)`: once, before anything
//!   else. `asks(text, length)` gets `Ask`'s JSON on the UI thread, also inside a call to the DLL: the host does it at once,
//!   and may call back. What has an answer gets it with `bale_app_window_answer(json, length)` before `asks` returns.
//! - `bale_app_window_tell(json, length)`: what happened, as `Event`. The first is `start`.
//! - `bale_app_window_key(key, original, is_down, is_repeat)`: a key while the host's element has the focus; [`key_code`].
//! - `bale_app_window_pressed()`: any key goes down, wherever it goes: Home doesn't rest yet.
//! - `bale_app_window_back()`: Back. 0: Bale is to close.
//! - `bale_app_window_drops_key(is_back)`: 1 while keys go nowhere, because one page fades into another.
//! - `bale_app_window_focus(has_focus)`, `_size(width, height, scale)` and `_colours(highlight, backdrop)`: what changed for everything
//!   that is drawn.
//! - `bale_app_window_system(json, length)`: the app leaves the screen, is suspended or comes back; `coming_back.rs`.
//!   `bale_app_window_is_away()`: whether it has left.
//! - `bale_app_window_network_changed()`: the system says so. `bale_app_window_film(is_there)`: a film loads, or that one is over.
//!   Both on any thread; `connection.rs`.
//! - `bale_app_window_player(visual)`: the player can be seen, in this visual of the host's, which is clear until then.
//! - `bale_app_window_open_again()`: Retry, where the host has to say that nothing could be drawn.

use std::ffi::c_void;

use bale_app::navigation::Event;
use bale_app::overlays::host::Ask as LayerAsk;
use bale_app::window::host::Holder;
use bale_app::window::keys::Key;
use ui::log;
use ui::win::UiThread;
use windows::UI::Composition::{Compositor, ContainerVisual, Visual};
use windows_core::{IInspectable, Interface};

use super::keys::Done;
use super::stage::{Size, Stage};
use super::{
    Asks, WINDOW, Window, coming_back, connection, fades, focus, ground, guarded, happen, keys,
    screens, way, with,
};
#[cfg(feature = "debug-probes")]
use crate::abi::app_abi::give;
use crate::abi::app_abi::overlays;
#[cfg(feature = "debug-probes")]
use crate::abi::app_abi::run;
use crate::abi::{E_INVALIDARG, E_POINTER, E_UNEXPECTED, OK, bale_ui_set_accent, pixels, text};
use crate::console::rest;

/// Gives everything that is drawn its place: a container over the whole window that nothing else draws in, `width` by `height`
/// of the host's units, each `scale` pixels.
///
/// # Safety
/// `compositor` and `container` are the window's `Compositor` and a `ContainerVisual` of it, as `IInspectable` pointers that
/// live through the call; `assets` points to `assets_length` bytes; `asks` stays callable while the app runs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_app_window_open(
    compositor: *mut c_void,
    container: *mut c_void,
    width: f32,
    height: f32,
    scale: f32,
    assets: *const u8,
    assets_length: usize,
    asks: Option<Asks>,
) -> i32 {
    let Some(asks) = asks else {
        return E_POINTER;
    };
    export("open", || {
        // SAFETY: the caller's promise; borrowed for the call.
        let (compositor, container, assets) = unsafe {
            (
                IInspectable::from_raw_borrowed(&compositor),
                IInspectable::from_raw_borrowed(&container),
                text(assets, assets_length),
            )
        };
        let (Some(compositor), Some(container), Some(assets)) = (compositor, container, assets)
        else {
            return Err(E_POINTER);
        };
        let size = size(width, height, scale).ok_or(E_INVALIDARG)?;
        let made = || {
            windows_core::Result::Ok(Window {
                asks,
                answer: None,
                compositor: compositor.cast::<Compositor>()?,
                assets: assets.into(),
                ui: UiThread::current()?,
                device: None,
                told: None,
                size,
                highlight: None,
                stage: Stage::new(container.cast::<ContainerVisual>()?),
                gradient: ground::Gradient::default(),
                fades: fades::Fades::default(),
                focus: bale_app::window::focus::Focus::default(),
                keys: bale_app::window::keys::Keys::default(),
                reads: None,
            })
        };
        let window = made().map_err(|error| error.code().0)?;
        connection::begin(window.ui.clone());
        WINDOW.set(Some(window));
        Ok(())
    })
}

/// Runs an export. A panic ends here.
fn export(what: &str, work: impl FnOnce() -> Result<(), i32>) -> i32 {
    match guarded(what, work) {
        Some(Ok(())) => OK,
        Some(Err(code)) => code,
        None => E_UNEXPECTED,
    }
}

fn size(width: f32, height: f32, scale: f32) -> Option<Size> {
    pixels(width, height, scale)?;
    Some(Size {
        width,
        height,
        scale,
    })
}

/// Something happened that the way between the pages follows.
///
/// # Safety
/// `json` points to `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_app_window_tell(json: *const u8, length: usize) -> i32 {
    // SAFETY: the caller's promise.
    let event = unsafe { text(json, length) }.map(serde_json::from_str::<Event>);
    let Some(Ok(event)) = event else {
        log::write("the host told the window something it doesn't know");
        return E_INVALIDARG;
    };
    export("an event", || {
        #[cfg(feature = "debug-probes")]
        super::session::begin_preview(&event);
        happen(event);
        Ok(())
    })
}

/// What the host says to what it is being asked.
///
/// # Safety
/// `json` points to `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_app_window_answer(json: *const u8, length: usize) {
    // SAFETY: the caller's promise.
    let answer = unsafe { text(json, length) }.map(str::to_owned);
    with(|window| window.answer = answer);
}

/// A key as XAML reports it: what it stands for, and the key itself. The answer is [`key_code`]'s.
#[unsafe(no_mangle)]
pub extern "C" fn bale_app_window_key(
    key: i32,
    original: i32,
    is_down: i32,
    is_repeat: i32,
) -> i32 {
    let key = Key {
        key,
        original,
        is_down: is_down != 0,
        is_repeat: is_repeat != 0,
    };
    guarded("a key", || keys::key(key)).map_or(0, key_code)
}

/// A key goes down, whoever gets it: a page, the player or a text field.
#[unsafe(no_mangle)]
pub extern "C" fn bale_app_window_pressed() {
    rest::pressed(super::now());
}

/// The lowest eight bits are the reply (`Reply`), the next eight who had the key: 1 the page, 2 the shell's bar, 3 what is open
/// over them, 0 nobody. The next bit: it was dropped, because its press went elsewhere.
fn key_code(done: Done) -> i32 {
    let whose = match done.whose {
        None => 0,
        Some(Holder::Page) => 1,
        Some(Holder::Bar) => 2,
        Some(Holder::Layer) => 3,
    };
    done.reply as i32 | whose << 8 | i32::from(done.is_dropped) << 16
}

/// Back. 1: something had a use for it, or asks whether to leave Bale.
#[unsafe(no_mangle)]
pub extern "C" fn bale_app_window_back() -> i32 {
    i32::from(super::back())
}

/// 1 while a key goes nowhere, because one page fades into another. Back still reaches a player that fades in.
#[unsafe(no_mangle)]
pub extern "C" fn bale_app_window_drops_key(is_back: i32) -> i32 {
    way(|way| way.drops_key(is_back != 0)).map_or(0, i32::from)
}

/// The host's element has the window's focus, or hasn't any more.
#[unsafe(no_mangle)]
pub extern "C" fn bale_app_window_focus(has_focus: i32) {
    guarded("the focus", || focus::element_changed(has_focus != 0));
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_app_window_size(width: f32, height: f32, scale: f32) -> i32 {
    export("a size", || {
        let size = size(width, height, scale).ok_or(E_INVALIDARG)?;
        screens::resize(size);
        overlays::guarded(|| {
            overlays::ask(LayerAsk::Window {
                width,
                height,
                scale,
            })
        });
        Ok(())
    })
}

/// What the system says of the app, and what became of what the host does about it, as [`coming_back`]'s `Event`. 0 when there
/// is no window: then nothing is done, and the system needn't wait.
///
/// # Safety
/// `json` points to `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_app_window_system(json: *const u8, length: usize) -> i32 {
    // SAFETY: the caller's promise.
    let event = unsafe { text(json, length) }.map(serde_json::from_str);
    let Some(Ok(event)) = event else {
        log::write("the system says something that the window doesn't know");
        return 0;
    };
    guarded("the system", || coming_back::hear(event)).map_or(0, i32::from)
}

/// 1 while another app is in front, or Bale is suspended. On any thread.
#[unsafe(no_mangle)]
pub extern "C" fn bale_app_window_is_away() -> i32 {
    i32::from(coming_back::is_away())
}

/// The network is another one. On any thread.
#[unsafe(no_mangle)]
pub extern "C" fn bale_app_window_network_changed() {
    guarded("the network", connection::network_changed);
}

/// 1: a film loads. 0: it is over. On any thread.
#[unsafe(no_mangle)]
pub extern "C" fn bale_app_window_film(is_there: i32) {
    guarded("a film", || connection::film(is_there != 0));
}

/// Reads the connection, or tests its speed as Settings does, for the debug server. The answer to a test comes when it is over: not
/// on the UI thread. 0: there was no test.
#[cfg(feature = "debug-probes")]
#[unsafe(no_mangle)]
pub extern "C" fn bale_app_window_test_connection(is_test: i32) -> i32 {
    guarded("the connection", || connection::debug(is_test != 0)).map_or(0, i32::from)
}

/// The colours of the viewer who is here, as ARGB: what the focus is drawn with, and what the gradient behind the pages is made of.
#[unsafe(no_mangle)]
pub extern "C" fn bale_app_window_colours(highlight: u32, backdrop: u32) {
    guarded("the colours", || {
        let handles = with(|window| {
            window.gradient.backdrop = Some(backdrop);
            let is_same = window.highlight.replace(highlight) == Some(highlight);
            if is_same {
                Vec::new()
            } else {
                window.stage.handles()
            }
        });
        for handle in handles.unwrap_or_default() {
            bale_ui_set_accent(handle, highlight);
        }
        ground::show();
    });
}

/// The player that was opened last is laid out, and fades in now.
///
/// # Safety
/// `visual` points to a live Composition `Visual`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_app_window_player(visual: *mut c_void) -> i32 {
    export("the player", || {
        // SAFETY: the caller's promise; borrowed for the call.
        let visual = unsafe { IInspectable::from_raw_borrowed(&visual) }.ok_or(E_POINTER)?;
        let visual = visual.cast::<Visual>().map_err(|error| error.code().0)?;
        fades::player_is_there(visual);
        Ok(())
    })
}

/// Opens again what couldn't be drawn at all.
#[unsafe(no_mangle)]
pub extern "C" fn bale_app_window_open_again() {
    guarded("opening again", screens::open_all_again);
}

/// What is on screen, as JSON, for the debug server; give the text back to `bale_ui_free`.
///
/// # Safety
/// `description` and `length` are writable.
#[cfg(feature = "debug-probes")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_app_window_describe(
    description: *mut *mut u8,
    length: *mut usize,
) -> i32 {
    // SAFETY: the caller's promise.
    unsafe { give(description, length, || with(|window| window.describe())) }
}

#[cfg(feature = "debug-probes")]
impl Window {
    fn describe(&self) -> serde_json::Value {
        let kind = |app: u64| way(|way| way.target(app).map(|target| target.kind().into_owned()));
        let shell = self.stage.shell();
        let page = self.stage.page();
        let screen = match (shell, page) {
            (Some(_), _) => Some("shell"),
            (None, Some(_)) => Some("page"),
            (None, None) => self.stage.has_player().then_some("player"),
        };
        serde_json::json!({
            "screen": screen,
            "shell": shell.map(|shell| serde_json::json!({ "app": shell.app, "handle": shell.handle })),
            "page": page.map(|page| serde_json::json!({
                "app": page.app,
                "handle": page.handle,
                "kind": kind(page.app).flatten(),
                "is_failed": run::is_failed(page.app),
            })),
            "depth": way(|way| way.depth()),
            "is_fading": way(|way| way.is_fading()),
            "focus": self.focus.holder(),
            "has_element": self.focus.has_element(),
            "gradient": self.gradient.is_drawn(),
        })
    }
}
