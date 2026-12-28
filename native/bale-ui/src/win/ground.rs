//! The ground that pages are drawn on: a plain colour, and a small picture over it that all of them share.

use std::path::Path;

use windows::UI::Color;
use windows::UI::Composition::{
    CompositionBitmapInterpolationMode, CompositionStretch, CompositionSurfaceBrush, Compositor,
    SpriteVisual,
};
use windows_core::{Interface, Result};

use super::gfx::{Drawn, Graphics};
use super::pictures::Pixels;

/// A picture that fills whatever shows it, each of its pixels as a block.
pub struct GroundPicture {
    /// Holds what the brush draws.
    _drawn: Drawn,
    brush: CompositionSurfaceBrush,
}

impl GroundPicture {
    /// `data`: `height` rows of `width` opaque BGRA pixels. `fonts`: the folder of the packaged fonts.
    pub fn new(
        compositor: &Compositor,
        fonts: &Path,
        (width, height): (u32, u32),
        data: Vec<u8>,
    ) -> Result<Self> {
        let drawn = Graphics::new(compositor, fonts)?.picture(&Pixels {
            width,
            height,
            data,
        })?;
        let brush: CompositionSurfaceBrush = drawn.visual.Brush()?.cast()?;
        brush.SetStretch(CompositionStretch::Fill)?;
        brush.SetBitmapInterpolationMode(CompositionBitmapInterpolationMode::NearestNeighbor)?;
        Ok(Self {
            _drawn: drawn,
            brush,
        })
    }

    pub fn show_in(&self, visual: &SpriteVisual) -> Result<()> {
        visual.SetBrush(&self.brush)
    }
}

/// A visual of one colour (ARGB). It has no size yet.
pub fn plain(compositor: &Compositor, argb: u32) -> Result<SpriteVisual> {
    let [a, r, g, b] = argb.to_be_bytes();
    let visual = compositor.CreateSpriteVisual()?;
    let color = Color {
        A: a,
        R: r,
        G: g,
        B: b,
    };
    visual.SetBrush(&compositor.CreateColorBrushWithColor(color)?)?;
    Ok(visual)
}
