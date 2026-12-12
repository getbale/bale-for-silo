//! A host's laid-out XAML drawn as pieces (the shell's Library and For You menus, rust-shell round C): rounded boxes,
//! lines of text and filled paths, each at the place, colour and weight the host read off its own elements, in the
//! order they paint. The host keeps every decision, focus, keys and actions; this draws what it is told and nothing
//! else. A piece may carry a clip (a scrolled list's viewport).
//!
//! Cost: nothing per frame; a `set` that changed anything draws again (a menu is a few dozen pieces).

use windows::UI::Composition::{Compositor, ContainerVisual, Visual};
use windows_core::{Interface, Result};

use super::gfx::{Drawn, Graphics};
use super::text::{Font, Text};
use crate::log;

super::slot::page_slot!(PiecesView);

/// Inter's ascent and descent (ui-tokens.yaml tokens.inter), as the text engine has them.
const ASCENT: f32 = 1984.0 / 2048.0;
const DESCENT: f32 = 494.0 / 2048.0;

/// `[x, y, width, height]` in epx.
pub type Rect = [f32; 4];

#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    Box {
        rect: Rect,
        radius: f32,
        fill: u32,
        stroke: u32,
        line: f32,
        /// The bottom colours of a top-to-bottom gradient fill and stroke (a panel's chrome); none when solid.
        fill_end: Option<u32>,
        stroke_end: Option<u32>,
        clip: Option<Rect>,
    },
    Text {
        text: String,
        /// The text's box; its height is its line.
        rect: Rect,
        size: f32,
        color: u32,
        weight: u16,
        /// How far right the text may run (its container's inner edge): letter-spaced captions are wider than the
        /// box XAML reports for them.
        right: f32,
        /// A system family (an icon font) or empty for Inter.
        family: String,
        spacing: f32,
        clip: Option<Rect>,
    },
    /// Path data on a 24-unit grid, filled, scaled to `rect`.
    Path {
        data: String,
        rect: Rect,
        color: u32,
        clip: Option<Rect>,
    },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Content {
    pub pieces: Vec<Piece>,
}

fn font(family: &str, weight: u16) -> Font {
    match family {
        "Segoe MDL2 Assets" => Font::System("Segoe MDL2 Assets", weight),
        "Segoe Fluent Icons" => Font::System("Segoe Fluent Icons", weight),
        _ => match weight {
            0..=450 => Font::Regular,
            451..=550 => Font::Medium,
            551..=650 => Font::Semibold,
            _ => Font::Bold,
        },
    }
}

pub struct PiecesView {
    gfx: Graphics,
    root: ContainerVisual,
    window: (f32, f32),
    scale: f32,
    content: Content,
    drawn: Vec<Drawn>,
}

impl PiecesView {
    pub fn new(
        compositor: &Compositor,
        root: &ContainerVisual,
        window: (f32, f32),
        scale: f32,
        fonts: &std::path::Path,
    ) -> Result<Self> {
        Ok(Self {
            gfx: Graphics::new(compositor, fonts)?,
            root: root.clone(),
            window,
            scale,
            content: Content::default(),
            drawn: Vec::new(),
        })
    }

    pub fn set(&mut self, content: Content) -> Result<()> {
        if content == self.content {
            return Ok(());
        }
        self.content = content;
        self.draw()
    }

    pub fn resize(&mut self, window: (f32, f32), scale: f32) -> Result<()> {
        if window != self.window || scale != self.scale {
            self.window = window;
            self.scale = scale;
            self.draw()?;
        }
        Ok(())
    }

    pub fn recover(&mut self) {
        if self.gfx.is_lost() {
            log::write("graphics device lost: rebuilding the menu pieces");
            if self.gfx.recreate_device().is_ok() {
                let _ = self.draw();
            }
        }
    }

    pub fn count(&self) -> usize {
        self.content.pieces.len()
    }

    /// Clips `visual` (at `at`, `size` pixels) to `clip`; false when nothing of it is inside.
    fn clip(
        &self,
        visual: &Visual,
        at: (f32, f32),
        size: (f32, f32),
        clip: Option<Rect>,
    ) -> Result<bool> {
        let Some([x, y, w, h]) = clip else {
            return Ok(true);
        };
        let s = self.scale;
        let (left, top, right, bottom) = (x * s, y * s, (x + w) * s, (y + h) * s);
        let insets = (
            (left - at.0).max(0.0),
            (top - at.1).max(0.0),
            (at.0 + size.0 - right).max(0.0),
            (at.1 + size.1 - bottom).max(0.0),
        );
        if insets.0 + insets.2 >= size.0 || insets.1 + insets.3 >= size.1 {
            return Ok(false);
        }
        if insets != (0.0, 0.0, 0.0, 0.0) {
            let inset = self
                .gfx
                .compositor
                .CreateInsetClipWithInsets(insets.0, insets.1, insets.2, insets.3)?;
            visual.SetClip(&inset)?;
        }
        Ok(true)
    }

    fn draw(&mut self) -> Result<()> {
        let children = self.root.Children()?;
        children.RemoveAll()?;
        self.drawn.clear();
        let scale = self.scale;
        let px = |v: f32| (v * scale).round();
        let mut drawn = Vec::new();
        for piece in &self.content.pieces.clone() {
            match piece {
                Piece::Box {
                    rect: [x, y, w, h],
                    radius,
                    fill,
                    stroke,
                    line,
                    fill_end,
                    stroke_end,
                    clip,
                } => {
                    let (w, h) = (px(*w), px(*h));
                    if w < 1.0 || h < 1.0 {
                        continue;
                    }
                    let at = (px(*x), px(*y));
                    if fill_end.is_none() && stroke_end.is_none() {
                        let shape = self.gfx.draw_box(
                            (w, h),
                            radius * scale,
                            *fill,
                            (*stroke, line * scale),
                        )?;
                        shape.place(at.0, at.1)?;
                        let visual: Visual = shape.visual.cast()?;
                        if self.clip(&visual, at, (w, h), *clip)? {
                            children.InsertAtTop(&shape.visual)?;
                            drawn.push(shape);
                        }
                        continue;
                    }
                    // A gradient chrome: the stroke's gradient over the whole box, the fill's inside it (as XAML's
                    // Border paints its background inside its border).
                    let radius = radius * scale;
                    let line = if *stroke >> 24 == 0 && stroke_end.is_none_or(|c| c >> 24 == 0) {
                        0.0
                    } else {
                        (line * scale).max(1.0).round()
                    };
                    let group = self.gfx.compositor.CreateContainerVisual()?;
                    group.SetOffset(super::gfx::point(at.0, at.1))?;
                    group.SetSize(windows_numerics::Vector2 { X: w, Y: h })?;
                    if line > 0.0 {
                        let edge = self.gfx.gradient(
                            &[(0.0, *stroke), (1.0, stroke_end.unwrap_or(*stroke))],
                            true,
                            w,
                            h,
                        )?;
                        edge.SetClip(&self.gfx.rounded_clip(w, h, radius)?)?;
                        group.Children()?.InsertAtTop(&edge)?;
                    }
                    let (iw, ih) = (w - 2.0 * line, h - 2.0 * line);
                    if iw >= 1.0 && ih >= 1.0 {
                        let body = self.gfx.gradient(
                            &[(0.0, *fill), (1.0, fill_end.unwrap_or(*fill))],
                            true,
                            iw,
                            ih,
                        )?;
                        body.SetOffset(super::gfx::point(line, line))?;
                        body.SetClip(&self.gfx.rounded_clip(iw, ih, (radius - line).max(0.0))?)?;
                        group.Children()?.InsertAtTop(&body)?;
                    }
                    let visual: Visual = group.cast()?;
                    if self.clip(&visual, at, (w, h), *clip)? {
                        children.InsertAtTop(&group)?;
                    }
                }
                Piece::Text {
                    text,
                    rect: [x, y, w, h],
                    size,
                    color,
                    weight,
                    right,
                    family,
                    spacing,
                    clip,
                } => {
                    if text.is_empty() {
                        continue;
                    }
                    let line = px(*h);
                    let size = size * scale;
                    let label = self.gfx.text(&Text {
                        text,
                        font: font(family, *weight),
                        size,
                        line,
                        color: *color,
                        max_width: (px(*right) - px(*x)).max(px(*w) + 1.0),
                        max_lines: 1,
                        spacing: spacing * scale,
                    })?;
                    // As the profile menu: the baseline where XAML's line box puts it, rounded to whole pixels.
                    let xaml = line * ASCENT / (ASCENT + DESCENT);
                    let engine = ((line + (ASCENT - DESCENT) * size) / 2.0).round();
                    let top = (y * scale + xaml).round() - engine;
                    label.place(px(*x), top)?;
                    let visual: Visual = label.visual.cast()?;
                    let [rx, ry, rw, rh] = label.rect()?;
                    if self.clip(&visual, (rx, ry), (rw, rh), *clip)? {
                        children.InsertAtTop(&label.visual)?;
                        drawn.push(label);
                    }
                }
                Piece::Path {
                    data,
                    rect: [x, y, w, _],
                    color,
                    clip,
                } => {
                    let side = px(*w);
                    if side < 1.0 {
                        continue;
                    }
                    let shape = self.gfx.path_fill(data, side, *color)?;
                    shape.place(px(*x), px(*y))?;
                    let visual: Visual = shape.visual.cast()?;
                    if self.clip(&visual, (px(*x), px(*y)), (side, side), *clip)? {
                        children.InsertAtTop(&shape.visual)?;
                        drawn.push(shape);
                    }
                }
            }
        }
        self.drawn = drawn;
        Ok(())
    }
}
