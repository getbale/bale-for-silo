//! Parts of a XAML overlay drawn by Rust from the host's measured snapshot: boxes, text and a countdown fill, placed in
//! epx from the host's top left. The player's skip pill, buffering pill and Up Next card use it (PlayerPage.RustV2.cs
//! reads each XAML element's place, colours and text, which stay laid out and keep focus and actions).
//!
//! Cost: a part is drawn only when its pieces change (a focus move, a new text). A countdown fill is one composition
//! animation started with its duration: nothing is sent or drawn per tick, and a redraw of the part's other pieces
//! (a focus move) keeps the running fill, only changing its colour.

use std::path::PathBuf;
use std::time::Duration;

use windows::UI::Composition::{
    CompositionColorBrush, CompositionRoundedRectangleGeometry, ContainerVisual, InsetClip, Visual,
};
use windows_core::{HSTRING, Interface, Result};
use windows_numerics::Vector2;

use super::gfx::{Drawn, Graphics, argb, point};
use super::pictures::{Fit, Loader};
use super::text::{Font, Text};

/// One piece of a part, in epx.
#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    SkipLift {
        y: f32,
        animate: bool,
    },
    ArtworkText,
    StartShade([f32; 4]),
    Fade(f32),
    LoadingBar {
        rect: [f32; 4],
        animate: bool,
        timeline: bool,
    },
    BufferShade([f32; 4]),
    SkipChip {
        rect: [f32; 4],
        change: String,
        landing: String,
    },
    TransportShade([f32; 4]),
    /// A rounded box with an optional border inside its edge (a XAML Border).
    Box {
        rect: [f32; 4],
        radius: f32,
        fill: u32,
        border: u32,
        border_width: f32,
    },
    /// Text in its XAML box: `weight` 400 to 700; `centered` lines are centred on the widest.
    Text {
        rect: [f32; 4],
        text: String,
        weight: u16,
        size: f32,
        line: f32,
        color: u32,
        lines: u32,
        centered: bool,
        right: bool,
        system_font: Option<String>,
        spacing: f32,
        /// XAML laid out this tracked line without ellipsizing.
        fits_in_xaml: bool,
    },
    Clip([f32; 4]),
    Fill(Fill),
    Picture {
        rect: [f32; 4],
        radius: f32,
        path: PathBuf,
        blur: f32,
        logo: bool,
    },
}

/// A countdown fill: from `from` to `to` (0 to 1 of the box's width) over `ms`, linear; `ms` 0 holds it at `from`.
/// `grow`: a rounded box as wide as the fill (a XAML Border whose width is the fill); else the box clipped from the
/// left to the fill's width (a capsule's fill clipped to its shape).
#[derive(Clone, Debug, PartialEq)]
pub struct Fill {
    pub rect: [f32; 4],
    pub radius: f32,
    pub color: u32,
    pub grow: bool,
    pub from: f32,
    pub to: f32,
    pub ms: f32,
}

impl Fill {
    /// The same countdown, whatever its colour.
    fn same_run(&self, other: &Fill) -> bool {
        Fill {
            color: 0,
            ..self.clone()
        } == Fill {
            color: 0,
            ..other.clone()
        }
    }
}

struct LiveFill {
    spec: Fill,
    visual: Visual,
    brush: CompositionColorBrush,
    // Kept alive with the animation that drives them.
    _geometry: Option<CompositionRoundedRectangleGeometry>,
    _inset: Option<InsetClip>,
}

/// One drawn part: its own container in the overlay, redrawn only when its pieces change.
pub struct Part {
    container: ContainerVisual,
    pieces: Vec<Piece>,
    drawn: Vec<Drawn>,
    fill: Option<LiveFill>,
    picture: Option<OverlayPicture>,
    loader: Option<Loader>,
}

/// An independent, passive surface using the same pieces as the player chrome.
pub struct Surface {
    gfx: Graphics,
    part: Part,
    scale: f32,
}

impl Surface {
    pub fn new(
        compositor: &windows::UI::Composition::Compositor,
        root: &ContainerVisual,
        fonts: &std::path::Path,
    ) -> Result<Self> {
        let gfx = Graphics::new(compositor, fonts)?;
        let part = Part::new(&gfx, root)?;
        Ok(Self {
            gfx,
            part,
            scale: 0.0,
        })
    }

    pub fn set_error(
        &mut self,
        window: (f32, f32),
        message: &str,
        retry: &str,
        focused: bool,
    ) -> Result<()> {
        let layout = crate::layout::Layout::new(crate::layout::XBOX);
        let scale = crate::layout::scale_for(window, &crate::layout::XBOX);
        self.part.reset()?;
        self.part.drawn = super::grid::draw_error(
            &self.gfx,
            &self.part.container.Children()?,
            (
                window.0,
                ((window.1 - (layout.heading.line * scale).round()) / 2.0).round(),
            ),
            (&layout, scale),
            message,
            focused.then_some(0),
            [retry],
        )?;
        Ok(())
    }

    /// `text`'s width in pixels, for a surface whose boxes follow it.
    pub fn advance(&self, text: &Text) -> Result<f32> {
        self.gfx.advance(text)
    }

    pub fn set(&mut self, scale: f32, pieces: Vec<Piece>) -> Result<()> {
        if self.scale != scale {
            self.part.reset()?;
            self.scale = scale;
        }
        self.part.set(&self.gfx, pieces, scale)
    }
}

struct OverlayPicture {
    path: PathBuf,
    size: (u32, u32),
    request: u64,
    slot: windows::UI::Composition::SpriteVisual,
    drawn: Option<Drawn>,
    logo: bool,
    failed: bool,
}

impl Part {
    pub fn clear_picture(&mut self) {
        self.picture = None;
        self.loader = None;
    }

    pub fn show_pictures(&mut self, gfx: &Graphics) -> Result<()> {
        while let Some((id, result)) = self.loader.as_ref().and_then(Loader::take_finished) {
            if let Some(picture) = self.picture.as_mut().filter(|p| p.request == id) {
                match result {
                    Ok(pixels) => {
                        if picture.logo {
                            let size = Vector2 {
                                X: pixels.width as f32,
                                Y: pixels.height as f32,
                            };
                            picture.slot.SetSize(size)?;
                            picture.slot.SetOffset(point(
                                picture.slot.Offset()?.X,
                                picture.slot.Offset()?.Y + picture.size.1 as f32 - size.Y,
                            ))?;
                        }
                        let drawn = gfx.picture(&pixels)?;
                        picture.slot.SetBrush(&drawn.visual.Brush()?)?;
                        picture.drawn = Some(drawn);
                    }
                    Err(error) => {
                        crate::log::write(&format!("overlay picture: {error}"));
                        if picture.logo {
                            picture.failed = true;
                            for fallback in &self.drawn {
                                fallback.visual.SetIsVisible(true)?;
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }

    pub fn enable_pictures(&mut self, notify: impl Fn() + Send + Sync + 'static) -> Result<()> {
        if self.loader.is_none() {
            self.loader = Some(Loader::new(notify).map_err(|error| {
                windows_core::Error::new(windows::Win32::Foundation::E_FAIL, error.to_string())
            })?);
        }
        Ok(())
    }

    pub fn new(gfx: &Graphics, parent: &ContainerVisual) -> Result<Self> {
        let container = gfx.compositor.CreateContainerVisual()?;
        parent.Children()?.InsertAtTop(&container)?;
        Ok(Self {
            container,
            pieces: Vec::new(),
            drawn: Vec::new(),
            fill: None,
            picture: None,
            loader: None,
        })
    }

    /// Forgets what was drawn (a lost device) and returns the pieces, for `set` to draw them again.
    pub fn reset(&mut self) -> Result<Vec<Piece>> {
        self.container.Children()?.RemoveAll()?;
        self.drawn.clear();
        self.fill = None;
        Ok(std::mem::take(&mut self.pieces))
    }

    pub fn picture_loaded(&self) -> bool {
        self.picture
            .as_ref()
            .is_some_and(|picture| picture.drawn.is_some())
    }

    pub fn is_empty(&self) -> bool {
        self.pieces.is_empty()
    }

    /// Draws `pieces` at `scale` pixels per epx; nothing when they are what is drawn.
    pub fn set(&mut self, gfx: &Graphics, pieces: Vec<Piece>, scale: f32) -> Result<()> {
        if pieces == self.pieces {
            return Ok(());
        }
        let lift = |items: &[Piece]| {
            items.iter().find_map(|p| match p {
                Piece::SkipLift { y, animate } => Some((*y, *animate)),
                _ => None,
            })
        };
        if let Some((y, animate)) = lift(&pieces) {
            let old = lift(&self.pieces);
            if old != Some((y, animate)) {
                let visual = self.container.cast::<Visual>()?;
                let motion = super::motion::Motion::new(&gfx.compositor)?;
                if animate && old.is_some() {
                    motion.slide_y(&visual, y * scale, 220)?;
                } else {
                    visual.SetOffset(point(0., y * scale))?;
                    visual.SetOpacity(if animate { 0. } else { 1. })?;
                    if animate {
                        motion.fade(&visual, 1., 200)?;
                    }
                }
            }
        }
        let shadow = pieces
            .iter()
            .any(|p| matches!(p, Piece::ArtworkText))
            .then(|| {
                super::landing::art_shades(&crate::layout::Layout::new(crate::layout::XBOX), scale)
            });
        let fade = |items: &[Piece]| {
            items.iter().find_map(|p| {
                if let Piece::Fade(ms) = p {
                    Some(*ms)
                } else {
                    None
                }
            })
        };
        if fade(&pieces) != fade(&self.pieces) {
            let opacity = HSTRING::from("Opacity");
            self.container.StopAnimation(&opacity)?;
            self.container.SetOpacity(1.)?;
            if let Some(ms) = fade(&pieces) {
                let run = gfx.compositor.CreateScalarKeyFrameAnimation()?;
                run.InsertKeyFrame(0., 1.)?;
                run.InsertKeyFrame(1., 0.)?;
                run.SetDuration(Duration::from_secs_f32(ms / 1000.).into())?;
                self.container.StartAnimation(&opacity, &run)?;
            }
        }
        let mut children = self.container.Children()?;
        children.RemoveAll()?;
        self.drawn.clear();
        let px = |v: f32| (v * scale).round();
        let wanted = pieces.iter().find_map(|p| match p {
            Piece::Fill(fill) => Some(fill.clone()),
            _ => None,
        });
        match (&mut self.fill, &wanted) {
            (Some(live), Some(spec)) if live.spec.same_run(spec) => {
                if live.spec.color != spec.color {
                    live.brush.SetColor(argb(spec.color))?;
                    live.spec.color = spec.color;
                }
            }
            (_, Some(spec)) => self.fill = Some(start_fill(gfx, spec, scale)?),
            (_, None) => self.fill = None,
        }
        if !pieces
            .iter()
            .any(|piece| matches!(piece, Piece::Picture { .. }))
        {
            self.clear_picture();
        }
        for piece in &pieces {
            match piece {
                Piece::Fade(_) | Piece::SkipLift { .. } | Piece::ArtworkText => {}
                Piece::StartShade(rect) => {
                    let shade = gfx.gradient(
                        &[(0., 0x7300_0000), (0.55, 0x8c00_0000), (1., 0xd900_0000)],
                        true,
                        px(rect[2]),
                        px(rect[3]),
                    )?;
                    children.InsertAtTop(&shade)?;
                }
                Piece::BufferShade(rect) => {
                    let shade = gfx.gradient(
                        &[(0., 0), (1., 0x8c00_0000)],
                        true,
                        px(rect[2]),
                        px(rect[3]),
                    )?;
                    shade.SetOffset(point(px(rect[0]), px(rect[1])))?;
                    children.InsertAtTop(&shade)?;
                }
                Piece::LoadingBar { rect, animate, .. } => {
                    let (w, h) = (px(rect[2]), px(rect[3]).max(1.));
                    let track = gfx.fill(0x33ff_ffff, w, h)?;
                    track.SetOffset(point(px(rect[0]), px(rect[1])))?;
                    track.SetClip(&gfx.rounded_clip(w, h, h / 2.)?)?;
                    let segment = gfx.fill(0xffed_eded, w * 0.3, h)?;
                    segment.SetClip(&gfx.rounded_clip(w * 0.3, h, h / 2.)?)?;
                    track.Children()?.InsertAtTop(&segment)?;
                    children.InsertAtTop(&track)?;
                    if *animate {
                        let run = gfx.compositor.CreateScalarKeyFrameAnimation()?;
                        let ease = gfx.compositor.CreateCubicBezierEasingFunction(
                            Vector2 { X: 0.37, Y: 0. },
                            Vector2 { X: 0.63, Y: 1. },
                        )?;
                        run.InsertKeyFrame(0., -w * 0.3)?;
                        run.InsertKeyFrameWithEasingFunction(1., w, &ease)?;
                        run.SetDuration(Duration::from_millis(1400).into())?;
                        run.SetIterationBehavior(
                            windows::UI::Composition::AnimationIterationBehavior::Forever,
                        )?;
                        segment.StartAnimation(&HSTRING::from("Offset.X"), &run)?;
                    }
                }
                Piece::TransportShade(rect) => {
                    let shade = gfx.gradient(
                        &[(0., 0), (0.56, 0x8c00_0000), (1., 0xdb00_0000)],
                        true,
                        px(rect[2]),
                        px(rect[3]),
                    )?;
                    shade.SetOffset(point(px(rect[0]), px(rect[1])))?;
                    children.InsertAtTop(&shade)?;
                }
                Piece::SkipChip {
                    rect,
                    change,
                    landing,
                } => {
                    let label = |text: &str, font, size, color, max_width: f32| {
                        gfx.text(&Text {
                            text,
                            font,
                            size: size * scale,
                            line: px(24.),
                            color,
                            max_width: max_width.max(1.),
                            max_lines: 1,
                            spacing: 0.,
                        })
                    };
                    let time = label(landing, Font::Semibold, 13.76, 0xbfff_ffff, px(rect[2]))?;
                    let delta = label(
                        change,
                        Font::Black,
                        18.92,
                        0xffff_ffff,
                        px(rect[2] - 37.) - time.rect()?[2],
                    )?;
                    let width = delta.rect()?[2] + time.rect()?[2] + px(37.);
                    let x = px(rect[0]) + (px(rect[2]) - width) / 2.;
                    let y = px(rect[1]);
                    let chip = gfx.fill(0x6b00_0000, width, px(40.))?;
                    chip.SetClip(&gfx.rounded_clip(width, px(40.), px(20.))?)?;
                    chip.SetOffset(point(x, y))?;
                    children.InsertAtTop(&chip)?;
                    delta.place(x + px(14.), y + px(8.))?;
                    time.place(x + px(23.) + delta.rect()?[2], y + px(8.))?;
                    children.InsertAtTop(&delta.visual)?;
                    children.InsertAtTop(&time.visual)?;
                    self.drawn.extend([delta, time]);
                }
                Piece::Box {
                    rect,
                    radius,
                    fill,
                    border,
                    border_width,
                } => {
                    let (w, h) = (px(rect[2]), px(rect[3]));
                    if w < 1.0 || h < 1.0 {
                        continue;
                    }
                    let r = px(*radius).min(w / 2.0).min(h / 2.0);
                    if fill >> 24 != 0 {
                        let visual = gfx.fill(*fill, w, h)?;
                        if r > 0.0 {
                            visual.SetClip(&gfx.rounded_clip(w, h, r)?)?;
                        }
                        visual.SetOffset(point(px(rect[0]), px(rect[1])))?;
                        children.InsertAtTop(&visual)?;
                    }
                    if border >> 24 != 0 && *border_width > 0.0 {
                        let line = (border_width * scale).max(1.0);
                        let ring = gfx.outline_in(*border, w, h, r.max(line / 2.0), line)?;
                        ring.SetOffset(point(px(rect[0]), px(rect[1])))?;
                        children.InsertAtTop(&ring)?;
                    }
                }
                Piece::Text {
                    rect,
                    text,
                    weight,
                    size,
                    line,
                    color,
                    lines,
                    centered,
                    right,
                    system_font,
                    spacing,
                    fits_in_xaml,
                } => {
                    if text.is_empty() {
                        continue;
                    }
                    let font = match system_font {
                        Some(family) if family == "XamlAutoFontFamily" => {
                            Font::System("Segoe UI", *weight)
                        }
                        Some(family) => Font::System(family.as_str(), *weight),
                        None => match weight {
                            0..=450 => Font::Regular,
                            451..=550 => Font::Medium,
                            551..=650 => Font::Semibold,
                            _ => Font::Bold,
                        },
                    };
                    let mut style = Text {
                        text,
                        font,
                        size: size * scale,
                        line: px(*line),
                        color: *color,
                        // A little slack for the rounded box from XAML.
                        max_width: px(rect[2]) + 2.0,
                        max_lines: (*lines).max(1),
                        spacing: spacing * scale,
                    };
                    if *fits_in_xaml {
                        // XAML's measured box and DirectWrite's tracked advance can differ.
                        // Keep a line XAML showed in full at least as wide as its Rust layout.
                        style.max_width = style.max_width.max(gfx.advance(&style)?.ceil());
                    }
                    let drawn = if *centered {
                        gfx.text_centered(&style)?
                    } else if *right {
                        gfx.text_right(&style)?
                    } else {
                        gfx.text(&style)?
                    };
                    let width = drawn.visual.Size()?.X - 2.0 * drawn.inset as f32;
                    let x = if *centered {
                        px(rect[0]) + (px(rect[2]) - width) / 2.0
                    } else if *right {
                        px(rect[0] + rect[2]) - width
                    } else {
                        px(rect[0])
                    };
                    if self.picture.as_ref().is_some_and(|p| p.logo && !p.failed) {
                        drawn.visual.SetIsVisible(false)?;
                    }
                    if let Some(shade) = &shadow {
                        gfx.shadowed(&drawn, shade)?;
                    }
                    drawn.place(x, px(rect[1]))?;
                    children.InsertAtTop(&drawn.visual)?;
                    self.drawn.push(drawn);
                }
                Piece::Clip(rect) => {
                    let layer = gfx.compositor.CreateContainerVisual()?;
                    layer.SetSize(Vector2 {
                        X: px(rect[0] + rect[2]),
                        Y: px(rect[1] + rect[3]),
                    })?;
                    layer.SetClip(&gfx.compositor.CreateInsetClipWithInsets(
                        px(rect[0]),
                        px(rect[1]),
                        0.0,
                        0.0,
                    )?)?;
                    children.InsertAtTop(&layer)?;
                    children = layer.Children()?;
                }
                Piece::Picture {
                    rect,
                    radius,
                    path,
                    blur,
                    logo,
                } => {
                    let (w, h) = (px(rect[2]), px(rect[3]));
                    if w < 1.0 || h < 1.0 {
                        continue;
                    }
                    let size = (w as u32, h as u32);
                    let Some(loader) = &mut self.loader else {
                        continue;
                    };
                    if !self
                        .picture
                        .as_ref()
                        .is_some_and(|p| p.path == *path && p.size == size)
                    {
                        if let Some(previous) = self.picture.take() {
                            loader.cancel(previous.request);
                        }
                        let slot = gfx.compositor.CreateSpriteVisual()?;
                        slot.SetSize(Vector2 { X: w, Y: h })?;
                        let request = if *blur > 0. {
                            loader.request_title_art(
                                Some(path),
                                None,
                                size,
                                crate::art::TitleArtLook {
                                    logo_box: (1., 1.),
                                    blur: blur * scale,
                                    brightness: 1.,
                                    shadow_blur: 0.,
                                    shadow_opacity: 0.,
                                },
                                0,
                            )
                        } else {
                            loader.request(
                                path,
                                size,
                                if *logo { Fit::Inside } else { Fit::Centre },
                                0,
                            )
                        };
                        self.picture = Some(OverlayPicture {
                            path: path.clone(),
                            size,
                            request,
                            slot,
                            drawn: None,
                            logo: *logo,
                            failed: false,
                        });
                    }
                    if let Some(picture) = &self.picture {
                        picture
                            .slot
                            .SetClip(&gfx.rounded_clip(w, h, px(*radius))?)?;
                        let dy = if *logo {
                            h - picture.slot.Size()?.Y
                        } else {
                            0.
                        };
                        picture
                            .slot
                            .SetOffset(point(px(rect[0]), px(rect[1]) + dy))?;
                        children.InsertAtTop(&picture.slot)?;
                    }
                }
                Piece::Fill(_) => {
                    if let Some(live) = &self.fill {
                        children.InsertAtTop(&live.visual)?;
                    }
                }
            }
        }
        self.pieces = pieces;
        Ok(())
    }
}

/// The fill's visual with its animation running (or held at `from`).
fn start_fill(gfx: &Graphics, spec: &Fill, scale: f32) -> Result<LiveFill> {
    let compositor = &gfx.compositor;
    let px = |v: f32| (v * scale).round();
    let (x, y, w, h) = (
        px(spec.rect[0]),
        px(spec.rect[1]),
        px(spec.rect[2]),
        px(spec.rect[3]),
    );
    let r = px(spec.radius).min(w / 2.0).min(h / 2.0);
    let (from, to) = (spec.from.clamp(0.0, 1.0), spec.to.clamp(0.0, 1.0));
    let brush = compositor.CreateColorBrushWithColor(argb(spec.color))?;
    let sprite = compositor.CreateSpriteVisual()?;
    sprite.SetBrush(&brush)?;
    sprite.SetSize(Vector2 { X: w, Y: h })?;
    let linear = compositor.CreateLinearEasingFunction()?;
    let duration: windows::Foundation::TimeSpan =
        Duration::from_secs_f32(spec.ms.max(1.0) / 1000.0).into();
    if spec.grow {
        let geometry = compositor.CreateRoundedRectangleGeometry()?;
        geometry.SetSize(Vector2 { X: w * from, Y: h })?;
        geometry.SetCornerRadius(Vector2 { X: r, Y: r })?;
        let clip = compositor.CreateGeometricClipWithGeometry(&geometry)?;
        sprite.SetClip(&clip)?;
        sprite.SetOffset(point(x, y))?;
        if spec.ms > 0.0 {
            let run = compositor.CreateVector2KeyFrameAnimation()?;
            run.InsertKeyFrameWithEasingFunction(0.0, Vector2 { X: w * from, Y: h }, &linear)?;
            run.InsertKeyFrameWithEasingFunction(1.0, Vector2 { X: w * to, Y: h }, &linear)?;
            run.SetDuration(duration)?;
            geometry.StartAnimation(&HSTRING::from("Size"), &run)?;
        }
        return Ok(LiveFill {
            spec: spec.clone(),
            visual: sprite.cast()?,
            brush,
            _geometry: Some(geometry),
            _inset: None,
        });
    }
    if r > 0.0 {
        sprite.SetClip(&gfx.rounded_clip(w, h, r)?)?;
    }
    let outer = compositor.CreateContainerVisual()?;
    outer.SetSize(Vector2 { X: w, Y: h })?;
    outer.SetOffset(point(x, y))?;
    let inset = compositor.CreateInsetClip()?;
    inset.SetRightInset(w * (1.0 - from))?;
    outer.SetClip(&inset)?;
    outer.Children()?.InsertAtTop(&sprite)?;
    if spec.ms > 0.0 {
        let run = compositor.CreateScalarKeyFrameAnimation()?;
        run.InsertKeyFrameWithEasingFunction(0.0, w * (1.0 - from), &linear)?;
        run.InsertKeyFrameWithEasingFunction(1.0, w * (1.0 - to), &linear)?;
        run.SetDuration(duration)?;
        inset.StartAnimation(&HSTRING::from("RightInset"), &run)?;
    }
    Ok(LiveFill {
        spec: spec.clone(),
        visual: outer.cast()?,
        brush,
        _geometry: None,
        _inset: Some(inset),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_colour_is_the_same_run() {
        let fill = Fill {
            rect: [0.0, 0.0, 100.0, 56.0],
            radius: 28.0,
            color: 0x2400_0000,
            grow: false,
            from: 0.2,
            to: 1.0,
            ms: 4000.0,
        };
        assert!(fill.same_run(&Fill {
            color: 0x6600_0000,
            ..fill.clone()
        }));
        assert!(!fill.same_run(&Fill {
            ms: 0.0,
            ..fill.clone()
        }));
    }
}
