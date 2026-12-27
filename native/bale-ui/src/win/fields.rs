//! The text fields over a page: drawn here in the places that the page, or the host for a page of its own, leaves for them,
//! edited through [`super::entry`].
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
use crate::grid::GridLines;
use crate::layout::{Layout, XBOX};
use crate::log;
use crate::text_entry::Field;

super::slot::page_slot!(FieldLayer);

/// Search's look (TvSearchScreen.kt), in epx: the column its icon stands in the middle of, the icon, and the size
/// of the placeholder.
const SEARCH_ICON_COLUMN: f32 = 48.0;
const SEARCH_ICON: f32 = 20.0;
const SEARCH_HINT: f32 = 15.5;

/// How a page's field looks in the place `rect` (left, top, width, height in epx).
pub fn look(field: &Field, rect: [f32; 4], scale: f32) -> Look {
    let layout = Layout::new(XBOX);
    let px = |epx: f32| (epx * scale).round();
    let (icon_size, icon_left, text_left, hint_size) = match field.kind {
        Kind::Search => (
            SEARCH_ICON,
            (SEARCH_ICON_COLUMN - SEARCH_ICON) / 2.0,
            SEARCH_ICON_COLUMN,
            SEARCH_HINT,
        ),
        Kind::Pill => {
            let after_icon = match field.icon {
                Some(_) => layout.field_icon + layout.gap_s,
                None => 0.0,
            };
            (
                layout.field_icon,
                layout.gap_m,
                layout.gap_m + after_icon,
                layout.body.size,
            )
        }
    };
    let free_below = match field.kind {
        Kind::Search => first_results(&layout) - rect[1] - rect[3],
        Kind::Pill => 0.0,
    };
    Look {
        kind: field.kind,
        rect: rect.map(px),
        // ui-tokens `button_radius`.
        radius: px(layout.button_height / 2.0),
        icon: field.icon.map(|icon| (icon, px(icon_size), px(icon_left))),
        text_left: px(text_left),
        text_right: px(layout.gap_m),
        text_size: layout.body.size * scale,
        hint_size: hint_size * scale,
        line: px(layout.body.line).max(1.0),
        placeholder: field.placeholder.clone(),
        ring: ring(scale),
        caret: caret(scale),
        edges: edges(scale),
        free_below: px(free_below.max(0.0)),
    }
}

/// Where Search's first row of results ends, with its titles (epx).
fn first_results(layout: &Layout) -> f32 {
    let lines = GridLines::new(layout);
    lines.second_art - lines.row_gap
}

/// The focus ring's reach outside a field and its line, in pixels.
pub fn ring(scale: f32) -> (f32, f32) {
    let layout = Layout::new(XBOX);
    let px = |epx: f32| (epx * scale).round();
    (px(layout.focus_reach), px(layout.focus_line))
}

/// XAML's caret: one unit wide.
pub fn caret(scale: f32) -> f32 {
    scale.round().max(1.0)
}

/// The search look's hairlines: 1 at rest, 2 focused.
pub fn edges(scale: f32) -> (f32, f32) {
    (scale.round().max(1.0), (2.0 * scale).round().max(1.0))
}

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
