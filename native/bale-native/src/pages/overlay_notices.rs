//! What the layer shows without a key or the focus: the toast and the line about a card's menu. And what lies over what in the
//! layer.

use std::path::Path;

use bale_app::overlays::Window;
use ui::win::status_line::StatusLineView;
use ui::win::toast::ToastView;
use windows::UI::Composition::{Compositor, ContainerVisual};

use crate::drawn_page::to_host_units;

/// One over the other in the host's container, from below: what they show comes and goes.
pub struct Places {
    pub status: ContainerVisual,
    pub open: ContainerVisual,
    pub toast: ContainerVisual,
}

impl Places {
    pub fn new(compositor: &Compositor, container: &ContainerVisual) -> windows_core::Result<Self> {
        let children = container.Children()?;
        let place = || {
            let place = compositor.CreateContainerVisual()?;
            children.InsertAtTop(&place)?;
            windows_core::Result::Ok(place)
        };
        Ok(Self {
            status: place()?,
            open: place()?,
            toast: place()?,
        })
    }
}

/// Its visuals go with it.
pub struct StatusLine {
    place: ContainerVisual,
    view: StatusLineView,
}

impl StatusLine {
    pub fn new(
        compositor: &Compositor,
        place: &ContainerVisual,
        fonts: &Path,
    ) -> windows_core::Result<Self> {
        let view = StatusLineView::new(compositor, place, fonts)?;
        let place = place.clone();
        Ok(Self { place, view })
    }

    pub fn show(&mut self, text: &str, window: Window) -> windows_core::Result<()> {
        to_host_units(&self.place, window.scale)?;
        let size = (window.width, window.height);
        self.view.show(size, window.scale, text)
    }
}

impl Drop for StatusLine {
    fn drop(&mut self) {
        _ = self
            .place
            .Children()
            .and_then(|children| children.RemoveAll());
    }
}

pub struct Toasts {
    root: ContainerVisual,
    view: ToastView,
    /// Where the last one was drawn, in the window's units.
    #[cfg(feature = "debug-probes")]
    rect: [f32; 4],
}

impl Toasts {
    pub fn new(
        compositor: &Compositor,
        container: &ContainerVisual,
        fonts: &Path,
    ) -> windows_core::Result<Self> {
        let root = compositor.CreateContainerVisual()?;
        let view = ToastView::new(compositor, &root, fonts)?;
        container.Children()?.InsertAtTop(&root)?;
        Ok(Self {
            root,
            view,
            #[cfg(feature = "debug-probes")]
            rect: [0.0; 4],
        })
    }

    /// In the place of the one that shows.
    pub fn show(&mut self, content: &ui::toast::Content, scale: f32) -> windows_core::Result<()> {
        to_host_units(&self.root, scale)?;
        let _place = self.view.show(scale, content)?;
        #[cfg(feature = "debug-probes")]
        {
            self.rect = _place.rect;
        }
        Ok(())
    }

    pub fn clear(&mut self) -> windows_core::Result<()> {
        self.view.clear()
    }

    #[cfg(feature = "debug-probes")]
    pub fn rect(&self) -> [f32; 4] {
        self.rect
    }
}
