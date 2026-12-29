//! The drawing of what is open over the page: one of native/bale-ui's views, in a visual of its own.

use std::path::Path;
use std::sync::Arc;

use bale_app::overlays::Window;
use ui::input::Action;
use ui::win::UiThread;
use ui::win::dialog::{self, DialogView, Event as DialogEvent};
use ui::win::panel::{self, Event as PanelEvent, PanelView};
use windows::UI::Composition::{Compositor, ContainerVisual};
use windows::Win32::Foundation::E_INVALIDARG;

use crate::drawn_page::{pixels, to_host_units};

/// It goes with this, and its visuals with it.
pub struct Drawing {
    root: ContainerVisual,
    container: ContainerVisual,
    view: View,
}

/// Which of native/bale-ui's views draws it. Each has one place for a view on this thread; the player has menus of its own in
/// the same place, but never while the layer has one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    /// A dialog or the PIN pad.
    Dialog,
    Menu,
}

/// What a view is made with.
pub struct Ground<'a> {
    pub compositor: &'a Compositor,
    pub container: &'a ContainerVisual,
    pub window: Window,
    pub fonts: &'a Path,
    pub ui: UiThread,
}

impl Ground<'_> {
    fn root(&self) -> windows_core::Result<ContainerVisual> {
        let root = self.compositor.CreateContainerVisual()?;
        to_host_units(&root, self.window.scale)?;
        Ok(root)
    }

    fn shows(self, root: ContainerVisual, view: View) -> windows_core::Result<Drawing> {
        self.container.Children()?.InsertAtBottom(&root)?;
        let container = self.container.clone();
        Ok(Drawing {
            root,
            container,
            view,
        })
    }
}

impl Drawing {
    /// An empty dialog, which shows nothing until it has a content. `says` is never called from inside a call to the view.
    pub fn open_dialog(
        ground: Ground,
        says: impl Fn(DialogEvent) + Send + Sync + 'static,
    ) -> windows_core::Result<Self> {
        let size = in_pixels(ground.window)?;
        let root = ground.root()?;
        let ui = ground.ui.clone();
        let says = Arc::new(says);
        let view = DialogView::new(ground.compositor, &root, size, ground.fonts, ui, says)?;
        let drawing = ground.shows(root, View::Dialog)?;
        dialog::install(view);
        Ok(drawing)
    }

    /// The same for a menu.
    pub fn open_menu(
        ground: Ground,
        says: impl Fn(PanelEvent) + Send + Sync + 'static,
    ) -> windows_core::Result<Self> {
        let size = in_pixels(ground.window)?;
        let root = ground.root()?;
        let ui = ground.ui.clone();
        let says = Arc::new(says);
        let view = PanelView::new(ground.compositor, &root, size, ground.fonts, ui, says)?;
        let drawing = ground.shows(root, View::Menu)?;
        panel::install(view);
        Ok(drawing)
    }

    pub fn view(&self) -> View {
        self.view
    }

    pub fn resize(&self, window: Window) -> windows_core::Result<()> {
        let size = in_pixels(window)?;
        to_host_units(&self.root, window.scale)?;
        match self.view {
            View::Dialog => with_dialog("dialog resize", |view| view.resize(size)),
            View::Menu => with_menu("menu resize", |view| view.resize(size.0, size.1)),
        }
        Ok(())
    }
}

impl View {
    pub fn press(self, action: Action) {
        match self {
            Self::Dialog => with_dialog("dialog key", |view| view.input(action).map(drop)),
            Self::Menu => with_menu("menu key", |view| view.input(action).map(drop)),
        }
    }

    pub fn set_active(self, is_active: bool) {
        match self {
            Self::Dialog => with_dialog("dialog focus", |view| view.set_active(is_active)),
            Self::Menu => with_menu("menu focus", |view| view.set_focused(is_active)),
        }
    }

    /// The app is suspended: what the driver caches goes back. When it is back, the device may be another one.
    pub fn power(self, is_on: bool) {
        match self {
            Self::Dialog => with_dialog("dialog power", |view| {
                if is_on {
                    view.check_device();
                } else {
                    view.trim();
                }
                Ok(())
            }),
            Self::Menu => with_menu("menu power", |view| {
                if is_on {
                    view.resume()
                } else {
                    view.suspend();
                    Ok(())
                }
            }),
        }
    }

    fn uninstall(self) {
        match self {
            Self::Dialog => dialog::uninstall(),
            Self::Menu => panel::uninstall(),
        }
    }
}

/// Does something with the open dialog. native/bale-ui logs what fails.
pub fn with_dialog(what: &str, work: impl FnOnce(&mut DialogView) -> windows_core::Result<()>) {
    if dialog::installed() {
        _ = dialog::with(what, work);
    }
}

pub fn with_menu(what: &str, work: impl FnOnce(&mut PanelView) -> windows_core::Result<()>) {
    if panel::installed() {
        _ = panel::with(what, work);
    }
}

/// The open dialog for the debug server: its buttons, focus, title and the card's place.
#[cfg(feature = "debug-probes")]
pub fn dialog_stats() -> serde_json::Value {
    let read = |view: &mut DialogView| {
        let (buttons, title, message, card) = view.stats();
        let memory = view.memory();
        let avatar = view.avatar_status();
        let reader = view.reader_stats();
        Ok(serde_json::json!({
            "open": true,
            "kind": view.kind(),
            "avatar": avatar.map(|loaded| serde_json::json!({"renderer": "rust", "loaded": loaded})),
            "buttons": buttons,
            "focus_index": view.at(),
            "focus_name": view.focus_name(),
            "title": title,
            "message": message,
            "card_epx": card,
            "reader": reader.map(|(target, limit)|
                serde_json::json!({"scroll_epx": target, "scroll_max_epx": limit})),
            "surfaces": memory.surfaces,
        }))
    };
    let stats = dialog::installed().then(|| dialog::with("dialog stats", read));
    stats
        .flatten()
        .unwrap_or_else(|| serde_json::json!({ "open": false }))
}

/// The open menu for the debug server; None: there is none of the layer's.
#[cfg(feature = "debug-probes")]
pub fn menu_stats() -> Option<serde_json::Value> {
    panel::with("menu stats", |view| Ok(stats_of(view)))
}

/// What a menu shows, for the debug server.
#[cfg(feature = "debug-probes")]
fn stats_of(view: &PanelView) -> serde_json::Value {
    let (rows, title, rect) = view.stats();
    let (memory, gpu) = view.memory();
    let content = view.content();
    let items = content.rows.iter().map(|row| {
        serde_json::json!({
            "label": row.label,
            "value": row.value,
            "drill_in": row.drill_in,
            "muted": row.muted,
            "selected": row.selected,
        })
    });
    serde_json::json!({
        "open": true,
        "rows": rows,
        "title": title,
        "focus": view.at(),
        "panel": rect,
        "surfaces": memory.surfaces,
        "gpu_bytes": gpu.usage,
        "first_row": view.first_row(),
        "focused": view.focus_name(),
        "capped": content.capped,
        "items": items.collect::<Vec<_>>(),
    })
}

impl Drop for Drawing {
    fn drop(&mut self) {
        self.view.uninstall();
        // Without its container it isn't shown anyway.
        _ = self
            .container
            .Children()
            .and_then(|children| children.Remove(&self.root));
    }
}

fn in_pixels(window: Window) -> windows_core::Result<(f32, f32)> {
    let size = pixels(window.width, window.height, window.scale);
    size.ok_or_else(|| E_INVALIDARG.into())
}
