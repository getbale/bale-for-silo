//! The host's side of the window.
//!
//! - `bale_app_window_open(compositor, container, width, height, scale, assets, assets_length, asks)`: once, before anything
//!   else. `asks(text, length)` gets `Ask`'s JSON on the UI thread, also inside a call to the DLL: the host does it at once,
//!   and may call back. What has an answer gets it with `bale_app_window_answer(json, length)` before `asks` returns.
//! - `bale_app_window_session(session)`: whose session is open from now on; null for none.
//! - `bale_app_window_tell(json, length)`: what happened, as `Event`. The first is `start`.
//! - `bale_app_window_key(key, original, is_down, is_repeat)`: a key while the host's element has the focus; [`key_code`].
//! - `bale_app_window_back()`: Back. 0: Bale is to close.
//! - `bale_app_window_drops_key(is_back)`: 1 while keys go nowhere, because one page fades into another.
//! - `bale_app_window_focus(has_focus)`, `_size(width, height, scale)`, `_power(is_on)`, `_foreground(is_on)` and
//!   `_colours(highlight, backdrop)`: what changed for everything that is drawn.
//! - `bale_app_window_player(visual)`: the player can be seen, in this visual of the host's, which is clear until then.
//! - `bale_app_window_open_again()`: Retry, where the host has to say that nothing could be drawn.

use std::ffi::c_void;
use std::sync::Arc;

use bale_app::host::Told;
use bale_app::navigation::Event;
use bale_app::overlays::host::Ask as LayerAsk;
use bale_app::window::host::Holder;
use bale_app::window::keys::Key;
use bale_core::abi_api::ApiSession;
use ui::log;
use ui::win::UiThread;
use windows::UI::Composition::{Compositor, ContainerVisual, Visual};
use windows_core::{IInspectable, Interface};

use super::keys::Done;
use super::stage::{Size, Stage};
use super::{
    Asks, WINDOW, Window, fades, focus, ground, guarded, happen, keys, screens, way, with,
};
#[cfg(feature = "debug-probes")]
use crate::abi::app_abi::give;
#[cfg(feature = "debug-probes")]
use crate::abi::app_abi::run;
use crate::abi::app_abi::{overlays, tell};
use crate::abi::{
    E_INVALIDARG, E_POINTER, E_UNEXPECTED, OK, bale_ui_resume, bale_ui_set_accent, bale_ui_suspend,
    pixels, text,
};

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
                session: None,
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

/// The session that the pages from now on read with, as `bale_core_api_open` gave it; null when no server is open.
///
/// # Safety
/// `session` is null or an open session.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_app_window_session(session: *const ApiSession) {
    let session = if session.is_null() {
        None
    } else {
        // SAFETY: the session is open, so this takes one more reference to it.
        Some(unsafe {
            Arc::increment_strong_count(session);
            Arc::from_raw(session)
        })
    };
    // The last one may end here, outside the borrow.
    let before = with(|window| std::mem::replace(&mut window.session, session));
    drop(before);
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

/// The app is being suspended, or it is back.
#[unsafe(no_mangle)]
pub extern "C" fn bale_app_window_power(is_on: i32) {
    let is_on = is_on != 0;
    guarded("power", || {
        for handle in with(|window| window.stage.handles()).unwrap_or_default() {
            if is_on {
                bale_ui_resume(handle);
            } else {
                bale_ui_suspend(handle);
            }
        }
        overlays::guarded(|| overlays::ask(LayerAsk::Power { is_on }));
    });
}

/// The app leaves the foreground, or it is there again.
#[unsafe(no_mangle)]
pub extern "C" fn bale_app_window_foreground(is_on: i32) {
    let is_on = is_on != 0;
    guarded("the foreground", || {
        if !is_on {
            fades::cut_short();
            happen(Event::LeftForeground);
        }
        with(|window| window.gradient.is_away = !is_on);
        ground::show();
        let shell = with(|window| window.stage.shell().map(|shell| shell.app)).flatten();
        if let Some(shell) = shell.filter(|_| is_on) {
            tell(shell, Told::Foreground);
        }
    });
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
