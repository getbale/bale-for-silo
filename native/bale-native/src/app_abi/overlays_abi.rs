//! The host's side of the layer over every page (`overlays.rs`).
//!
//! - `bale_app_overlays_open(compositor, container, assets, assets_length, tells)`: once, before the first page.
//!   `tells(text, length)` gets `Tell`'s JSON on the UI thread, also inside a call to the DLL: the host does it at once, and
//!   may call `bale_app_overlays_ask` in turn.
//! - `bale_app_overlays_ask(json, length)`: `json` is `Ask`. The answer is a number, below 0 for a question that isn't
//!   understood.
//! - `bale_app_overlays_key(key, is_down, is_repeat)`: a `VirtualKey` while the layer has the focus. 1: it took the key.

use std::ffi::c_void;
use std::path::Path;

use bale_app::overlays::host::Ask;
use ui::input::Press;
use ui::log;
use windows::UI::Composition::{Compositor, ContainerVisual};
use windows_core::{IInspectable, Interface};

use super::super::{E_INVALIDARG, E_POINTER, E_UNEXPECTED, OK, text};
#[cfg(feature = "debug-probes")]
use super::give;
use super::overlays::{self, Tells};

/// Gives the layer over every page its place: a container over the whole window that nothing else draws in.
///
/// # Safety
/// As `bale_ui_open`; `tells` stays callable while the app runs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_app_overlays_open(
    compositor: *mut c_void,
    container: *mut c_void,
    assets: *const u8,
    assets_length: usize,
    tells: Option<Tells>,
) -> i32 {
    let Some(tells) = tells else {
        return E_POINTER;
    };
    overlays::guarded(|| {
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
            return E_POINTER;
        };
        let place = compositor
            .cast::<Compositor>()
            .and_then(|compositor| Ok((compositor, container.cast::<ContainerVisual>()?)));
        match place {
            Ok((compositor, container)) => {
                let fonts = Path::new(assets).join("Fonts");
                match overlays::open(compositor, container, fonts, tells) {
                    Ok(()) => OK,
                    Err(error) => error.code().0,
                }
            }
            Err(error) => error.code().0,
        }
    })
    .unwrap_or(E_UNEXPECTED)
}

/// Asks the layer something, or tells it.
///
/// # Safety
/// `json` points to `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_app_overlays_ask(json: *const u8, length: usize) -> i64 {
    // SAFETY: the caller's promise.
    let ask = unsafe { text(json, length) }.map(serde_json::from_str::<Ask>);
    let Some(Ok(ask)) = ask else {
        log::write("the host asked the layer something it doesn't know");
        return E_INVALIDARG.into();
    };
    overlays::guarded(|| overlays::ask(ask)).unwrap_or(E_UNEXPECTED.into())
}

/// A key as XAML reports it, while the layer has the focus. 1 when it is the layer's, else 0.
#[unsafe(no_mangle)]
pub extern "C" fn bale_app_overlays_key(key: i32, is_down: i32, is_repeat: i32) -> i32 {
    let press = Press {
        key,
        is_down: is_down != 0,
        is_repeat: is_repeat != 0,
    };
    overlays::guarded(|| overlays::key(press)).map_or(0, i32::from)
}

/// What the layer shows, for the debug server; give the text back to `bale_ui_free`.
///
/// # Safety
/// `description` and `length` are writable.
#[cfg(feature = "debug-probes")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_app_overlays_describe(
    description: *mut *mut u8,
    length: *mut usize,
) -> i32 {
    // SAFETY: the caller's promise.
    unsafe { give(description, length, || Some(overlays::describe())) }
}
