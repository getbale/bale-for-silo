//! The text fields of a page of bale-app. Which there are is the page's to say ([`Step::Fields`]); where they lie is the
//! drawn page's to know ([`View::field_places`]). They are drawn over it by `ui::win::fields`, and edited by
//! `ui::win::entry` through Windows.UI.Text.Core (on-screen keyboard, USB keyboard, input methods). While a field is typed
//! in, `bale_ui_key` gives it each key first: Backspace, Delete, Home, End, Left and Right (as its `Caret` says), Select
//! and Enter (open the keyboard, or finish while it is up), Back while the keyboard is up; the page gets the rest.
//!
//! [`Step::Fields`]: bale_app::page::Step::Fields

use std::rc::Rc;

use bale_app::text_fields::Change;
use ui::log;
use ui::text_entry::{Field, Notice};
use ui::win::UiThread;
use ui::win::entry::{self, Hooks};
use ui::win::fields::{self, FieldLayer, Look};
use windows::UI::Composition::Compositor;
use windows_core::{Interface, Result};

use super::super::{OK, Open, STATE, page};
use super::screens::View;

/// The fields of the page on screen.
#[derive(Default)]
pub struct Fields {
    list: Vec<Field>,
    /// Those that are drawn, as they are.
    looks: Vec<(String, Look)>,
}

impl Fields {
    pub fn set(&mut self, list: Vec<Field>) {
        self.list = list;
    }

    /// The looks of the fields in the places that the drawn page has for them. None: they are drawn so already.
    fn place(&mut self, places: &[Option<[f32; 4]>], scale: f32) -> Option<Vec<(String, Look)>> {
        let placed = self.list.iter().zip(places);
        let looks: Vec<_> = placed
            .filter_map(|(field, place)| {
                let look = fields::look(field, (*place)?, scale);
                Some((field.spec.id.clone(), look))
            })
            .collect();
        if looks == self.looks {
            return None;
        }
        self.looks.clone_from(&looks);
        Some(looks)
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty() && self.looks.is_empty()
    }
}

/// Makes the layer that a page's fields are drawn in, unless the page has it. `notify` gets what they tell.
fn open_layer(open: &Open, notify: Rc<dyn Fn(Notice)>) -> Result<()> {
    if fields::installed() {
        return Ok(());
    }
    let made = (|| -> Result<FieldLayer> {
        let compositor: Compositor = open.container.Compositor()?.cast()?;
        entry::open(&UiThread::current()?);
        FieldLayer::new(
            &compositor,
            &open.container,
            &open.assets.join("Fonts"),
            open.scale,
        )
    })();
    let layer = made.inspect_err(|error| ui::log::write(&format!("no fields: {error}")))?;
    fields::install(layer);
    entry::set_hooks(Some(Hooks {
        redraw: Rc::new(|| {
            fields::with("fields", FieldLayer::show);
        }),
        notify,
    }));
    Ok(())
}

/// Does with the fields of the drawn page `handle` what the page says. Never inside a borrow of the page: the system calls
/// back. `notify` gets what the fields tell from then on.
pub fn change(handle: u64, change: Change, notify: impl Fn(Notice) + 'static) {
    match change {
        Change::Define(list) => {
            let made = page(handle, "fields", |open| {
                match open_layer(open, Rc::new(notify)) {
                    Ok(()) => OK,
                    Err(error) => error.code().0,
                }
            });
            if made == OK {
                entry::define(list.into_iter().map(|field| field.spec).collect());
            }
        }
        Change::Text { id, text } => _ = entry::set_text(&id, &text.0),
        Change::Focus(id) => entry::focus(id.as_deref()),
        Change::Keyboard(true) => entry::show_keyboard(),
        Change::Keyboard(false) => entry::hide_keyboard(),
    }
}

/// Puts the fields where the drawn page has their places now. `fields` gives those of the page on screen.
pub fn place<V: View>(fields: impl FnOnce(&mut dyn FnMut(&mut Fields))) {
    // The page moves the field that is typed in above the keyboard.
    let (_, covered) = entry::keyboard();
    let places = V::with("field places", |view| {
        view.set_keyboard(covered.Height)?;
        Ok(view.field_places())
    });
    let Some(places) = places else {
        return;
    };
    let Some(scale) = STATE.with_borrow(|state| Some(state.open.as_ref()?.scale)) else {
        return;
    };
    let mut looks = None;
    fields(&mut |fields| looks = fields.place(&places, scale));
    if let Some(looks) = looks {
        let drawn = fields::with("fields", |layer| layer.set(looks));
        if drawn.is_none() {
            log::write("the page's fields are not drawn");
        }
    }
}

/// The fields for the debug server's stats: never a password's text.
#[cfg(feature = "debug-probes")]
pub fn stats(scale: f32) -> serde_json::Value {
    let boxes = fields::with("stats", |layer| Ok(layer.boxes(scale))).unwrap_or_default();
    let (keyboard, _) = entry::keyboard();
    let list: Vec<serde_json::Value> = entry::fields()
        .into_iter()
        .map(|field| {
            let place = boxes.iter().find(|(id, _)| id == &field.id).map(|(_, r)| r);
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
        "fields": list,
    })
}
