//! The drawing of what is open over the page: native/bale-ui's view, in a visual of its own that is above the page and under
//! the toast.

use std::path::Path;
use std::sync::Arc;

use bale_app::overlays::Window;
use ui::win::UiThread;
use ui::win::dialog::{self, DialogView, Event as DialogEvent};
use windows::UI::Composition::{Compositor, ContainerVisual};
use windows::Win32::Foundation::E_INVALIDARG;

use super::super::{pixels, to_host_units};

/// It goes with this, and its visuals with it.
pub struct Drawing {
    root: ContainerVisual,
    container: ContainerVisual,
}

impl Drawing {
    /// An empty dialog, which shows nothing until it has a content. `says` is never called from inside a call to the view.
    pub fn open_dialog(
        (compositor, container): (&Compositor, &ContainerVisual),
        window: Window,
        fonts: &Path,
        ui: UiThread,
        says: impl Fn(DialogEvent) + Send + Sync + 'static,
    ) -> windows_core::Result<Self> {
        let size = in_pixels(window)?;
        let root = compositor.CreateContainerVisual()?;
        to_host_units(&root, window.scale)?;
        let view = DialogView::new(compositor, &root, size, fonts, ui, Arc::new(says))?;
        container.Children()?.InsertAtBottom(&root)?;
        dialog::install(view);
        let container = container.clone();
        Ok(Self { root, container })
    }

    /// Does something with the open dialog. native/bale-ui logs what fails.
    pub fn dialog(what: &str, work: impl FnOnce(&mut DialogView) -> windows_core::Result<()>) {
        if dialog::installed() {
            _ = dialog::with(what, work);
        }
    }

    pub fn resize(&self, window: Window) -> windows_core::Result<()> {
        let size = in_pixels(window)?;
        to_host_units(&self.root, window.scale)?;
        Self::dialog("dialog resize", |view| view.resize(size));
        Ok(())
    }

    /// The app is suspended: what the driver caches goes back. When it is back, the device may be another one.
    pub fn power(is_on: bool) {
        Self::dialog("dialog power", |view| {
            if is_on {
                view.check_device();
            } else {
                view.trim();
            }
            Ok(())
        });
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
}

impl Drop for Drawing {
    fn drop(&mut self) {
        dialog::uninstall();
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
