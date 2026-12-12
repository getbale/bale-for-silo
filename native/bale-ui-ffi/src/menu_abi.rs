//! The shell profile menu's slot (ui::win::profilemenu): its own handle, root visual and view beside the page's, the
//! dialog's and the bar's. One menu per thread; a newer one ends the older. It takes no keys and sends no events:
//! focus stays on the host's own row buttons.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use serde_json::Value;
use ui::icon::Icon;
use ui::log;
use ui::profile_menu::{Row, Style};
use ui::win::profilemenu::{self, Content, MenuView};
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

/// `{"style": {tokens and colours, see `Style`; "shadow": [color, opacity, blur, y]}, "name", "server", "initial",
/// "picture", "rows": [{"label", "icon", "destructive"}], "focus": row | null}`, in epx and ARGB.
fn parse_menu(json: &str) -> Option<Content> {
    let value: Value = serde_json::from_str(json).ok()?;
    let num = |v: &Value, key: &str| v.get(key).and_then(Value::as_f64).map_or(0.0, |n| n as f32);
    let argb = |v: &Value, key: &str| {
        v.get(key)
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or(0)
    };
    let text = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).unwrap_or("").to_owned();
    let st = value.get("style")?;
    let shadow = st.get("shadow").and_then(Value::as_array);
    let at = |i: usize| {
        shadow
            .and_then(|a| a.get(i))
            .and_then(Value::as_f64)
            .unwrap_or(0.0)
    };
    let style = Style {
        width: num(st, "width"),
        padding: num(st, "padding"),
        radius: num(st, "radius"),
        surface: argb(st, "surface"),
        header_height: num(st, "header_height"),
        header_side: num(st, "header_side"),
        header_bottom: num(st, "header_bottom"),
        avatar: num(st, "avatar"),
        avatar_fill: argb(st, "avatar_fill"),
        initial_color: argb(st, "initial_color"),
        gap: num(st, "gap"),
        row_height: num(st, "row_height"),
        row_radius: num(st, "row_radius"),
        row_side: num(st, "row_side"),
        icon: num(st, "icon"),
        body_size: num(st, "body_size"),
        body_line: num(st, "body_line"),
        caption_size: num(st, "caption_size"),
        caption_line: num(st, "caption_line"),
        label_line: num(st, "label_line"),
        label_bottom: num(st, "label_bottom"),
        name_color: argb(st, "name_color"),
        caption_color: argb(st, "caption_color"),
        text: argb(st, "text"),
        focused_text: argb(st, "focused_text"),
        destructive: argb(st, "destructive"),
        destructive_focused: argb(st, "destructive_focused"),
        pill: argb(st, "pill"),
        shadow: (at(0) as u32, at(1) as f32, at(2) as f32, at(3) as f32),
    };
    let rows = value
        .get("rows")?
        .as_array()?
        .iter()
        .map(|r| {
            Some(Row {
                label: text(r, "label"),
                icon: match r.get("icon")?.as_str()? {
                    "history" => Icon::History,
                    "inbox" => Icon::Inbox,
                    "settings" => Icon::Settings,
                    "users" => Icon::Users,
                    "user-plus" => Icon::UserPlus,
                    "arrow-left-right" => Icon::ArrowLeftRight,
                    "log-out" => Icon::LogOut,
                    _ => return None,
                },
                destructive: r
                    .get("destructive")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Content {
        style,
        name: text(&value, "name"),
        server: text(&value, "server"),
        initial: text(&value, "initial"),
        picture: text(&value, "picture"),
        focus: value
            .get("focus")
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok()),
        rows,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_menu() {
        let menu = parse_menu(
            r#"{"style": {"width": 140, "row_height": 20, "pill": 4294967295, "shadow": [4278190080, 0.5, 16, 4]},
                "name": "Bale Test", "server": "demo", "initial": "B", "focus": 1,
                "rows": [{"label": "History", "icon": "history"}, {"label": "Sign out", "icon": "log-out", "destructive": true}]}"#,
        )
        .expect("menu");
        assert_eq!(menu.rows.len(), 2);
        assert!(menu.rows[1].destructive && menu.focus == Some(1));
        assert_eq!(menu.style.shadow.1, 0.5);
        assert!(parse_menu(r#"{"style": {}, "rows": [{"label": "x", "icon": "star"}]}"#).is_none());
        assert!(parse_menu(r#"{"rows": []}"#).is_none());
    }
}
