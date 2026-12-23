//! The Explore all card that ends a row (behavior-spec.md PM-Home-3; ui-pages.md B.1 "Collections row on Detail"): a
//! media card whose art is white over the page, with an arrow in a circle and the label, brighter while focused.

use windows::UI::Composition::SpriteVisual;
use windows_core::{Interface, Result};

use super::card::CardView;
use super::gfx::{Drawn, Graphics, point};
use super::motion::Motion;
use super::text::{Font, Text};
use crate::card::Face;
use crate::icon::Glyph;
use crate::layout::{Layout, Slots, color, timing};

/// The card's look (Themes/Skyline.xaml SkylineExploreAllCardStyle): white over the page at rest and focused, its
/// circle, and its label's opacity.
mod look {
    pub const SURFACE: (f32, f32) = (0x14 as f32 / 255.0, 0x29 as f32 / 255.0);
    pub const CIRCLE: (f32, f32) = (0x24 as f32 / 255.0, 0x3D as f32 / 255.0);
    pub const LABEL: (f32, f32) = (0xD9 as f32 / 255.0, 1.0);
    /// The circle's and the arrow's sides, and the gap to the label, in epx.
    pub const CIRCLE_SIDE: f32 = 44.0;
    pub const ARROW: f32 = 24.0;
    pub const GAP: f32 = 10.0;
    pub const LABEL_SIZE: f32 = 13.33;
    pub const LABEL_LINE: f32 = 15.91;
}

/// An Explore all card's parts that change with focus.
pub struct ExploreParts {
    surface: SpriteVisual,
    circle: SpriteVisual,
    label: Drawn,
    _arrow: Drawn,
}

/// The card in a row's slot, and its parts.
pub fn explore_card(
    gfx: &Graphics,
    layout: &Layout,
    scale: f32,
    slots: &Slots,
) -> Result<(CardView, ExploreParts)> {
    let card = CardView::new(gfx, layout, scale, slots, &Face::default(), None)?;
    let parts = ExploreParts::new(gfx, &card, slots, scale)?;
    Ok((card, parts))
}

impl ExploreParts {
    /// Draws the Explore all card's face over `card`'s art: the surface, the circle with its arrow, the label.
    fn new(gfx: &Graphics, card: &CardView, slots: &Slots, scale: f32) -> Result<Self> {
        let px = |epx: f32| (epx * scale).round();
        let (width, height) = (px(slots.width), px(slots.height));
        let parts = card.art.Children()?;
        // Over the page itself, not the card's rest fill.
        parts.RemoveAll()?;
        let surface = gfx.fill(color::PRIMARY, width, height)?;
        surface.SetOpacity(look::SURFACE.0)?;
        parts.InsertAtTop(&surface)?;
        let side = px(look::CIRCLE_SIDE);
        let label = gfx.text(&Text {
            text: "Explore all",
            font: Font::Semibold,
            size: look::LABEL_SIZE * scale,
            line: px(look::LABEL_LINE),
            color: color::PRIMARY,
            max_width: width,
            max_lines: 1,
            spacing: 0.0,
        })?;
        let block = side + px(look::GAP) + px(look::LABEL_LINE);
        let top = ((height - block) / 2.0).round();
        let circle = gfx.fill(color::PRIMARY, side, side)?;
        circle.SetClip(&gfx.rounded_clip(side, side, side / 2.0)?)?;
        circle.SetOffset(point(((width - side) / 2.0).round(), top))?;
        circle.SetOpacity(look::CIRCLE.0)?;
        parts.InsertAtTop(&circle)?;
        let arrow_side = px(look::ARROW);
        let arrow = gfx.glyph(Glyph::Arrow, arrow_side, color::PRIMARY)?;
        arrow.place(
            ((width - arrow_side) / 2.0).round(),
            top + ((side - arrow_side) / 2.0).round(),
        )?;
        parts.InsertAtTop(&arrow.visual)?;
        let ink = label.visual.Size()?.X - 2.0 * label.inset as f32;
        label.place(((width - ink) / 2.0).round(), top + side + px(look::GAP))?;
        label.visual.SetOpacity(look::LABEL.0)?;
        parts.InsertAtTop(&label.visual)?;
        Ok(Self {
            surface,
            circle,
            label,
            _arrow: arrow,
        })
    }

    pub fn set_focused(&self, motion: &Motion, focused: bool) -> Result<()> {
        let pick = |(rest, on): (f32, f32)| if focused { on } else { rest };
        motion.fade(&self.surface.cast()?, pick(look::SURFACE), timing::FOCUS)?;
        motion.fade(&self.circle.cast()?, pick(look::CIRCLE), timing::FOCUS)?;
        motion.fade(&self.label.visual.cast()?, pick(look::LABEL), timing::FOCUS)
    }
}
