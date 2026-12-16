//! The menu panel's slot (`ui::win::panel`): its own handle, root visual and view beside the page's, so that a
//! menu panel opens over a Rust page as over a XAML one. One panel per thread; a newer one ends the older.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::Arc;

use serde_json::json;
use ui::input::{Action, Presses};
use ui::log;
use ui::panel::Move as PanelMove;
use ui::win::UiThread;
use ui::win::panel::{self, Event as PanelEvent, PanelView};
use windows::UI::Composition::{Compositor, ContainerVisual};
use windows_core::{IInspectable, Interface};

use super::{
    E_HANDLE, E_INVALIDARG, E_POINTER, E_UNEXPECTED, Events, OK, pixels, text, to_host_units,
};
use crate::Reply;
use crate::panel_json::parse_panel;

/// Panel handles carry this bit, so that one is never taken for a page's or dialog's.
const PANEL_BIT: u64 = 1 << 61;

struct Open {
    handle: u64,
    root: ContainerVisual,
    container: ContainerVisual,
    presses: Presses,
}

thread_local! {
    static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) };
    static OPENED: Cell<u64> = const { Cell::new(0) };
}

fn guard(what: &str, work: impl FnOnce() -> i32) -> i32 {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| {
        log::write(&format!("panel {what} panicked"));
        let _ = catch_unwind(close);
        E_UNEXPECTED
    })
}

fn close() {
    panel::uninstall();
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

fn on_view<R>(
    handle: u64,
    what: &str,
    work: impl FnOnce(&mut PanelView) -> windows_core::Result<R>,
) -> Option<R> {
    if !is_open(handle) {
        return None;
    }
    panel::with(what, work)
}

fn done<R>(handle: u64, result: Option<R>) -> i32 {
    match result {
        Some(_) => OK,
        None if !is_open(handle) => E_HANDLE,
        None => E_UNEXPECTED,
    }
}

/// Opens an empty menu panel (drawn once `bale_ui_panel_set` says what it is) in `container`, at the top.
///
/// # Safety
/// As `bale_ui_open`; `events` stays callable until the panel is closed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_panel_open(
    compositor: *mut c_void,
    container: *mut c_void,
    width: f32,
    height: f32,
    scale: f32,
    assets: *const u8,
    assets_length: usize,
    events: Option<Events>,
    handle: *mut u64,
) -> i32 {
    let Some(events) = events else {
        return E_POINTER;
    };
    if compositor.is_null() || container.is_null() || assets.is_null() || handle.is_null() {
        return E_POINTER;
    }
    guard("open", || {
        // SAFETY: non-null and live through this call; only borrowed here.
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
        let (Ok(compositor), Ok(container), Ok(ui)) = (
            compositor.cast::<Compositor>(),
            container.cast::<ContainerVisual>(),
            UiThread::current(),
        ) else {
            return E_INVALIDARG;
        };
        let Ok(root) = compositor.CreateContainerVisual() else {
            return E_UNEXPECTED;
        };
        if let Err(error) = to_host_units(&root, scale) {
            return error.code().0;
        }
        if container
            .Children()
            .and_then(|children| children.InsertAtTop(&root))
            .is_err()
        {
            return E_UNEXPECTED;
        }
        let callback: Arc<dyn Fn(PanelEvent) + Send + Sync> = Arc::new(move |event| match event {
            PanelEvent::Focus(index, name) => {
                events(1, index as i32, 0, name.as_ptr(), name.len());
            }
            PanelEvent::Choose(index) => {
                events(2, index as i32, 0, std::ptr::null(), 0);
            }
            PanelEvent::Back => {
                events(3, 0, 0, std::ptr::null(), 0);
            }
        });
        let view = match PanelView::new(
            &compositor,
            &root,
            size,
            &Path::new(assets).join("Fonts"),
            ui,
            callback,
        ) {
            Ok(view) => view,
            Err(err) => {
                log::write(&format!("panel open failed: {err}"));
                let _ = container
                    .Children()
                    .and_then(|children| children.Remove(&root));
                return E_UNEXPECTED;
            }
        };
        let id = OPENED.with(|n| {
            let next = n.get().wrapping_add(1);
            n.set(next);
            PANEL_BIT | next
        });
        panel::install(view);
        OPEN.with_borrow_mut(|slot| {
            *slot = Some(Open {
                handle: id,
                root,
                container,
                presses: Presses::default(),
            });
        });
        // SAFETY: non-null, checked above.
        unsafe {
            *handle = id;
        }
        OK
    })
}

/// Sets the panel's content from JSON (`panel_json::parse_panel`).
///
/// # Safety
/// `json` points to `length` readable bytes for the duration of the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_panel_set(handle: u64, json: *const u8, length: usize) -> i32 {
    if json.is_null() {
        return E_POINTER;
    }
    guard("set", || {
        // SAFETY: caller's promise.
        let Some(raw) = (unsafe { text(json, length) }) else {
            return E_INVALIDARG;
        };
        let Some(content) = parse_panel(raw) else {
            return E_INVALIDARG;
        };
        done(handle, on_view(handle, "set", |view| view.set(content)))
    })
}

/// ABI 36: new row state for the open panel (same JSON as `bale_ui_panel_set`) that keeps its focus and scroll:
/// a toggle row was chosen and the panel stays open (LibraryBrowseOverlay's Filter rows).
///
/// # Safety
/// `json` points to `length` readable bytes for the duration of the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_panel_update(handle: u64, json: *const u8, length: usize) -> i32 {
    if json.is_null() {
        return E_POINTER;
    }
    guard("update", || {
        // SAFETY: caller's promise.
        let Some(raw) = (unsafe { text(json, length) }) else {
            return E_INVALIDARG;
        };
        let Some(content) = parse_panel(raw) else {
            return E_INVALIDARG;
        };
        done(
            handle,
            on_view(handle, "update", |view| view.update(content)),
        )
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_panel_key(handle: u64, key: i32, is_down: i32, is_repeat: i32) -> i32 {
    guard("key", || {
        if !is_open(handle) {
            return E_HANDLE;
        }
        let Some(action) = Action::from_key(key) else {
            return Reply::NotHandled as i32;
        };
        if action == Action::Back {
            return Reply::NotHandled as i32;
        }
        let accepted = OPEN.with_borrow_mut(|open| {
            open.as_mut()
                .is_some_and(|o| o.presses.accept(key, is_down != 0, is_repeat != 0))
        });
        if !accepted {
            return Reply::Handled as i32;
        }
        match on_view(handle, "panel key", |view| view.input(action)) {
            Some(PanelMove::Back) => Reply::NotHandled as i32,
            Some(_) => Reply::Handled as i32,
            None => E_UNEXPECTED,
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_panel_focus(handle: u64, focused: i32) -> i32 {
    guard("focus", || {
        done(
            handle,
            on_view(handle, "focus", |view| view.set_focused(focused != 0)),
        )
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_panel_resize(handle: u64, width: f32, height: f32, scale: f32) -> i32 {
    guard("resize", || {
        let Some((w, h)) = pixels(width, height, scale) else {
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
        done(handle, on_view(handle, "resize", |view| view.resize(w, h)))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_panel_power(handle: u64, resumed: i32) -> i32 {
    guard("power", || {
        done(
            handle,
            on_view(handle, "power", |view| {
                if resumed != 0 {
                    view.resume()
                } else {
                    view.suspend();
                    Ok(())
                }
            }),
        )
    })
}

/// Writes the panel's stats JSON into `out_text`/`out_length` (free with `bale_ui_free`).
///
/// # Safety
/// `out_text` and `out_length` are valid writable pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_panel_stats(
    handle: u64,
    out_text: *mut *mut u8,
    out_length: *mut usize,
) -> i32 {
    if out_text.is_null() || out_length.is_null() {
        return E_POINTER;
    }
    guard("stats", || {
        let Some((rows, title, rect, at, (mem, gpu), extra)) = on_view(handle, "stats", |view| {
            let (rows, title, rect) = view.stats();
            let content = view.content();
            let extra = json!({
                "eyebrow": content.eyebrow,
                "first_row": view.first_row(),
                "focused": view.focus_name(),
                "capped": content.capped,
                "items": content.rows.iter().map(|row| json!({
                    "label": row.label,
                    "mark": row.mark,
                    "trail": row.trail,
                    "muted": row.muted,
                    "selected": row.selected,
                })).collect::<Vec<_>>(),
            });
            Ok((rows, title, rect, view.at(), view.memory(), extra))
        }) else {
            return if !is_open(handle) {
                E_HANDLE
            } else {
                E_UNEXPECTED
            };
        };
        let payload = json!({
            "open": true,
            "rows": rows,
            "title": title,
            "focus": at,
            "panel": rect,
            "surfaces": mem.surfaces,
            "gpu_bytes": gpu.usage,
            "eyebrow": extra["eyebrow"],
            "first_row": extra["first_row"],
            "focused": extra["focused"],
            "capped": extra["capped"],
            "items": extra["items"],
        })
        .to_string()
        .into_bytes()
        .into_boxed_slice();
        // SAFETY: checked non-null above.
        unsafe {
            out_length.write(payload.len());
            out_text.write(Box::into_raw(payload).cast());
        }
        OK
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_panel_close(handle: u64) -> i32 {
    guard("close", || {
        if is_open(handle) {
            close();
        }
        OK
    })
}
