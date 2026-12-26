//! The pieces slot (ui::win::pieces): the shell's Library and For You menus drawn from the host's model (rust-shell
//! step 3), with its own handle and root visual beside the page's, the dialog's, the bar's and the profile menu's. One per
//! thread; a newer one ends the older (the host moves it between its menus). It takes no keys and sends no events.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use serde_json::Value;
use ui::cascade::{ForYouKind, ForYouRow, Library, Menu, Metrics, Model, Section, SectionKind};
use ui::log;
use ui::win::pieces::{self, Content, PiecesView};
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

/// The menu as it is now (UTF-8 JSON; see `parse_model`).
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
    let Some(content) = parse_model(json) else {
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

/// `{"open", "animate", "left", "top", "center_x", "focus": [column, row] | null, "metrics": {"row_line", "header_line",
/// "trailing_width"}, "menu": "library" | "for-you" | "none", "header", "libraries": [{"name", "glyph", "trailing"}],
/// "anchor", "current", "section_header", "sections": [{"title", "kind"}], "rows": [{"title", "kind"}]}`, in epx.
fn parse_model(json: &str) -> Option<Content> {
    let value: Value = serde_json::from_str(json).ok()?;
    let num = |v: &Value, key: &str| v.get(key).and_then(Value::as_f64).map_or(0.0, |n| n as f32);
    let index = |v: &Value, key: &str| {
        v.get(key)
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(0)
    };
    let text = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).unwrap_or("").to_owned();
    let list = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let metrics = value
        .get("metrics")
        .map_or_else(Metrics::default, |m| Metrics {
            row_line: num(m, "row_line"),
            header_line: num(m, "header_line"),
            trailing_width: num(m, "trailing_width"),
        });
    let focus = value.get("focus").and_then(Value::as_array).and_then(|f| {
        Some((
            usize::try_from(f.first()?.as_u64()?).ok()?,
            usize::try_from(f.get(1)?.as_u64()?).ok()?,
        ))
    });
    let menu = match value.get("menu").and_then(Value::as_str)? {
        "none" => Menu::None,
        "library" => Menu::Library {
            header: text(&value, "header"),
            libraries: list("libraries")
                .iter()
                .map(|l| Library {
                    name: text(l, "name"),
                    glyph: text(l, "glyph"),
                    trailing: text(l, "trailing"),
                })
                .collect(),
            anchor: index(&value, "anchor"),
            current: index(&value, "current"),
            section_header: text(&value, "section_header"),
            sections: list("sections")
                .iter()
                .map(|s| {
                    Some(Section {
                        title: text(s, "title"),
                        kind: match s.get("kind")?.as_str()? {
                            "recommended" => SectionKind::Recommended,
                            "browse" => SectionKind::Browse,
                            "collections" => SectionKind::Collections,
                            _ => return None,
                        },
                    })
                })
                .collect::<Option<_>>()?,
        },
        "for-you" => Menu::ForYou {
            header: text(&value, "header"),
            rows: list("rows")
                .iter()
                .map(|r| {
                    Some(ForYouRow {
                        title: text(r, "title"),
                        kind: match r.get("kind")?.as_str()? {
                            "watchlist" => ForYouKind::Watchlist,
                            "favorites" => ForYouKind::Favorites,
                            "recommendations" => ForYouKind::Recommendations,
                            _ => return None,
                        },
                    })
                })
                .collect::<Option<_>>()?,
        },
        _ => return None,
    };
    Some(Content {
        model: Model {
            menu,
            left: num(&value, "left"),
            top: num(&value, "top"),
            center_x: num(&value, "center_x"),
            focus,
            metrics,
        },
        open: value.get("open").and_then(Value::as_bool).unwrap_or(false),
        animate: value
            .get("animate")
            .and_then(Value::as_bool)
            .unwrap_or(true),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_library_model() {
        let content = parse_model(
            r#"{"open": true, "animate": true, "left": 300, "top": 66, "center_x": 115, "focus": [1, 0],
                "metrics": {"row_line": 15, "header_line": 9, "trailing_width": 10},
                "menu": "library", "header": "MOVIE LIBRARIES", "anchor": 1, "current": 0,
                "libraries": [{"name": "Movies", "glyph": "a", "trailing": "b"}, {"name": "Kids", "glyph": "a", "trailing": "c"}],
                "section_header": "KIDS", "sections": [{"title": "Recommended", "kind": "recommended"}, {"title": "Browse", "kind": "browse"}]}"#,
        )
        .expect("model");
        assert!(content.open);
        assert_eq!(content.model.focus, Some((1, 0)));
        assert!(
            matches!(&content.model.menu, Menu::Library { libraries, sections, anchor: 1, .. } if libraries.len() == 2 && sections.len() == 2)
        );
    }

    #[test]
    fn parses_for_you_and_refuses_unknown_kinds() {
        let content = parse_model(
            r#"{"open": false, "menu": "for-you", "header": "FOR YOU", "focus": null,
                "rows": [{"title": "Watchlist", "kind": "watchlist"}]}"#,
        )
        .expect("model");
        assert!(!content.open && content.model.focus.is_none());
        assert!(
            parse_model(r#"{"menu": "for-you", "rows": [{"title": "x", "kind": "star"}]}"#)
                .is_none()
        );
        assert!(parse_model(r#"{"menu": "star"}"#).is_none());
    }
}
