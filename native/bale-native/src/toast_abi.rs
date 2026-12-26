//! The toast (ui-components.md B.3 item 6): one card over the window, drawn and timed by `ui::win::toast`. The host
//! opens it once in its own container, then shows each message; a new one replaces the one showing.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use ui::win::toast::ToastView;
use windows::UI::Composition::{Compositor, ContainerVisual};
use windows_core::{IInspectable, Interface};

use super::{E_HANDLE, E_INVALIDARG, E_POINTER, E_UNEXPECTED, OK, text, to_host_units};
use crate::toast_json::parse_toast;

#[derive(Default)]
struct Toasts {
    last: u64,
    open: HashMap<u64, (ContainerVisual, ToastView)>,
}

thread_local! {
    static TOASTS: RefCell<Toasts> = RefCell::default();
}

fn guarded(work: impl FnOnce() -> i32) -> i32 {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or(E_UNEXPECTED)
}

/// Opens the toast in an empty host-owned container. Both COM pointers stay live through the call; the assets path
/// points to UTF-8 data and the handle is writable.
///
/// # Safety
/// As above.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_toast_open(
    compositor: *mut c_void,
    root: *mut c_void,
    assets: *const u8,
    assets_length: usize,
    handle: *mut u64,
) -> i32 {
    if compositor.is_null() || root.is_null() || handle.is_null() {
        return E_POINTER;
    }
    guarded(|| {
        // SAFETY: the caller keeps the pointers live through this call.
        let (Some(compositor), Some(root), Some(assets)) = (unsafe {
            (
                IInspectable::from_raw_borrowed(&compositor),
                IInspectable::from_raw_borrowed(&root),
                text(assets, assets_length),
            )
        }) else {
            return E_POINTER;
        };
        let opened = (|| -> windows_core::Result<_> {
            let compositor: Compositor = compositor.cast()?;
            let root: ContainerVisual = root.cast()?;
            let view = ToastView::new(&compositor, &root, &Path::new(assets).join("Fonts"))?;
            Ok((root, view))
        })();
        match opened {
            Ok(toast) => TOASTS.with_borrow_mut(|state| {
                state.last += 1;
                state.open.insert(state.last, toast);
                // SAFETY: the caller provides a writable output.
                unsafe { handle.write(state.last) };
                OK
            }),
            Err(error) => error.code().0,
        }
    })
}

/// Shows a toast (the JSON of `toast_json.rs`) at `scale` pixels per epx and writes its `[x, y, width, height]` in the
/// host's epx to `rect`.
///
/// # Safety
/// `json` points to `length` bytes of UTF-8; `rect` points to 4 writable floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_toast_show(
    handle: u64,
    scale: f32,
    json: *const u8,
    length: usize,
    rect: *mut f32,
) -> i32 {
    if rect.is_null() {
        return E_POINTER;
    }
    guarded(|| {
        // SAFETY: the caller keeps the bytes live through this call.
        let Some(json) = (unsafe { text(json, length) }) else {
            return E_POINTER;
        };
        if !(0.1..=16.0).contains(&scale) {
            return E_INVALIDARG;
        }
        let Some(content) = parse_toast(json) else {
            return E_INVALIDARG;
        };
        TOASTS.with_borrow_mut(|state| {
            let Some((root, view)) = state.open.get_mut(&handle) else {
                return E_HANDLE;
            };
            match to_host_units(root, scale).and_then(|()| view.show(scale, &content)) {
                Ok(place) => {
                    // SAFETY: checked non-null; 4 writable floats as the caller promises.
                    unsafe { std::ptr::copy_nonoverlapping(place.rect.as_ptr(), rect, 4) };
                    OK
                }
                Err(error) => error.code().0,
            }
        })
    })
}

/// Takes the card away at once and frees its surfaces (after its time, or when the host leaves).
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_toast_clear(handle: u64) -> i32 {
    guarded(|| {
        TOASTS.with_borrow_mut(|state| match state.open.get_mut(&handle) {
            Some((_, view)) => view.clear().map_or_else(|error| error.code().0, |()| OK),
            None => E_HANDLE,
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_toast_close(handle: u64) -> i32 {
    guarded(|| {
        let toast = TOASTS.with_borrow_mut(|state| state.open.remove(&handle));
        if let Some((root, mut view)) = toast {
            let _ = view.clear();
            let _ = root.Children().and_then(|children| children.RemoveAll());
        }
        OK
    })
}
