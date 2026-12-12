//! The modal dialog's slot (ui::win::dialog): its own handle, root visual and view beside the page's, so that a
//! dialog opens over a Rust page as over a XAML one. One dialog per thread; a newer one ends the older.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};
use ui::dialog::Move as DialogMove;
use ui::input::{Action, Presses};
use ui::log;
use ui::win::UiThread;
use ui::win::dialog::{
    self, Button as DialogButton, Content as DialogContent, DialogView, Event as DialogEvent,
    Pin as DialogPin, Places as DialogPlaces, Qr as DialogQr,
};
use windows::UI::Composition::{Compositor, ContainerVisual};
use windows_core::{IInspectable, Interface};

use super::{
    E_HANDLE, E_INVALIDARG, E_POINTER, E_UNEXPECTED, Events, OK, pixels, text, to_host_units,
};
use crate::Reply;

/// Dialog handles carry this bit, so that one is never taken for a page's.
const DIALOG_BIT: u64 = 1 << 62;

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
        log::write(&format!("dialog {what} panicked"));
        let _ = catch_unwind(close);
        E_UNEXPECTED
    })
}

fn close() {
    dialog::uninstall();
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
    work: impl FnOnce(&mut DialogView) -> windows_core::Result<R>,
) -> Option<R> {
    if !is_open(handle) {
        return None;
    }
    dialog::with(what, work)
}

fn done<R>(handle: u64, result: Option<R>) -> i32 {
    match result {
        Some(_) => OK,
        None if !is_open(handle) => E_HANDLE,
        None => E_UNEXPECTED,
    }
}

/// Opens an empty dialog (drawn once `bale_ui_dialog_set` says what it is) in `container`, at the top.
///
/// # Safety
/// As `bale_ui_open`; `events` stays callable until the dialog is closed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_dialog_open(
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
            let id = DIALOG_BIT | (OPENED.get() + 1);
            let sink = Arc::new(move |event: DialogEvent| deliver(id, events, event));
            let view = DialogView::new(
                &compositor,
                &root,
                size,
                &Path::new(assets).join("Fonts"),
                UiThread::current()?,
                sink,
            )?;
            container.Children()?.InsertAtTop(&root)?;
            dialog::install(view);
            OPENED.set(id & !DIALOG_BIT);
            OPEN.with_borrow_mut(|open| {
                *open = Some(Open {
                    handle: id,
                    root,
                    container,
                    presses: Presses::default(),
                });
            });
            log::write(&format!("dialog opened: {size:?} at {scale}"));
            Ok(id)
        })();
        match opened {
            Ok(id) => {
                // SAFETY: checked non-null; writable as the caller promises.
                unsafe { handle.write(id) };
                OK
            }
            Err(error) => {
                log::write(&format!("no dialog: {error}"));
                close();
                error.code().0
            }
        }
    })
}

fn deliver(handle: u64, events: Events, event: DialogEvent) {
    if !is_open(handle) {
        return;
    }
    let int = |i: usize| i32::try_from(i).unwrap_or(i32::MAX);
    let (kind, first, text) = match event {
        DialogEvent::Focus(i, name) => (1, int(i), name),
        DialogEvent::Choose(i) => (2, int(i), String::new()),
    };
    events(kind, first, -1, text.as_ptr(), text.len());
}

/// The dialog as it is now (UTF-8 JSON; see `parse_dialog`).
///
/// # Safety
/// `json` points to `json_length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_dialog_set(
    handle: u64,
    json: *const u8,
    json_length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let Some(json) = (unsafe { text(json, json_length) }) else {
        return E_POINTER;
    };
    let Some(content) = parse_dialog(json) else {
        return E_INVALIDARG;
    };
    guard("set", || {
        done(
            handle,
            on_view(handle, "dialog set", |view| view.set(content)),
        )
    })
}

/// A key as XAML reports it. Returns a `Reply`: directions and Select are the dialog's; Back is the host's.
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_dialog_key(handle: u64, key: i32, is_down: i32, is_repeat: i32) -> i32 {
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
        match on_view(handle, "dialog key", |view| view.input(action)) {
            Some(DialogMove::Back) => Reply::NotHandled as i32,
            Some(_) => Reply::Handled as i32,
            None => E_UNEXPECTED,
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_dialog_focus(handle: u64, focused: i32) -> i32 {
    guard("focus", || {
        done(
            handle,
            on_view(handle, "dialog focus", |view| view.set_active(focused != 0)),
        )
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_dialog_resize(handle: u64, width: f32, height: f32, scale: f32) -> i32 {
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
        done(
            handle,
            on_view(handle, "dialog resize", |view| view.resize(size)),
        )
    })
}

/// The app is suspended (`resumed` 0: give back what the driver caches) or back (1: redraw if the device went).
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_dialog_power(handle: u64, resumed: i32) -> i32 {
    guard("power", || {
        done(
            handle,
            on_view(handle, "dialog power", |view| {
                if resumed != 0 {
                    view.check_device();
                } else {
                    view.trim();
                }
                Ok(())
            }),
        )
    })
}

/// The open dialog as JSON (free it with `bale_ui_free`): its buttons, focus, title and the card's place.
///
/// # Safety
/// `text` and `length` are writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_dialog_stats(
    handle: u64,
    text: *mut *mut u8,
    length: *mut usize,
) -> i32 {
    if text.is_null() || length.is_null() {
        return E_POINTER;
    }
    guard("stats", || {
        let json = stats(handle).to_string().into_bytes().into_boxed_slice();
        // SAFETY: checked non-null; writable as the caller promises.
        unsafe {
            length.write(json.len());
            text.write(Box::into_raw(json).cast());
        }
        OK
    })
}

fn stats(handle: u64) -> Value {
    let found = on_view(handle, "dialog stats", |view| {
        let (buttons, title, message, card) = view.stats();
        let memory = view.memory();
        Ok(json!({
            "open": true,
            "buttons": buttons,
            "focus_index": view.at(),
            "focus_name": view.focus_name(),
            "title": title,
            "message": message,
            "card_epx": card,
            "surfaces": memory.surfaces,
        }))
    });
    found.unwrap_or_else(|| json!({ "open": false }))
}

/// Closes the dialog. A second call, or a stale handle, does nothing.
#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_dialog_close(handle: u64) -> i32 {
    guard("close", || {
        if is_open(handle) {
            close();
            log::write("dialog closed");
        }
        OK
    })
}

/// `{"title", "message": text | null, "buttons": [{"label", "destructive", "enabled"}], "focus", "places": {"width",
/// "inner", "button_width", "button_radius"}}`.
fn parse_dialog(json: &str) -> Option<DialogContent> {
    let value: Value = serde_json::from_str(json).ok()?;
    let string = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).unwrap_or("").to_owned();
    let number = |v: &Value, key: &str| v.get(key).and_then(Value::as_f64).map(|n| n as f32);
    let buttons: Vec<DialogButton> = value
        .get("buttons")?
        .as_array()?
        .iter()
        .map(|b| DialogButton {
            label: string(b, "label"),
            destructive: b
                .get("destructive")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            enabled: b.get("enabled").and_then(Value::as_bool).unwrap_or(true),
        })
        .collect();
    let pin = value
        .get("pin")
        .filter(|p| p.is_object())
        .map(|p| -> Option<DialogPin> {
            let four = |key: &str| -> Option<[f32; 4]> {
                let list: Vec<f32> = p
                    .get(key)?
                    .as_array()?
                    .iter()
                    .filter_map(Value::as_f64)
                    .map(|v| v as f32)
                    .collect();
                <[f32; 4]>::try_from(list).ok()
            };
            let three = four_or_three(p, "dot")?;
            Some(DialogPin {
                name: string(p, "name"),
                status: string(p, "status"),
                error: p.get("error").and_then(Value::as_bool).unwrap_or(false),
                digits: p.get("digits").and_then(Value::as_u64).unwrap_or(0).min(4) as usize,
                card: four("card")?,
                name_top: number(p, "name_top")?,
                status_top: number(p, "status_top")?,
                dots_top: number(p, "dots_top")?,
                keypad_top: number(p, "keypad_top")?,
                dot: (three[0], three[1], three[2]),
                key_gap: number(p, "key_gap")?,
                radius: number(p, "radius")?,
                key_fill: p
                    .get("key_fill")
                    .and_then(Value::as_u64)
                    .and_then(|n| u32::try_from(n).ok())?,
            })
        });
    let pin = match pin {
        Some(Some(pin)) => Some(pin),
        Some(None) => return None,
        None => None,
    };
    if buttons.len() > 3 || (buttons.is_empty() && pin.is_none()) {
        return None;
    }
    let qr = value.get("qr").filter(|q| q.is_object()).and_then(|q| {
        Some(DialogQr {
            svg: string(q, "svg"),
            address: string(q, "address"),
            frame: number(q, "frame")?,
            radius: number(q, "radius")?,
            pad: number(q, "pad")?,
            address_width: number(q, "address_width")?,
            gap: number(q, "gap")?,
        })
    });
    if pin.is_some() {
        return Some(DialogContent {
            pin,
            ..DialogContent::default()
        });
    }
    let p = value.get("places")?;
    Some(DialogContent {
        qr,
        pin: None,
        title: string(&value, "title"),
        message: value
            .get("message")
            .and_then(Value::as_str)
            .map(str::to_owned),
        focus: value.get("focus").and_then(Value::as_u64).unwrap_or(0) as usize,
        buttons,
        places: DialogPlaces {
            width: number(p, "width")?,
            inner: number(p, "inner")?,
            button_width: number(p, "button_width")?,
            button_radius: number(p, "button_radius")?,
        },
    })
}

fn four_or_three(v: &Value, key: &str) -> Option<[f32; 3]> {
    let list: Vec<f32> = v
        .get(key)?
        .as_array()?
        .iter()
        .filter_map(Value::as_f64)
        .map(|v| v as f32)
        .collect();
    <[f32; 3]>::try_from(list).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLACES: &str =
        r#""places":{"width":280,"inner":232,"button_width":110,"button_radius":7}"#;

    #[test]
    fn parses_a_dialog() {
        let json = format!(
            r#"{{"title":"Leave Bale?","message":"Sure?","buttons":[{{"label":"Stay"}},{{"label":"Leave","destructive":false}}],"focus":0,{PLACES}}}"#
        );
        let content = parse_dialog(&json).expect("parses");
        assert_eq!(content.buttons.len(), 2);
        assert!(content.buttons[0].enabled);
        assert_eq!(content.message.as_deref(), Some("Sure?"));
        assert_eq!(content.places.button_width, 110.0);
    }

    #[test]
    fn parses_a_pin_pad_and_a_qr_body() {
        let pin = r#"{"buttons":[],"pin":{"name":"Kid","status":"Enter your PIN","digits":2,"card":[1,2,3,4],"name_top":5,"status_top":6,"dots_top":7,"keypad_top":8,"dot":[10,8,1],"key_gap":6,"radius":12,"key_fill":436207615}}"#;
        let content = parse_dialog(pin).expect("pin parses");
        let pad = content.pin.expect("pin");
        assert_eq!(pad.digits, 2);
        assert_eq!(pad.card, [1.0, 2.0, 3.0, 4.0]);
        let qr = format!(
            r#"{{"title":"Privacy","buttons":[{{"label":"Done"}}],"qr":{{"svg":"<svg/>","address":"a","frame":160,"radius":12,"pad":8,"address_width":320,"gap":10}},{PLACES}}}"#
        );
        assert_eq!(
            parse_dialog(&qr).and_then(|c| c.qr).map(|q| q.frame),
            Some(160.0)
        );
    }

    #[test]
    fn refuses_no_buttons_or_no_places() {
        assert!(parse_dialog(&format!(r#"{{"title":"x","buttons":[],{PLACES}}}"#)).is_none());
        assert!(parse_dialog(r#"{"title":"x","buttons":[{"label":"a"}]}"#).is_none());
        assert!(parse_dialog("not json").is_none());
    }
}
