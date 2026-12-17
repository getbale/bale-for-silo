//! The shell's Library and For You menus (rust-shell step 3), drawn from the host's model: `crate::cascade` lays them
//! out, this draws the panels' shadows, chrome, rows and glyphs, and runs the 120 ms open and close (opacity 0 to 1,
//! scale 0.96 to 1 around the tab, ease-out; the XAML menus' TopMenuPanelMotion, gone since step 4b-2) as composition
//! animations. The host keeps focus, keys and actions (the menus' row data); it sends the model again on every change.
//!
//! Cost: nothing per frame; a `set` that changed the layout draws again (a menu is a few dozen pieces).

use windows::UI::Composition::{Compositor, ContainerVisual, Visual};
use windows_core::{Interface, Result};
use windows_numerics::Vector3;

use super::gfx::{Drawn, Graphics, Shade};
use super::motion::Motion;
use super::text::{Font, Text};
use crate::cascade::{self, Laid, Menu, Model, Panel, Scroll};
use crate::log;

pub use crate::cascade::{Piece, Rect};

super::slot::page_slot!(PiecesView);

/// Inter's ascent and descent (ui-tokens.yaml tokens.inter), as the text engine has them.
const ASCENT: f32 = 1984.0 / 2048.0;
const DESCENT: f32 = 494.0 / 2048.0;

/// The menus' motion (TVMainTabView.swift:805-822, SiloTheme.swift:243,247): 120 ms, resting scale 0.96.
const MOTION_MS: u64 = 120;
const RESTING: f32 = 0.96;

/// SkylinePanel's two shadows (TvSkylinePanelChrome.kt): black at 35 % blur 8 down 2, at 55 % blur 32 down 8.
const SHADES: [(f32, f32, f32); 2] = [(0.35, 8.0, 2.0), (0.55, 32.0, 8.0)];

/// What the host sends: the model, whether the menu is open, and whether animations are on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Content {
    pub model: Model,
    pub open: bool,
    pub animate: bool,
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
    /// Everything drawn, under the open and close motion.
    motion: ContainerVisual,
    moves: Motion,
    window: (f32, f32),
    scale: f32,
    content: Content,
    scroll: Scroll,
    laid: Vec<Piece>,
    panels: Vec<Panel>,
    drawn: Vec<Drawn>,
    /// Which menu is on screen (its kind and left): another one opens from the resting state.
    shown: Option<(u8, u32)>,
}

impl PiecesView {
    pub fn new(
        compositor: &Compositor,
        root: &ContainerVisual,
        window: (f32, f32),
        scale: f32,
        fonts: &std::path::Path,
    ) -> Result<Self> {
        let motion = compositor.CreateContainerVisual()?;
        motion.SetOpacity(0.0)?;
        root.Children()?.InsertAtTop(&motion)?;
        Ok(Self {
            gfx: Graphics::new(compositor, fonts)?,
            motion,
            moves: Motion::new(compositor)?,
            window,
            scale,
            content: Content::default(),
            scroll: Scroll::default(),
            laid: Vec::new(),
            panels: Vec::new(),
            drawn: Vec::new(),
            shown: None,
        })
    }

    pub fn set(&mut self, content: Content) -> Result<()> {
        if content == self.content {
            return Ok(());
        }
        let was_open = self.content.open;
        self.content = content;
        let model = self.content.model.clone();
        let key = match model.menu {
            Menu::None => None,
            Menu::Library { .. } => Some((1, model.left.to_bits())),
            Menu::ForYou { .. } => Some((2, model.left.to_bits())),
        };
        if !self.content.open || key.is_none() {
            // Closing: the last menu stays drawn while it fades out; the next open centres its list again.
            self.scroll = Scroll::default();
            if was_open {
                self.run(0.0, RESTING)?;
            }
            return Ok(());
        }
        let Laid { panels, pieces } = cascade::layout(&model, &mut self.scroll);
        if pieces != self.laid || panels != self.panels {
            self.laid = pieces;
            self.panels = panels;
            self.draw()?;
        }
        let s = self.scale;
        self.motion.SetCenterPoint(Vector3 {
            X: ((model.left + model.center_x) * s).round(),
            Y: (model.top * s).round(),
            Z: 0.0,
        })?;
        if !was_open || key != self.shown {
            if key != self.shown {
                // A new menu starts from rest (TopMenuPanelMotion's restart); a reopened one from where it is.
                self.motion
                    .StopAnimation(&windows_core::HSTRING::from("Opacity"))?;
                self.motion
                    .StopAnimation(&windows_core::HSTRING::from("Scale.X"))?;
                self.motion
                    .StopAnimation(&windows_core::HSTRING::from("Scale.Y"))?;
                self.motion.SetOpacity(0.0)?;
                self.motion.SetScale(Vector3 {
                    X: RESTING,
                    Y: RESTING,
                    Z: 1.0,
                })?;
            }
            self.shown = key;
            self.run(1.0, 1.0)?;
        }
        Ok(())
    }

    /// The motion to `opacity` and `scale`: animated, or at once when animations are off.
    fn run(&self, opacity: f32, scale: f32) -> Result<()> {
        let visual: Visual = self.motion.cast()?;
        let ms = if self.content.animate { MOTION_MS } else { 0 };
        self.moves.fade(&visual, opacity, ms)?;
        self.moves.scale_to(&visual, scale, ms)
    }

    /// The focused row and the row count, for the stats.
    pub fn rows(&self) -> (usize, Option<(usize, usize)>) {
        let count = match &self.content.model.menu {
            Menu::None => 0,
            Menu::Library {
                libraries,
                sections,
                ..
            } => libraries.len() + sections.len(),
            Menu::ForYou { rows, .. } => rows.len(),
        };
        (count, self.content.model.focus)
    }

    pub fn resize(&mut self, window: (f32, f32), scale: f32) -> Result<()> {
        if window != self.window || scale != self.scale {
            self.window = window;
            self.scale = scale;
            self.draw()?;
        }
        Ok(())
    }

    /// The slot's drawing surfaces and shadows, for the stats.
    pub fn memory(&self) -> super::system::Memory {
        self.gfx.memory()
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
        self.laid.len()
    }

    fn draw(&mut self) -> Result<()> {
        let children = self.motion.Children()?;
        children.RemoveAll()?;
        self.drawn.clear();
        // SkylinePanel: the shadows under each panel, cast by a mask inset 1 epx under its fill.
        let shades = SHADES.map(|(opacity, blur, y)| Shade {
            color: 0,
            opacity,
            blur,
            y,
        });
        self.drawn = draw(
            &self.gfx,
            &children,
            self.scale,
            (&self.panels, &shades, 1.0),
            &self.laid,
        )?;
        Ok(())
    }
}

/// Clips `visual` (at `at`, `size` pixels) to `clip`; false when nothing of it is inside.
fn clip_to(
    gfx: &Graphics,
    s: f32,
    visual: &Visual,
    at: (f32, f32),
    size: (f32, f32),
    clip: Option<Rect>,
) -> Result<bool> {
    let Some([x, y, w, h]) = clip else {
        return Ok(true);
    };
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
        let inset = gfx
            .compositor
            .CreateInsetClipWithInsets(insets.0, insets.1, insets.2, insets.3)?;
        visual.SetClip(&inset)?;
    }
    Ok(true)
}

/// Draws `pieces` into `children` at `scale` (pixels per epx), over the panels' shadows: each `shades` entry (blur and
/// offset in epx) cast by a mask `inset` epx inside its panel. Shared by the menus' slots.
pub(super) fn draw(
    gfx: &Graphics,
    children: &windows::UI::Composition::VisualCollection,
    scale: f32,
    (panels, shades, inset): (&[Panel], &[Shade], f32),
    pieces: &[Piece],
) -> Result<Vec<Drawn>> {
    {
        let px = |v: f32| (v * scale).round();
        let mut drawn = Vec::new();
        for panel in panels {
            let [x, y, w, h] = panel.rect;
            let (w, h) = (w - 2.0 * inset, h - 2.0 * inset);
            if w < 1.0 || h < 1.0 || shades.is_empty() {
                continue;
            }
            let (layer, mask) = gfx.panel_shadow((w, h), panel.radius, scale, shades)?;
            layer.SetOffset(super::gfx::point(px(x + inset), px(y + inset)))?;
            children.InsertAtTop(&layer)?;
            drawn.push(mask);
        }
        for piece in pieces {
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
                    if fill_end.is_none()
                        && stroke_end.is_none()
                        && (*line <= 0.0 || *stroke >> 24 == 0)
                    {
                        // A solid pill or surface: a colour sprite cut round, no drawing surface.
                        let sprite = gfx.fill(*fill, w, h)?;
                        sprite.SetClip(&gfx.rounded_clip(w, h, radius * scale)?)?;
                        let holder = gfx.compositor.CreateContainerVisual()?;
                        holder.SetOffset(super::gfx::point(at.0, at.1))?;
                        holder.SetSize(windows_numerics::Vector2 { X: w, Y: h })?;
                        holder.Children()?.InsertAtTop(&sprite)?;
                        let visual: Visual = holder.cast()?;
                        if clip_to(gfx, scale, &visual, at, (w, h), *clip)? {
                            children.InsertAtTop(&holder)?;
                        }
                        continue;
                    }
                    if fill_end.is_none() && stroke_end.is_none() {
                        let shape =
                            gfx.draw_box((w, h), radius * scale, *fill, (*stroke, line * scale))?;
                        shape.place(at.0, at.1)?;
                        let visual: Visual = shape.visual.cast()?;
                        if clip_to(gfx, scale, &visual, at, (w, h), *clip)? {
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
                    let group = gfx.compositor.CreateContainerVisual()?;
                    group.SetOffset(super::gfx::point(at.0, at.1))?;
                    group.SetSize(windows_numerics::Vector2 { X: w, Y: h })?;
                    if line > 0.0 {
                        let edge = gfx.gradient(
                            &[(0.0, *stroke), (1.0, stroke_end.unwrap_or(*stroke))],
                            true,
                            w,
                            h,
                        )?;
                        edge.SetClip(&gfx.rounded_clip(w, h, radius)?)?;
                        group.Children()?.InsertAtTop(&edge)?;
                    }
                    let (iw, ih) = (w - 2.0 * line, h - 2.0 * line);
                    if iw >= 1.0 && ih >= 1.0 {
                        let body = gfx.gradient(
                            &[(0.0, *fill), (1.0, fill_end.unwrap_or(*fill))],
                            true,
                            iw,
                            ih,
                        )?;
                        body.SetOffset(super::gfx::point(line, line))?;
                        body.SetClip(&gfx.rounded_clip(iw, ih, (radius - line).max(0.0))?)?;
                        group.Children()?.InsertAtTop(&body)?;
                    }
                    let visual: Visual = group.cast()?;
                    if clip_to(gfx, scale, &visual, at, (w, h), *clip)? {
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
                    let label = gfx.text(&Text {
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
                    if clip_to(gfx, scale, &visual, (rx, ry), (rw, rh), *clip)? {
                        children.InsertAtTop(&label.visual)?;
                        drawn.push(label);
                    }
                }
                Piece::Glyph {
                    text,
                    family,
                    size,
                    weight,
                    center: [cx, cy],
                    color,
                    clip,
                } => {
                    if text.is_empty() {
                        continue;
                    }
                    let size = size * scale;
                    let label = gfx.text(&Text {
                        text,
                        font: font(family, *weight),
                        size,
                        line: size.ceil(),
                        color: *color,
                        max_width: size * 4.0,
                        max_lines: 1,
                        spacing: 0.0,
                    })?;
                    // A FontIcon centres its glyph's box on its own.
                    let [_, _, w, h] = label.rect()?;
                    let at = (
                        (cx * scale - w / 2.0).round(),
                        (cy * scale - h / 2.0).round(),
                    );
                    label.place(at.0, at.1)?;
                    let visual: Visual = label.visual.cast()?;
                    let [rx, ry, rw, rh] = label.rect()?;
                    if clip_to(gfx, scale, &visual, (rx, ry), (rw, rh), *clip)? {
                        children.InsertAtTop(&label.visual)?;
                        drawn.push(label);
                    }
                }
                Piece::Icon {
                    icon,
                    rect: [x, y, w, _],
                    color,
                } => {
                    let shape = gfx.icon(*icon, px(*w), *color)?;
                    shape.place(px(*x), px(*y))?;
                    children.InsertAtTop(&shape.visual)?;
                    drawn.push(shape);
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
                    let shape = gfx.path_fill(data, side, *color)?;
                    shape.place(px(*x), px(*y))?;
                    let visual: Visual = shape.visual.cast()?;
                    if clip_to(gfx, scale, &visual, (px(*x), px(*y)), (side, side), *clip)? {
                        children.InsertAtTop(&shape.visual)?;
                        drawn.push(shape);
                    }
                }
            }
        }
        Ok(drawn)
    }
}
