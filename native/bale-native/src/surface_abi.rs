//! Independent passive overlays that can be displayed while the underlying page changes.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use serde_json::Value;
use ui::win::overlay::{Piece, Surface};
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

/// Replaces the surface contents. JSON points to a UTF-8 overlay snapshot or a standard error state.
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
                if let Some(pieces) = parse_snapshot(json) {
                    return view.set(scale, pieces);
                }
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

/// What the host's XAML shows, in drawing order, in epx from the host's top left: `{"pieces": [{"kind": "box", "rect": [x, y, w, h],
/// "radius", "fill": argb, "border": argb, "border_width"}, {"kind": "text", "rect", "text", "weight", "size", "line",
/// "color", "lines", "centered", "right", "system_font", "spacing"}]}`.
fn parse_snapshot(json: &str) -> Option<Vec<Piece>> {
    let value: Value = serde_json::from_str(json).ok()?;
    value
        .get("pieces")?
        .as_array()?
        .iter()
        .map(parse_piece)
        .collect()
}

fn parse_piece(piece: &Value) -> Option<Piece> {
    let number = |key| {
        piece
            .get(key)
            .and_then(Value::as_f64)
            .map_or(0.0, |n| n as f32)
    };
    let whole = |key| {
        piece
            .get(key)
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
    };
    let yes = |key| piece.get(key).and_then(Value::as_bool).unwrap_or(false);
    let words = |key| piece.get(key).and_then(Value::as_str).map(str::to_owned);
    let rect = parse_rect(piece.get("rect")?)?;
    Some(match piece.get("kind")?.as_str()? {
        "box" => Piece::Box {
            rect,
            radius: number("radius"),
            fill: whole("fill").unwrap_or(0),
            border: whole("border").unwrap_or(0),
            border_width: number("border_width"),
        },
        "text" => Piece::Text {
            rect,
            text: words("text").unwrap_or_default(),
            weight: u16::try_from(whole("weight").unwrap_or(400)).ok()?,
            size: number("size"),
            line: number("line"),
            color: whole("color").unwrap_or(0),
            lines: whole("lines").unwrap_or(1),
            centered: yes("centered"),
            right: yes("right"),
            system_font: words("system_font"),
            spacing: number("spacing"),
        },
        _ => return None,
    })
}

fn parse_rect(rect: &Value) -> Option<[f32; 4]> {
    let at = |i: usize| rect.get(i).and_then(Value::as_f64).map(|n| n as f32);
    Some([at(0)?, at(1)?, at(2)?, at(3)?])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_snapshot_reads_its_boxes_and_text() {
        let pieces = parse_snapshot(
            r#"{"pieces": [{"kind": "box", "rect": [1, 2, 3, 4], "radius": 28, "fill": 2852126720},
                {"kind": "text", "rect": [5, 6, 7, 8], "text": "Loading", "weight": 500, "size": 15.48, "line": 20}]}"#,
        )
        .expect("pieces");
        assert!(matches!(
            pieces[0],
            Piece::Box {
                rect: [1.0, 2.0, 3.0, 4.0],
                fill: 2_852_126_720,
                border: 0,
                ..
            }
        ));
        assert!(
            matches!(&pieces[1], Piece::Text { text, weight: 500, lines: 1, centered: false, .. } if text == "Loading")
        );
        assert!(
            parse_snapshot(r#"{"pieces": [{"kind": "circle", "rect": [0, 0, 1, 1]}]}"#).is_none()
        );
        // An error's model is no snapshot.
        assert!(parse_snapshot(r#"{"error": "It failed.", "retry": "Retry"}"#).is_none());
    }
}
