//! The shell profile menu's slot (ui::win::profilemenu): its own handle, root visual and view beside the page's, the
//! dialog's and the bar's. One menu per thread; a newer one ends the older. It takes no keys and sends no events:
//! focus stays on the host's own row buttons.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use serde_json::Value;
use ui::log;
use ui::win::profilemenu::{self, Content, Label, MenuView, Row};
use windows::UI::Composition::{Compositor, ContainerVisual};
use windows_core::{IInspectable, Interface};

use super::{E_HANDLE, E_INVALIDARG, E_POINTER, E_UNEXPECTED, OK, pixels, text, to_host_units};

/// Menu handles carry this bit, so that one is never taken for a page's or a dialog's.
const MENU_BIT: u64 = 1 << 60;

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
        log::write(&format!("menu {what} panicked"));
        let _ = catch_unwind(close);
        E_UNEXPECTED
    })
}

fn close() {
    profilemenu::uninstall();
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
    work: impl FnOnce(&mut MenuView) -> windows_core::Result<()>,
) -> i32 {
    if !is_open(handle) {
        return E_HANDLE;
    }
    if profilemenu::with(what, work).is_some() {
        OK
    } else {
        E_UNEXPECTED
    }
}

/// Opens an empty menu (drawn once `bale_ui_menu_set` says what it is) in `container`, at the top.
///
/// # Safety
/// As `bale_ui_open`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_menu_open(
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
            let id = MENU_BIT | (OPENED.get() + 1);
            let view = MenuView::new(
                &compositor,
                &root,
                size,
                scale,
                &Path::new(assets).join("Fonts"),
            )?;
            container.Children()?.InsertAtTop(&root)?;
            profilemenu::install(view);
            OPENED.set(id & !MENU_BIT);
            OPEN.with_borrow_mut(|open| {
                *open = Some(Open {
                    handle: id,
                    root,
                    container,
                });
            });
            log::write(&format!("menu opened: {size:?} at {scale}"));
            Ok(id)
        })();
        match opened {
            Ok(id) => {
                // SAFETY: checked non-null; writable as the caller promises.
                unsafe { handle.write(id) };
                OK
            }
            Err(error) => {
                log::write(&format!("no menu: {error}"));
                close();
                error.code().0
            }
        }
    })
}

/// The menu as it is now (UTF-8 JSON; see `parse_menu`).
///
/// # Safety
/// `json` points to `json_length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_menu_set(handle: u64, json: *const u8, json_length: usize) -> i32 {
    // SAFETY: the caller's promise.
    let Some(json) = (unsafe { text(json, json_length) }) else {
        return E_POINTER;
    };
    let Some(content) = parse_menu(json) else {
        return E_INVALIDARG;
    };
    guard("set", || {
        on_view(handle, "menu set", |view| view.set(content))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_menu_resize(handle: u64, width: f32, height: f32, scale: f32) -> i32 {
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
        on_view(handle, "menu resize", |view| view.resize(size, scale))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_menu_close(handle: u64) -> i32 {
    guard("close", || {
        if is_open(handle) {
            close();
            log::write("menu closed");
        }
        OK
    })
}

/// `{"surface": [x, y, w, h], "radius", "color", "name": label, "server": label, "rows": [{"icon", "icon_rect":
/// [x, y, side, side], "icon_color", "pill_rect": [x, y, w, h], "pill_radius", "pill", "focused", "label": label}]}`
/// with `label` = `{"text", "rect": [x, y, w, line], "size", "color", "semibold", "right"}`, in epx and ARGB.
fn parse_menu(json: &str) -> Option<Content> {
    let value: Value = serde_json::from_str(json).ok()?;
    let num = |v: &Value, key: &str| v.get(key).and_then(Value::as_f64).map_or(0.0, |n| n as f32);
    let argb = |v: &Value, key: &str| {
        v.get(key)
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or(0)
    };
    let four = |v: &Value, key: &str| -> [f32; 4] {
        let list: Vec<f32> = v
            .get(key)
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_f64)
                    .map(|n| n as f32)
                    .collect()
            })
            .unwrap_or_default();
        std::array::from_fn(|i| list.get(i).copied().unwrap_or(0.0))
    };
    let text = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).unwrap_or("").to_owned();
    let label = |v: Option<&Value>| -> Label {
        v.map(|v| Label {
            text: text(v, "text"),
            rect: four(v, "rect"),
            size: num(v, "size"),
            color: argb(v, "color"),
            semibold: v.get("semibold").and_then(Value::as_bool).unwrap_or(false),
            right: num(v, "right"),
        })
        .unwrap_or_default()
    };
    let rows = value
        .get("rows")?
        .as_array()?
        .iter()
        .map(|r| Row {
            icon: text(r, "icon"),
            icon_rect: four(r, "icon_rect"),
            icon_color: argb(r, "icon_color"),
            pill_rect: four(r, "pill_rect"),
            pill_radius: num(r, "pill_radius"),
            pill: argb(r, "pill"),
            label: label(r.get("label")),
            focused: r.get("focused").and_then(Value::as_bool).unwrap_or(false),
        })
        .collect();
    Some(Content {
        surface: four(&value, "surface"),
        radius: num(&value, "radius"),
        color: argb(&value, "color"),
        name: label(value.get("name")),
        server: label(value.get("server")),
        rows,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_menu() {
        let menu = parse_menu(
            r#"{"surface": [0, 0, 200, 180], "radius": 12, "color": 4280000000,
                "name": {"text": "Bale Test", "rect": [40, 10, 60, 14], "size": 12, "color": 4294967295, "semibold": true},
                "rows": [{"icon": "history", "icon_rect": [16, 50, 14, 14], "icon_color": 4278190080,
                          "pill_rect": [8, 44, 184, 26], "pill_radius": 13, "pill": 4294967295, "focused": true,
                          "label": {"text": "History", "rect": [36, 50, 40, 14], "size": 12, "color": 4278190080}}]}"#,
        )
        .expect("menu");
        assert_eq!(menu.rows.len(), 1);
        assert!(menu.rows[0].focused && menu.name.semibold);
        assert_eq!(menu.rows[0].pill_rect[2], 184.0);
        assert!(menu.server.text.is_empty());
        assert!(parse_menu(r#"{"surface": []}"#).is_none());
    }
}
