//! The row-end fade of a row that lies in a page's scrolling visual (ui-tokens.md §2.3 rule 4): the row is drawn directly
//! between the safe edges, and in the side margins as a picture of it that falls to nothing at the screen's edge.

use windows::UI::Composition::ContainerVisual;
use windows_core::{Interface, Result};
use windows_numerics::Vector2;

use super::gfx::{EdgeFade, Fade, Graphics, point};
use crate::layout::Layout;

pub struct RowEdges {
    /// What the row draws goes in here. The fades take their picture of it, so it has no place or clip of its own.
    pub host: ContainerVisual,
    _fades: Vec<EdgeFade>,
}

impl RowEdges {
    /// In `parent`, from its top left; `size`: the window's width and the row's height, in pixels.
    pub fn new(
        gfx: &Graphics,
        layout: &Layout,
        scale: f32,
        size: (f32, f32),
        parent: &ContainerVisual,
    ) -> Result<Self> {
        let compositor = &gfx.compositor;
        let (width, height) = size;
        let (left, right) = (
            (layout.safe_left * scale).round(),
            (layout.safe_right * scale).round(),
        );
        let host = compositor.CreateContainerVisual()?;
        let window = compositor.CreateContainerVisual()?;
        window.SetSize(Vector2 {
            X: width,
            Y: height,
        })?;
        window.SetClip(&compositor.CreateInsetClipWithInsets(left, 0.0, width - right, 0.0)?)?;
        window.Children()?.InsertAtTop(&host)?;
        parent.Children()?.InsertAtTop(&window)?;
        let mut fades = Vec::with_capacity(2);
        for (from, to, fade) in [(0.0, left, Fade::ToRight), (right, width, Fade::ToLeft)] {
            let strip = Vector2 {
                X: to - from,
                Y: height,
            };
            let edge = gfx.edge_fade(&host.cast()?, point(from, 0.0), strip, fade)?;
            parent.Children()?.InsertAtTop(&edge.visual)?;
            fades.push(edge);
        }
        Ok(Self {
            host,
            _fades: fades,
        })
    }
}
