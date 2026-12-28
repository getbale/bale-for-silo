//! The player's error with its Retry, which is there even when the player's layer isn't.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use serde_json::Value;
use ui::win::overlay::Surface;
use windows::UI::Composition::{Compositor, ContainerVisual};
use windows_core::{IInspectable, Interface};

use super::{E_HANDLE, E_INVALIDARG, E_POINTER, E_UNEXPECTED, OK, pixels, text, to_host_units};

#[derive(Default)]
struct Surfaces {
    last: u64,
    open: HashMap<u64, (ContainerVisual, Surface)>,
}

thread_local! {
    static SURFACES: RefCell<Surfaces> = RefCell::default();
}

fn guarded(work: impl FnOnce() -> i32) -> i32 {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or(E_UNEXPECTED)
}

/// Opens a surface in an empty host-owned container. Both COM pointers stay live through the call.
/// The assets path points to UTF-8 data, and the handle is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_surface_open(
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
            let view = Surface::new(&compositor, &root, &Path::new(assets).join("Fonts"))?;
            Ok((root, view))
        })();
        match opened {
            Ok(surface) => SURFACES.with_borrow_mut(|state| {
                state.last += 1;
                state.open.insert(state.last, surface);
                // SAFETY: the caller provides a writable output.
                unsafe { handle.write(state.last) };
                OK
            }),
            Err(error) => error.code().0,
        }
    })
}

/// Replaces the surface contents. JSON points to an error state in UTF-8 (`parse_error`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_surface_set(
    handle: u64,
    scale: f32,
    json: *const u8,
    length: usize,
) -> i32 {
    guarded(|| {
        // SAFETY: the caller keeps the bytes live through this call.
        let Some(json) = (unsafe { text(json, length) }) else {
            return E_POINTER;
        };
        if !(0.1..=16.0).contains(&scale) {
            return E_INVALIDARG;
        }
        SURFACES.with_borrow_mut(|state| {
            let Some((root, view)) = state.open.get_mut(&handle) else {
                return E_HANDLE;
            };
            let result = to_host_units(root, scale).and_then(|()| {
                if let Some((window, message, retry, focused)) = parse_error(json, scale) {
                    return view.set_error(window, &message, &retry, focused);
                }
                Err(windows_core::Error::from_hresult(windows_core::HRESULT(
                    E_INVALIDARG,
                )))
            });
            result.map_or_else(|error| error.code().0, |()| OK)
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_surface_close(handle: u64) -> i32 {
    guarded(|| {
        let surface = SURFACES.with_borrow_mut(|state| state.open.remove(&handle));
        if let Some((root, _)) = surface {
            let _ = root.Children().and_then(|children| children.RemoveAll());
        }
        OK
    })
}

fn parse_error(json: &str, scale: f32) -> Option<((f32, f32), String, String, bool)> {
    let value: Value = serde_json::from_str(json).ok()?;
    let number = |key| value.get(key)?.as_f64().map(|n| n as f32);
    Some((
        pixels(number("width")?, number("height")?, scale)?,
        value.get("error")?.as_str()?.to_owned(),
        value.get("retry")?.as_str()?.to_owned(),
        value.get("focused")?.as_bool()?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_error_reads_its_size_in_pixels_and_its_words() {
        let error = r#"{"width": 960, "height": 540, "error": "It failed.", "retry": "Retry", "focused": true}"#;
        assert_eq!(
            parse_error(error, 2.0),
            Some((
                (1920.0, 1080.0),
                "It failed.".to_owned(),
                "Retry".to_owned(),
                true
            ))
        );
        assert_eq!(parse_error(r#"{"error": "It failed."}"#, 2.0), None);
    }
}
