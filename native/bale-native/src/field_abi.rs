//! The host's text fields over any page (ABI 48): drawn by `ui::win::fields`, edited by `ui::win::entry` through
//! Windows.UI.Text.Core (on-screen keyboard, USB keyboard, input methods).
//!
//! - `bale_ui_field_events(events)`: once; `events(kind, id, id_length, text, text_length)` on the UI thread, never
//!   inside a call to the DLL: 1 the field's text changed (`text` = all of it, a password too: never log it), 2 the
//!   keyboard's done key (or Enter while it is up), 3 the on-screen keyboard showed, 4 it hid.
//! - `bale_ui_field_set(handle, json)`: the page's fields from now on, in the host's units:
//!   `{"origin": [x, y], "hidden": bool, "fields": [{"id", "look": "pill" | "search", "rect": [x, y, w, h], "radius",
//!   "icon": "search" | "user" | "lock" | null, "icon_size", "icon_left", "text_left", "text_right", "text_size",
//!   "hint_size", "line", "placeholder", "scope": "text" | "search" | "url" | "name" | "number" | "password",
//!   "password", "revealed", "limit", "caret": "always" | "keyboard", "enabled", "opens", "page_keys"}]}`. `origin` is the host
//!   element's top left in the window. A field already there keeps its text; one left out goes.
//! - `bale_ui_field_text(handle, id, text)`: the host's text for a field (no event 1 back).
//! - `bale_ui_field_focus(handle, id)`: typing goes to that field; an empty id ends it (and closes the keyboard).
//!   While a field has it, `bale_ui_key` gives the field each key first: Backspace, Delete, Home, End, Left and Right
//!   (as the field's `caret` says), Select and Enter (open the keyboard, or event 2 while it is up), Back while the
//!   keyboard is up; the rest go to the page as before, or with `"page_keys": false` straight back to the host
//!   (`Reply` 0) for it to route.
//! - `bale_ui_field_keyboard(handle, show)`: opens (1) or closes (0) the on-screen keyboard for the focused field.

use std::cell::Cell;
use std::rc::Rc;

use serde_json::Value;
use ui::icon::Icon;
use ui::win::UiThread;
use ui::win::entry::{self, Caret, Hooks, Notice, Scope, Spec};
use ui::win::fields::{self, FieldLayer};
use windows::UI::Composition::Compositor;
use windows_core::Interface;

use super::{E_INVALIDARG, E_POINTER, E_UNEXPECTED, OK, guard, page, text};

/// The host's callback: `(kind, id, id_length, text, text_length)`.
pub type FieldEvents = extern "C" fn(i32, *const u8, usize, *const u8, usize);

thread_local! {
    static EVENTS: Cell<Option<FieldEvents>> = const { Cell::new(None) };
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_field_events(events: Option<FieldEvents>) -> i32 {
    EVENTS.set(events);
    OK
}

fn deliver(notice: Notice) {
    let Some(events) = EVENTS.get() else {
        return;
    };
    let (kind, id, text) = match notice {
        Notice::Text { id, text } => (1, id, text),
        Notice::Submit { id } => (2, id, String::new()),
        Notice::Keyboard { shown } => (if shown { 3 } else { 4 }, String::new(), String::new()),
    };
    events(kind, id.as_ptr(), id.len(), text.as_ptr(), text.len());
}

fn number(value: &Value, key: &str) -> f32 {
    value.get(key).and_then(Value::as_f64).unwrap_or(0.0) as f32
}

fn string<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn flag(value: &Value, key: &str, default: bool) -> bool {
    value.get(key).and_then(Value::as_bool).unwrap_or(default)
}

fn icon(name: &str) -> Option<Icon> {
    match name {
        "search" => Some(Icon::Search),
        "user" => Some(Icon::User),
        "lock" => Some(Icon::Lock),
        _ => None,
    }
}

/// A field's spec and look from the host's JSON; `scale` turns its units into pixels.
fn parse(
    field: &Value,
    scale: f32,
    ring: (f32, f32),
    caret: f32,
) -> Option<(Spec, ui::win::fields::Look)> {
    let id = string(field, "id");
    if id.is_empty() {
        return None;
    }
    let px = |key: &str| (number(field, key) * scale).round();
    let rect: Vec<f32> = field
        .get("rect")?
        .as_array()?
        .iter()
        .map(|v| (v.as_f64().unwrap_or(0.0) as f32 * scale).round())
        .collect();
    let [x, y, width, height] = rect[..] else {
        return None;
    };
    let kind = if string(field, "look") == "search" {
        ui::win::fields::Kind::Search
    } else {
        ui::win::fields::Kind::Pill
    };
    let look = ui::win::fields::Look {
        kind,
        rect: [x, y, width.max(1.0), height.max(1.0)],
        radius: px("radius"),
        icon: icon(string(field, "icon")).map(|icon| (icon, px("icon_size"), px("icon_left"))),
        text_left: px("text_left"),
        text_right: px("text_right"),
        text_size: number(field, "text_size") * scale,
        hint_size: number(field, "hint_size") * scale,
        line: px("line").max(1.0),
        placeholder: string(field, "placeholder").to_owned(),
        ring,
        caret,
        // The search look's hairlines: 1 at rest, 2 focused (SkylineSearchTextBoxStyle).
        edges: (scale.round().max(1.0), (2.0 * scale).round().max(1.0)),
    };
    let password = flag(field, "password", false);
    let limit = field
        .get("limit")
        .and_then(Value::as_u64)
        .map_or(ui::edit::LONGEST, |limit| limit as usize);
    let spec = Spec {
        id: id.to_owned(),
        scope: Scope::parse(string(field, "scope")),
        password,
        revealed: flag(field, "revealed", false),
        limit,
        caret: Caret::parse(string(field, "caret")),
        enabled: flag(field, "enabled", true),
        opens: flag(field, "opens", true),
        page_keys: flag(field, "page_keys", true),
    };
    Some((spec, look))
}

/// # Safety
/// `json` points to `json_length` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_field_set(
    handle: u64,
    json: *const u8,
    json_length: usize,
) -> i32 {
    if json.is_null() {
        return E_POINTER;
    }
    // SAFETY: the caller's promise.
    let Some(json) = (unsafe { text(json, json_length) }) else {
        return E_INVALIDARG;
    };
    let Ok(value) = serde_json::from_str::<Value>(json) else {
        return E_INVALIDARG;
    };
    page(handle, "fields", |open| {
        let scale = open.scale;
        let layout = ui::layout::Layout::new(ui::layout::XBOX);
        let px = |epx: f32| (epx * scale).round();
        let ring = (px(layout.focus_reach), px(layout.focus_line));
        // XAML's caret: one unit wide.
        let caret = scale.round().max(1.0);
        let parsed: Vec<_> = value
            .get("fields")
            .and_then(Value::as_array)
            .map(|fields| {
                fields
                    .iter()
                    .filter_map(|field| parse(field, scale, ring, caret))
                    .collect()
            })
            .unwrap_or_default();
        let origin = value
            .get("origin")
            .and_then(Value::as_array)
            .map_or((0.0, 0.0), |o| {
                let at = |i: usize| o.get(i).and_then(Value::as_f64).unwrap_or(0.0) as f32 * scale;
                (at(0), at(1))
            });
        let hidden = flag(&value, "hidden", false);
        if !fields::installed() {
            let made = (|| -> windows_core::Result<FieldLayer> {
                let compositor: Compositor = open.container.Compositor()?.cast()?;
                entry::open(&UiThread::current()?);
                FieldLayer::new(
                    &compositor,
                    &open.container,
                    &open.assets.join("Fonts"),
                    scale,
                )
            })();
            match made {
                Ok(layer) => fields::install(layer),
                Err(error) => {
                    ui::log::write(&format!("no fields: {error}"));
                    return error.code().0;
                }
            }
            entry::set_hooks(Some(Hooks {
                redraw: Rc::new(|| {
                    fields::with("fields", FieldLayer::show);
                }),
                notify: Rc::new(deliver),
            }));
        }
        let (specs, looks): (Vec<_>, Vec<_>) = parsed
            .into_iter()
            .map(|(spec, look)| {
                let id = spec.id.clone();
                (spec, (id, look))
            })
            .unzip();
        entry::define(specs);
        if fields::with("fields", |layer| layer.set(looks, origin, hidden)).is_some() {
            OK
        } else {
            E_UNEXPECTED
        }
    })
}

/// # Safety
/// `id` and `value` point to their lengths of readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_field_text(
    handle: u64,
    id: *const u8,
    id_length: usize,
    value: *const u8,
    value_length: usize,
) -> i32 {
    if id.is_null() || (value.is_null() && value_length > 0) {
        return E_POINTER;
    }
    // SAFETY: the caller's promises.
    let (Some(id), Some(value)) = (unsafe { text(id, id_length) }, unsafe {
        if value_length == 0 {
            Some("")
        } else {
            text(value, value_length)
        }
    }) else {
        return E_INVALIDARG;
    };
    if page(handle, "field text", |_| OK) != OK {
        return super::E_HANDLE;
    }
    // Outside the page's borrow: the system calls back.
    guard("field text", || {
        entry::set_text(id, value);
        OK
    })
}

/// # Safety
/// `id` points to `id_length` readable bytes, or is null with a zero length.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_field_focus(handle: u64, id: *const u8, id_length: usize) -> i32 {
    // SAFETY: the caller's promise.
    let id = if id_length == 0 {
        Some("")
    } else {
        // SAFETY: `id_length` is non-zero here, and the caller guarantees `id_length` readable bytes at `id` (# Safety
        // above); text() returns None for null.
        unsafe { text(id, id_length) }
    };
    let Some(id) = id else {
        return E_INVALIDARG;
    };
    if page(handle, "field focus", |_| OK) != OK {
        return super::E_HANDLE;
    }
    // Outside the page's borrow: the system calls back.
    guard("field focus", || {
        entry::focus((!id.is_empty()).then_some(id));
        OK
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_ui_field_keyboard(handle: u64, show: i32) -> i32 {
    if page(handle, "field keyboard", |_| OK) != OK {
        return super::E_HANDLE;
    }
    guard("field keyboard", || {
        if show != 0 {
            if entry::active().is_some() {
                entry::show_keyboard();
            }
        } else {
            entry::hide_keyboard();
        }
        OK
    })
}

/// The fields for the debug server's stats: never a password's text.
#[cfg(feature = "debug-probes")]
pub fn stats(scale: f32) -> Value {
    let boxes =
        fields::with("stats", |layer| Ok((layer.boxes(scale), layer.hidden()))).unwrap_or_default();
    let (keyboard, _) = entry::keyboard();
    let list: Vec<Value> = entry::fields()
        .into_iter()
        .map(|field| {
            let place = boxes
                .0
                .iter()
                .find(|(id, _)| id == &field.id)
                .map(|(_, r)| r);
            serde_json::json!({
                "renderer": "rust",
                "id": field.id,
                "text": if field.password { None } else { Some(field.text) },
                "text_len": field.length,
                "caret": field.caret,
                "selection": [field.selection.start, field.selection.end],
                "focused": field.focused,
                "enabled": field.enabled,
                "password": field.password,
                "box": place,
            })
        })
        .collect();
    serde_json::json!({
        "active": entry::active(),
        "keyboard": if keyboard { "shown" } else { "hidden" },
        "hidden": boxes.1,
        "fields": list,
    })
}
