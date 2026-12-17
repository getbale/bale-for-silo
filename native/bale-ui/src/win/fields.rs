//! The host's text fields over a Rust page: drawn here in places the host gives (where its XAML field used to sit),
//! edited through [`super::entry`]. Any page can have them; the page itself only leaves room.
//!
//! The layer has its own container over the page's, because pages rebuild everything under their own root.

use std::path::Path;

use windows::UI::Composition::{Compositor, ContainerVisual};
use windows_core::Result;
use windows_numerics::Vector3;

use super::entry;
use super::field::FieldView;
pub use super::field::{Kind, Look};
use super::gfx::Graphics;
use super::motion::Motion;
use crate::log;

super::slot::page_slot!(FieldLayer);

pub struct FieldLayer {
    gfx: Graphics,
    motion: Motion,
    container: ContainerVisual,
    root: ContainerVisual,
    looks: Vec<(String, Look)>,
    views: Vec<(String, FieldView)>,
    /// The host element's top left in the window, in physical pixels.
    origin: (f32, f32),
    /// Hidden: the page or the host keeps the fields' places but nothing shows (a panel over them).
    hidden: bool,
}

impl Drop for FieldLayer {
    fn drop(&mut self) {
        if let Err(error) = self
            .container
            .Children()
            .and_then(|children| children.Remove(&self.root))
        {
            log::write(&format!("the fields' container: {error}"));
        }
    }
}

impl FieldLayer {
    /// A layer at the top of the host's `container`, `scale` physical pixels to the host's unit.
    pub fn new(
        compositor: &Compositor,
        container: &ContainerVisual,
        fonts: &Path,
        scale: f32,
    ) -> Result<Self> {
        let root = compositor.CreateContainerVisual()?;
        container.Children()?.InsertAtTop(&root)?;
        let layer = Self {
            gfx: Graphics::new(compositor, fonts)?,
            motion: Motion::new(compositor)?,
            container: container.clone(),
            root,
            looks: Vec::new(),
            views: Vec::new(),
            origin: (0.0, 0.0),
            hidden: false,
        };
        layer.set_scale(scale)?;
        Ok(layer)
    }

    pub fn set_scale(&self, scale: f32) -> Result<()> {
        self.root.SetScale(Vector3 {
            X: 1.0 / scale,
            Y: 1.0 / scale,
            Z: 1.0,
        })
    }

    /// The fields' looks and places from now on, in the order of [`entry::define`]'s fields.
    pub fn set(
        &mut self,
        looks: Vec<(String, Look)>,
        origin: (f32, f32),
        hidden: bool,
    ) -> Result<()> {
        self.origin = origin;
        self.hidden = hidden;
        self.root.SetIsVisible(!hidden)?;
        let mut views = Vec::with_capacity(looks.len());
        for (id, look) in &looks {
            let kept = self
                .views
                .iter()
                .position(|(have, _)| have == id)
                .map(|at| self.views.remove(at));
            let view = match kept {
                Some((_, mut view)) if view.fits(look) => {
                    view.move_to(look.clone())?;
                    view
                }
                Some((_, old)) => {
                    self.root.Children()?.Remove(&old.root)?;
                    FieldView::new(&self.gfx, &self.root, look.clone())?
                }
                None => FieldView::new(&self.gfx, &self.root, look.clone())?,
            };
            views.push((id.clone(), view));
        }
        for (_, old) in self.views.drain(..) {
            self.root.Children()?.Remove(&old.root)?;
        }
        self.views = views;
        self.looks = looks;
        self.show()
    }

    /// Draws every field as [`entry`] holds it.
    pub fn show(&mut self) -> Result<()> {
        let state = entry::fields();
        for (id, view) in &mut self.views {
            if let Some(shown) = state.iter().find(|shown| &shown.id == id) {
                view.show(&self.gfx, &self.motion, shown)?;
                entry::set_placed(id, view.placed(self.origin));
            }
        }
        entry::layout_changed();
        Ok(())
    }

    /// Each field's id and box in the host's units, for the debug server.
    pub fn boxes(&self, scale: f32) -> Vec<(String, [f32; 4])> {
        self.views
            .iter()
            .map(|(id, view)| (id.clone(), view.look().rect.map(|v| v / scale)))
            .collect()
    }

    pub fn hidden(&self) -> bool {
        self.hidden
    }

    fn recover(&mut self) {
        if !self.gfx.is_lost() {
            return;
        }
        log::write("graphics device lost: drawing the fields again");
        if let Err(error) = self.gfx.recreate_device() {
            log::write(&format!("fields device: {error}"));
            return;
        }
        let looks = std::mem::take(&mut self.looks);
        for (_, old) in self.views.drain(..) {
            let _ = self.root.Children().and_then(|c| c.Remove(&old.root));
        }
        let (origin, hidden) = (self.origin, self.hidden);
        if let Err(error) = self.set(looks, origin, hidden) {
            log::write(&format!("fields redraw: {error}"));
        }
    }
}
