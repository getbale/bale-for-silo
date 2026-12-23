//! A pill whose width moves (ui-components B.4 Season tabs, ui-pages B.1 "Action row"): its rounded edge cuts what is in it
//! while it grows and shrinks, and its focus outline moves with that edge. A step without a [`Motion`] is made at once.

use windows::UI::Composition::{CompositionRoundedRectangleGeometry, ShapeVisual};

use super::*;

pub(super) struct Pill {
    pub(super) visual: ContainerVisual,
    /// What the edge cuts.
    pub(super) body: ContainerVisual,
    edge: CompositionRoundedRectangleGeometry,
    outline: ShapeVisual,
    outline_edge: CompositionRoundedRectangleGeometry,
    top: f32,
    height: f32,
    /// How much larger the outline's path is than the pill.
    around: f32,
}

impl Pill {
    /// A pill up to `widest` wide; its outline is `line` thick and ends `reach` outside it.
    pub(super) fn new(
        gfx: &Graphics,
        (top, height): (f32, f32),
        widest: f32,
        (reach, line): (f32, f32),
    ) -> Result<Self> {
        let compositor = &gfx.compositor;
        let radius = height / 2.0;
        let edge = compositor.CreateRoundedRectangleGeometry()?;
        edge.SetCornerRadius(Vector2 {
            X: radius,
            Y: radius,
        })?;
        let body = compositor.CreateContainerVisual()?;
        body.SetSize(Vector2 {
            X: widest,
            Y: height,
        })?;
        body.SetClip(&compositor.CreateGeometricClipWithGeometry(&edge)?)?;
        let (outline, outline_edge) = gfx.outline_shape(
            color::PRIMARY,
            widest + 2.0 * reach,
            height + 2.0 * reach,
            radius + reach,
            line,
        )?;
        outline.SetOffset(point(-reach, -reach))?;
        let visual = compositor.CreateContainerVisual()?;
        visual.Children()?.InsertAtTop(&body)?;
        visual.Children()?.InsertAtTop(&outline)?;
        Ok(Self {
            visual,
            body,
            edge,
            outline,
            outline_edge,
            top,
            height,
            around: 2.0 * reach - line,
        })
    }

    /// Moves to its place in the row: its left edge and its width.
    pub(super) fn go(&self, motion: Option<&Motion>, (x, width): (f32, f32)) -> Result<()> {
        let edge = Vector2 {
            X: width,
            Y: self.height,
        };
        let outline = Vector2 {
            X: width + self.around,
            Y: self.height + self.around,
        };
        slide(motion, &self.visual.cast()?, (x, self.top))?;
        if let Some(motion) = motion {
            motion.resize(&self.edge, edge, timing::FOCUS)?;
            motion.resize(&self.outline_edge, outline, timing::FOCUS)
        } else {
            self.edge.SetSize(edge)?;
            self.outline_edge.SetSize(outline)
        }
    }

    pub(super) fn outline(&self, motion: Option<&Motion>, shown: bool) -> Result<()> {
        fade(motion, &self.outline.cast()?, if shown { 1.0 } else { 0.0 })
    }
}

/// `visual` to `x` in its row, at `y`.
pub(super) fn slide(motion: Option<&Motion>, visual: &Visual, (x, y): (f32, f32)) -> Result<()> {
    match motion {
        Some(motion) => motion.slide_x(visual, x, timing::FOCUS),
        None => visual.SetOffset(point(x, y)),
    }
}

/// `visual` to `opacity`.
pub(super) fn fade(motion: Option<&Motion>, visual: &Visual, opacity: f32) -> Result<()> {
    match motion {
        Some(motion) => motion.fade(visual, opacity, timing::FOCUS),
        None => visual.SetOpacity(opacity),
    }
}
