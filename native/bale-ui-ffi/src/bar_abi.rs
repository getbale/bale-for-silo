//! The shell top bar's slot (ui::win::topbar): its own handle, root visual and view beside the page's and the
//! dialog's, so that the bar draws over a Rust page as over a XAML one. One bar per thread; a newer one ends the older.
//! It takes no keys and sends no events: focus stays on the host's own tab buttons.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use serde_json::Value;
use ui::log;
use ui::win::topbar::{self, Avatar, BarView, Content, Style, Tab, TabState, Wordmark};
use windows::UI::Composition::{Compositor, ContainerVisual};
use windows_core::{IInspectable, Interface};

use super::{
    E_HANDLE, E_INVALIDARG, E_POINTER, E_UNEXPECTED, OK, S_FALSE, pixels, text, to_host_units,
};

/// Bar handles carry this bit, so that one is never taken for a page's or a dialog's.
const BAR_BIT: u64 = 1 << 61;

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
        log::write(&format!("bar {what} panicked"));
        let _ = catch_unwind(close);
        E_UNEXPECTED
    })
}

fn close() {
    topbar::uninstall();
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
    work: impl FnOnce(&mut BarView) -> windows_core::Result<()>,
) -> i32 {
    if !is_open(handle) {
        return E_HANDLE;
    }
    if topbar::with(what, work).is_some() {
        OK
    } else {
        E_UNEXPECTED
    }
}

/// Opens an empty bar (drawn once `bale_ui_bar_set` says what it is) in `container`, at the top.
///
/// # Safety
/// As `bale_ui_open`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_bar_open(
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
            let id = BAR_BIT | (OPENED.get() + 1);
            let view = BarView::new(
                &compositor,
                &root,
                size,
                scale,
                &Path::new(assets).join("Fonts"),
            )?;
            container.Children()?.InsertAtTop(&root)?;
            topbar::install(view);
            OPENED.set(id & !BAR_BIT);
            OPEN.with_borrow_mut(|open| {
                *open = Some(Open {
                    handle: id,
                    root,
                    container,
                });
            });
            log::write(&format!("bar opened: {size:?} at {scale}"));
            Ok(id)
        })();
        match opened {
            Ok(id) => {
                // SAFETY: checked non-null; writable as the caller promises.
                unsafe { handle.write(id) };
                OK
            }
            Err(error) => {
                log::write(&format!("no bar: {error}"));
                close();
                error.code().0
            }
        }
    })
}

/// The bar as it is now (UTF-8 JSON; see `parse_bar`). Only the tabs' states changed: it animates.
///
/// # Safety
/// `json` points to `json_length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_bar_set(handle: u64, json: *const u8, json_length: usize) -> i32 {
    // SAFETY: the caller's promise.
    let Some(json) = (unsafe { text(json, json_length) }) else {
        return E_POINTER;
    };
    let Some(content) = parse_bar(json) else {
        return E_INVALIDARG;
    };
    guard("set", || {
        on_view(handle, "bar set", |view| view.set(content))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_bar_resize(handle: u64, width: f32, height: f32, scale: f32) -> i32 {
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
        on_view(handle, "bar resize", |view| view.resize(size, scale))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_bar_close(handle: u64) -> i32 {
    guard("close", || {
        if is_open(handle) {
            close();
            log::write("bar closed");
        }
        OK
    })
}

/// Tab `index`'s centre in the bar's slot, in epx, with every tab at its state's width: where the host hangs its menu.
///
/// # Safety
/// `center` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_bar_tab_center(handle: u64, index: u32, center: *mut f32) -> i32 {
    if center.is_null() {
        return E_POINTER;
    }
    guard("tab center", || {
        if !is_open(handle) {
            return E_HANDLE;
        }
        match topbar::with("bar tab center", |view| Ok(view.tab_center(index as usize))) {
            Some(Some(x)) => {
                // SAFETY: checked non-null; writable as the caller promises.
                unsafe { center.write(x) };
                OK
            }
            Some(None) => E_INVALIDARG,
            None => E_UNEXPECTED,
        }
    })
}

/// Where a toast goes in this bar, in the bar's slot epx (ui-components B.3 item 6): `room` gets the rightmost
/// control's `[x, y, width, height]` (the avatar) and then the leftmost x the toast may reach (the tab group's right
/// edge at its widest). S_FALSE, nothing written, before the avatar has a place.
///
/// # Safety
/// `room` points to 5 writable floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_bar_toast_room(handle: u64, room: *mut f32) -> i32 {
    if room.is_null() {
        return E_POINTER;
    }
    guard("toast room", || {
        if !is_open(handle) {
            return E_HANDLE;
        }
        match topbar::with("bar toast room", |view| Ok(view.toast_room())) {
            Some(Some((control, limit))) => {
                let values = [control[0], control[1], control[2], control[3], limit];
                // SAFETY: checked non-null; 5 writable floats as the caller promises.
                unsafe { std::ptr::copy_nonoverlapping(values.as_ptr(), room, values.len()) };
                OK
            }
            Some(None) => S_FALSE,
            None => E_UNEXPECTED,
        }
    })
}

/// `"avatar": {"rect", "initial", "size", "initial_color", "fill", "ring", "ring_focused", "focused", "picture"}` beside
/// the rest:
/// `{"wordmark": {"rect", "text", "size", "line", "spacing", "color"}, "style": {"center", "top", "height", "gap",
/// "icon", "icon_inset", "label_left", "label_top", "label_line", "label_size", "label_color", "pill_color",
/// "cursor_color", "cursor_width", "mark_color", "mark_height", "fade_ms", "move_ms"}, "shade": [color, opacity, blur,
/// y], "wordmark_shade": the same, "tabs": [{"icon", "title", "widths": [collapsed, expanded], "marks": [[x, y, w], [x, y, w]], "current",
/// "expanded", "cursor", "pill", "ink"}]}`, in epx and ARGB.
fn parse_bar(json: &str) -> Option<Content> {
    let value: Value = serde_json::from_str(json).ok()?;
    let num = |v: &Value, key: &str| v.get(key).and_then(Value::as_f64).map_or(0.0, |n| n as f32);
    let argb = |v: &Value, key: &str| {
        v.get(key)
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or(0)
    };
    let floats = |v: Option<&Value>| -> Option<Vec<f32>> {
        v?.as_array()?
            .iter()
            .map(|n| n.as_f64().map(|n| n as f32))
            .collect()
    };
    let w = value.get("wordmark")?;
    let rect = floats(w.get("rect"))?;
    let wordmark = Wordmark {
        rect: rect.get(..4)?.try_into().ok()?,
        text: w
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        size: num(w, "size"),
        line: num(w, "line"),
        spacing: num(w, "spacing"),
        color: argb(w, "color"),
    };
    let s = value.get("style")?;
    let style = Style {
        center: num(s, "center"),
        top: num(s, "top"),
        height: num(s, "height"),
        gap: num(s, "gap"),
        icon: num(s, "icon"),
        icon_inset: num(s, "icon_inset"),
        label_left: num(s, "label_left"),
        label_top: num(s, "label_top"),
        label_line: num(s, "label_line"),
        label_size: num(s, "label_size"),
        label_color: argb(s, "label_color"),
        pill_color: argb(s, "pill_color"),
        cursor_color: argb(s, "cursor_color"),
        cursor_width: num(s, "cursor_width"),
        mark_color: argb(s, "mark_color"),
        mark_height: num(s, "mark_height"),
        fade_ms: num(s, "fade_ms"),
        move_ms: num(s, "move_ms"),
    };
    let four = |key: &str| -> [f32; 4] {
        let v = floats(value.get(key)).unwrap_or_default();
        std::array::from_fn(|i| v.get(i).copied().unwrap_or(0.0))
    };
    let tabs = value
        .get("tabs")?
        .as_array()?
        .iter()
        .map(|t| {
            let widths = floats(t.get("widths"))?;
            let marks = t.get("marks")?.as_array()?;
            let mark =
                |i: usize| -> Option<[f32; 3]> { floats(marks.get(i))?.get(..3)?.try_into().ok() };
            let expanded = t.get("expanded").and_then(Value::as_bool).unwrap_or(false);
            Some(Tab {
                icon: t
                    .get("icon")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                title: t
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                widths: widths.get(..2)?.try_into().ok()?,
                marks: [mark(0)?, mark(1)?],
                state: TabState {
                    current: t.get("current").and_then(Value::as_bool).unwrap_or(false),
                    expanded,
                    // Without "cursor", an expanded tab has its outline (as before TB-8's menu rule).
                    cursor: t.get("cursor").and_then(Value::as_bool).unwrap_or(expanded),
                    pill: num(t, "pill"),
                    ink: num(t, "ink"),
                },
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let avatar = value.get("avatar").map_or_else(Avatar::default, |a| {
        let rect = floats(a.get("rect")).unwrap_or_default();
        Avatar {
            rect: std::array::from_fn(|i| rect.get(i).copied().unwrap_or(0.0)),
            initial: a
                .get("initial")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
            size: num(a, "size"),
            initial_color: argb(a, "initial_color"),
            fill: argb(a, "fill"),
            ring: argb(a, "ring"),
            ring_focused: argb(a, "ring_focused"),
            focused: a.get("focused").and_then(Value::as_bool).unwrap_or(false),
            picture: a
                .get("picture")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
        }
    });
    Some(Content {
        avatar,
        wordmark,
        style,
        tabs,
        shade: four("shade"),
        wordmark_shade: four("wordmark_shade"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_bar() {
        let bar = parse_bar(
            r#"{"wordmark": {"rect": [54, 20, 40, 14], "text": "BALE", "size": 12, "line": 14, "spacing": 4, "color": 4294967295},
                "style": {"center": 480, "top": 20, "height": 28, "gap": 6, "fade_ms": 150, "move_ms": 120},
                "shade": [0, 0.5, 6, 1],
                "tabs": [{"icon": "house", "title": "Home", "widths": [28, 70], "marks": [[10, 24, 8], [32, 24, 30]],
                          "current": true, "expanded": false, "pill": 0.5, "ink": 1}]}"#,
        )
        .expect("bar");
        assert_eq!(bar.tabs.len(), 1);
        assert_eq!(bar.tabs[0].widths, [28.0, 70.0]);
        assert!(bar.tabs[0].state.current);
        assert_eq!(bar.style.fade_ms, 150.0);
        assert_eq!(bar.shade[2], 6.0);
        assert!(parse_bar(r#"{"style": {}, "tabs": []}"#).is_none());
    }

    #[test]
    fn an_expanded_tab_has_its_outline_unless_the_host_says_not() {
        let tab = |state: &str| {
            let json = format!(
                r#"{{"wordmark": {{"rect": [0, 0, 1, 1]}}, "style": {{"center": 1}},
                    "tabs": [{{"icon": "tv", "title": "Series", "widths": [28, 70], "marks": [[0, 0, 0], [0, 0, 0]], {state}}}]}}"#
            );
            parse_bar(&json).expect("bar").tabs[0].state
        };
        assert!(tab(r#""expanded": true"#).cursor);
        let menu = tab(r#""expanded": true, "cursor": false"#);
        assert!(menu.expanded && !menu.cursor);
        assert!(!tab(r#""expanded": false"#).cursor);
    }
}
