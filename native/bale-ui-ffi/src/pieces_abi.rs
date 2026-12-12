//! The pieces slot (ui::win::pieces): the shell's Library and For You menus drawn from pieces the host read off its
//! XAML, with its own handle and root visual beside the page's, the dialog's, the bar's and the profile menu's. One per
//! thread; a newer one ends the older (the host moves it between its menus). It takes no keys and sends no events.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use serde_json::Value;
use ui::log;
use ui::win::pieces::{self, Content, Piece, PiecesView};
use windows::UI::Composition::{Compositor, ContainerVisual};
use windows_core::{IInspectable, Interface};

use super::{E_HANDLE, E_INVALIDARG, E_POINTER, E_UNEXPECTED, OK, pixels, text, to_host_units};

/// Pieces handles carry this bit, so that one is never taken for a page's or a dialog's.
const PIECES_BIT: u64 = 1 << 59;

struct Open {
    handle: u64,
    root: ContainerVisual,
    container: ContainerVisual,
}

thread_local! {
    static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) };
    static OPENED: Cell<u64> = const { Cell::new(0) };
}

fn guard(what: &str, work: impl FnOnce() -> i32) -> i32 {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| {
        log::write(&format!("pieces {what} panicked"));
        let _ = catch_unwind(close);
        E_UNEXPECTED
    })
}

fn close() {
    pieces::uninstall();
    let open = OPEN.with_borrow_mut(Option::take);
    if let Some(open) = &open {
        let _ = open
            .container
            .Children()
            .and_then(|children| children.Remove(&open.root));
    }
    drop(open);
}

fn is_open(handle: u64) -> bool {
    OPEN.with_borrow(|open| open.as_ref().is_some_and(|o| o.handle == handle))
}

fn on_view(
    handle: u64,
    what: &str,
    work: impl FnOnce(&mut PiecesView) -> windows_core::Result<()>,
) -> i32 {
    if !is_open(handle) {
        return E_HANDLE;
    }
    if pieces::with(what, work).is_some() {
        OK
    } else {
        E_UNEXPECTED
    }
}

/// Opens an empty pieces slot (drawn once `bale_ui_pieces_set` says what it is) in `container`, at the top.
///
/// # Safety
/// As `bale_ui_open`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_pieces_open(
    compositor: *mut c_void,
    container: *mut c_void,
    width: f32,
    height: f32,
    scale: f32,
    assets: *const u8,
    assets_length: usize,
    handle: *mut u64,
) -> i32 {
    if compositor.is_null() || container.is_null() || assets.is_null() || handle.is_null() {
        return E_POINTER;
    }
    guard("open", || {
        // SAFETY: non-null and, as the caller promises, live through this call; only borrowed here.
        let (compositor, container) = unsafe {
            (
                IInspectable::from_raw_borrowed(&compositor),
                IInspectable::from_raw_borrowed(&container),
            )
        };
        // SAFETY: the caller's promise.
        let assets = unsafe { text(assets, assets_length) };
        let (Some(compositor), Some(container), Some(assets), Some(size)) =
            (compositor, container, assets, pixels(width, height, scale))
        else {
            return E_INVALIDARG;
        };
        close();
        let opened = (|| -> windows_core::Result<u64> {
            let compositor: Compositor = compositor.cast()?;
            let container: ContainerVisual = container.cast()?;
            let root = compositor.CreateContainerVisual()?;
            to_host_units(&root, scale)?;
            let id = PIECES_BIT | (OPENED.get() + 1);
            let view = PiecesView::new(
                &compositor,
                &root,
                size,
                scale,
                &Path::new(assets).join("Fonts"),
            )?;
            container.Children()?.InsertAtTop(&root)?;
            pieces::install(view);
            OPENED.set(id & !PIECES_BIT);
            OPEN.with_borrow_mut(|open| {
                *open = Some(Open {
                    handle: id,
                    root,
                    container,
                });
            });
            log::write(&format!("pieces opened: {size:?} at {scale}"));
            Ok(id)
        })();
        match opened {
            Ok(id) => {
                // SAFETY: checked non-null; writable as the caller promises.
                unsafe { handle.write(id) };
                OK
            }
            Err(error) => {
                log::write(&format!("no pieces: {error}"));
                close();
                error.code().0
            }
        }
    })
}

/// The pieces as they are now (UTF-8 JSON; see `parse_pieces`).
///
/// # Safety
/// `json` points to `json_length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_pieces_set(
    handle: u64,
    json: *const u8,
    json_length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let Some(json) = (unsafe { text(json, json_length) }) else {
        return E_POINTER;
    };
    let Some(content) = parse_pieces(json) else {
        return E_INVALIDARG;
    };
    guard("set", || {
        on_view(handle, "pieces set", |view| view.set(content))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_pieces_resize(handle: u64, width: f32, height: f32, scale: f32) -> i32 {
    guard("resize", || {
        let Some(size) = pixels(width, height, scale) else {
            return E_INVALIDARG;
        };
        let root = OPEN.with_borrow(|open| {
            open.as_ref()
                .filter(|o| o.handle == handle)
                .map(|o| o.root.clone())
        });
        let Some(root) = root else {
            return E_HANDLE;
        };
        if let Err(error) = to_host_units(&root, scale) {
            return error.code().0;
        }
        on_view(handle, "pieces resize", |view| view.resize(size, scale))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_pieces_close(handle: u64) -> i32 {
    guard("close", || {
        if is_open(handle) {
            close();
            log::write("pieces closed");
        }
        OK
    })
}

/// `{"pieces": [{"kind": "box", "rect", "radius", "fill", "fill_end"?, "stroke", "stroke_end"?, "line", "clip"?}, {"kind": "text", "text", "rect",
/// "size", "color", "weight", "right", "family", "spacing", "clip"?}, {"kind": "path", "data", "rect", "color", "clip"?}]}`, rects
/// `[x, y, w, h]` in epx, colours ARGB, in paint order.
fn parse_pieces(json: &str) -> Option<Content> {
    let value: Value = serde_json::from_str(json).ok()?;
    let num = |v: &Value, key: &str| v.get(key).and_then(Value::as_f64).map_or(0.0, |n| n as f32);
    let argb = |v: &Value, key: &str| {
        v.get(key)
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or(0)
    };
    let rect = |v: &Value, key: &str| -> Option<[f32; 4]> {
        let list: Vec<f32> = v
            .get(key)?
            .as_array()?
            .iter()
            .map(|n| n.as_f64().map(|n| n as f32))
            .collect::<Option<_>>()?;
        list.get(..4)?.try_into().ok()
    };
    let text = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).unwrap_or("").to_owned();
    let pieces = value
        .get("pieces")?
        .as_array()?
        .iter()
        .map(|p| {
            let clip = rect(p, "clip");
            Some(match p.get("kind")?.as_str()? {
                "box" => Piece::Box {
                    rect: rect(p, "rect")?,
                    radius: num(p, "radius"),
                    fill: argb(p, "fill"),
                    stroke: argb(p, "stroke"),
                    line: num(p, "line"),
                    fill_end: p
                        .get("fill_end")
                        .and_then(Value::as_u64)
                        .and_then(|n| u32::try_from(n).ok()),
                    stroke_end: p
                        .get("stroke_end")
                        .and_then(Value::as_u64)
                        .and_then(|n| u32::try_from(n).ok()),
                    clip,
                },
                "text" => Piece::Text {
                    text: text(p, "text"),
                    rect: rect(p, "rect")?,
                    size: num(p, "size"),
                    color: argb(p, "color"),
                    weight: p
                        .get("weight")
                        .and_then(Value::as_u64)
                        .and_then(|n| u16::try_from(n).ok())
                        .unwrap_or(400),
                    right: num(p, "right"),
                    family: text(p, "family"),
                    spacing: num(p, "spacing"),
                    clip,
                },
                "path" => Piece::Path {
                    data: text(p, "data"),
                    rect: rect(p, "rect")?,
                    color: argb(p, "color"),
                    clip,
                },
                _ => return None,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Content { pieces })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pieces() {
        let content = parse_pieces(
            r#"{"pieces": [{"kind": "box", "rect": [0, 0, 230, 120], "radius": 11, "fill": 4280000000, "fill_end": 4279000000, "stroke": 0, "line": 0},
                {"kind": "text", "text": "Movies", "rect": [20, 10, 80, 15], "size": 12, "color": 4294967295, "weight": 600,
                 "family": "", "spacing": 0, "clip": [0, 0, 230, 90]},
                {"kind": "path", "data": "M3,3 H11 V11 H3 Z", "rect": [8, 40, 9, 9], "color": 4294967295}]}"#,
        )
        .expect("pieces");
        assert_eq!(content.pieces.len(), 3);
        assert!(matches!(
            &content.pieces[1],
            Piece::Text {
                weight: 600,
                clip: Some(_),
                ..
            }
        ));
        assert!(matches!(&content.pieces[2], Piece::Path { clip: None, .. }));
        assert!(matches!(
            &content.pieces[0],
            Piece::Box {
                fill_end: Some(_),
                stroke_end: None,
                ..
            }
        ));
        assert!(parse_pieces(r#"{"pieces": [{"kind": "star"}]}"#).is_none());
    }
}
