//! A media card as every page draws it: art on the panel fill (the card loading state), its picture faded in when it
//! arrives, the progress bar, the watch-status corner, Silo's badges and the one-line caption; and the focus ring that
//! moves between cards.

use windows::UI::Composition::{ContainerVisual, ShapeVisual};
use windows_core::{Interface, Result};
use windows_numerics::Vector2;

use super::caption::Caption;
use super::gfx::{Drawn, Graphics, point};
use super::motion::Motion;
use super::text::{Font, Text};
use crate::card::{BadgeStyle, Face, Mark, badge_limit, place_badges};
use crate::icon::{Glyph, Icon};
use crate::layout::{Layout, Slots, color, timing};
use crate::trueline::{CardParts, Rect};

/// The marks' look: the watch-status corner and the play sign.
mod status {
    pub const WATCHED: u32 = 0xFF00_BC7D;
    pub const WATCHED_EDGE: u32 = 0x59FF_FFFF;
    pub const LEFT: u32 = 0xA600_0000;
    pub const LEFT_EDGE: u32 = 0x33FF_FFFF;
    pub const PLAY: u32 = 0x8C00_0000;
    /// Black 72 % (ui-pages.md B.2 item 5).
    pub const REQUESTED: u32 = 0xB800_0000;
    /// A band's separator and scrim.
    pub const SEPARATOR: u32 = 0x40FF_FFFF;
    pub const SCRIM: u32 = 0xBF00_0000;
}

pub struct CardView {
    pub visual: ContainerVisual,
    pub art: ContainerVisual,
    picture: Option<Drawn>,
    caption: Caption,
    /// The picture asked for and not shown yet.
    pub request: Option<u64>,
    /// Badge texts, icons and words on the art: their surfaces live as long as the card.
    marks: Vec<Drawn>,
    /// Where the progress bar's track and the badges (box, then label) are on the art, in pixels: for Trueline.
    progress_at: Option<[f32; 4]>,
    badges_at: Vec<BadgeAt>,
    /// The watch-status corner's, or a requested title's, box and its mark, and whether the mark is text (a count) or the check.
    status_at: Option<(BadgeAt, bool)>,
    /// The play sign's circle and its triangle.
    play_at: Option<BadgeAt>,
}

/// A badge's box and its label's, or a mark's circle and its icon's, in pixels on the art.
type BadgeAt = ([f32; 4], [f32; 4]);

impl CardView {
    /// A card of `slots`' size; `badges`: the overlay sizes, when the page shows badges.
    pub fn new(
        gfx: &Graphics,
        layout: &Layout,
        scale: f32,
        slots: &Slots,
        face: &Face,
        badges: Option<&BadgeStyle>,
    ) -> Result<Self> {
        let px = |epx: f32| (epx * scale).round();
        let (width, height) = (px(slots.width), px(slots.height));
        let visual = gfx.compositor.CreateContainerVisual()?;
        let art = gfx.compositor.CreateContainerVisual()?;
        art.SetSize(Vector2 {
            X: width,
            Y: height,
        })?;
        art.SetClip(&gfx.rounded_clip(width, height, px(slots.radius))?)?;
        let parts = art.Children()?;
        parts.InsertAtBottom(&gfx.fill(color::PANEL, width, height)?)?;
        let mut progress_at = None;
        if let Some(progress) = face.bar() {
            let inset = px(layout.gap_m);
            let (track, bar) = (width - 2.0 * inset, px(layout.progress_height));
            let top = crate::layout::progress_bar_top(height, inset, bar);
            progress_at = Some([inset, top, track, bar]);
            for (fill, wide) in [
                (color::TRACK, track),
                (gfx.accent.get(), (track * progress.clamp(0.0, 1.0)).round()),
            ] {
                let part = gfx.fill(fill, wide, bar)?;
                part.SetClip(&gfx.rounded_clip(wide, bar, bar / 2.0)?)?;
                part.SetOffset(point(inset, top))?;
                parts.InsertAtTop(&part)?;
            }
        }
        let mut marks = Vec::new();
        let mut badges_at = Vec::new();
        if let Some(style) = badges.filter(|_| !face.badges.is_empty()) {
            draw_badges(
                gfx,
                &art,
                scale,
                (slots.width, slots.height),
                face,
                style,
                (&mut marks, &mut badges_at),
            )?;
        }
        let (mut status_at, mut play_at) = (None, None);
        if let Some(mark) = face.mark {
            let at = draw_mark(gfx, &art, layout, scale, slots, mark, &mut marks)?;
            match mark {
                Mark::Watched | Mark::Requested => status_at = Some((at, false)),
                Mark::Play => play_at = Some(at),
            }
        } else if slots.height >= slots.width {
            status_at = draw_status(gfx, &art, scale, slots.width, face, &mut marks)?;
        }
        visual.Children()?.InsertAtTop(&art)?;
        let style = Text {
            text: "",
            font: Font::Regular,
            size: layout.body.size * scale,
            line: px(layout.body.line),
            color: color::PRIMARY,
            max_width: width,
            max_lines: 1,
            spacing: 0.0,
        };
        let line = gfx.text(&Text {
            text: &face.title,
            ..style
        })?;
        let at = (0.0, height + px(layout.gap_s));
        let caption = Caption::new(gfx, scale, (&face.title, style), line, at, width)?;
        visual.Children()?.InsertAtTop(&caption.line.visual)?;
        Ok(Self {
            visual,
            art,
            picture: None,
            caption,
            request: None,
            marks,
            progress_at,
            badges_at,
            status_at,
            play_at,
        })
    }

    /// Puts text on the art, over its picture and over one that is still to come.
    pub fn put_over(&mut self, drawn: Drawn) -> Result<()> {
        self.art.Children()?.InsertAtTop(&drawn.visual)?;
        self.marks.push(drawn);
        Ok(())
    }

    /// Where the card's parts are, for Trueline: `art_at` is the art's top left on screen in epx.
    pub fn trueline_parts(
        &self,
        scale: f32,
        art_at: (f32, f32),
        slots: &Slots,
        ring: Option<f32>,
    ) -> Result<CardParts> {
        let at = |px: [f32; 4]| Rect::from_px(px, scale, art_at);
        let art = Rect::new(art_at.0, art_at.1, slots.width, slots.height);
        Ok(CardParts {
            art,
            corner: slots.radius,
            caption: Some(at(self.caption.line.rect()?)),
            progress: self.progress_at.map(at),
            badges: self
                .badges_at
                .iter()
                .map(|(b, l)| (at(*b), at(*l)))
                .collect(),
            ring: ring.map(|r| Rect::new(art.x - r, art.y - r, art.w + 2.0 * r, art.h + 2.0 * r)),
            status: self.status_at.map(|((b, l), text)| (at(b), at(l), text)),
            play: self
                .play_at
                .map(|(circle, triangle)| (at(circle), at(triangle))),
            bleed: false,
        })
    }

    /// Move the sprite during a single row update. No off-page cache or second surface.
    pub fn take_picture(&mut self) -> Result<Option<Drawn>> {
        if let Some(drawn) = self.picture.take() {
            self.art.Children()?.Remove(&drawn.visual)?;
            return Ok(Some(drawn));
        }
        Ok(None)
    }

    pub fn has_picture(&self) -> bool {
        self.picture.is_some()
    }

    /// Fades the picture in over the panel fill, under everything drawn on it.
    pub fn show_picture(&mut self, motion: &Motion, drawn: Drawn) -> Result<()> {
        self.attach_picture(Some(motion), drawn)
    }

    /// Disk hits and artwork moved from another card are already part of the page on entry.
    pub fn attach_picture(&mut self, fade: Option<&Motion>, drawn: Drawn) -> Result<()> {
        let children = self.art.Children()?;
        let fill = children.First()?.Current()?;
        children.InsertAbove(&drawn.visual, &fill)?;
        if let Some(motion) = fade {
            drawn.visual.SetOpacity(0.0)?;
            motion.fade(&drawn.visual.cast()?, 1.0, timing::FOCUS)?;
        } else {
            drawn.visual.SetOpacity(1.0)?;
        }
        self.picture = Some(drawn);
        Ok(())
    }

    /// The caption bright (focused) or at rest; a focused caption that doesn't fit scrolls. Calling it again with the
    /// same `focused` changes nothing.
    pub fn set_focused(&self, gfx: &Graphics, motion: &Motion, focused: bool) -> Result<()> {
        self.caption.set_focused(gfx, motion, &self.visual, focused)
    }

    /// Presses the art in and out: the card was activated.
    pub fn pulse(&self, motion: &Motion, slots: &Slots, scale: f32) -> Result<()> {
        let size = Vector2 {
            X: slots.width * scale,
            Y: slots.height * scale,
        };
        motion.pulse(&self.art.cast()?, size, timing::FOCUS)
    }
}

/// Two focus rings taking turns: the new one fades in where focus went while the old one fades out.
pub struct Rings {
    rings: [ShapeVisual; 2],
    ring: usize,
    at: Option<(f32, f32)>,
    reach: f32,
}

impl Rings {
    /// Rings around cards of `slots`' size, in `parent`.
    pub fn new(
        gfx: &Graphics,
        parent: &ContainerVisual,
        layout: &Layout,
        scale: f32,
        slots: &Slots,
    ) -> Result<Self> {
        let px = |epx: f32| (epx * scale).round();
        let reach = px(layout.focus_reach);
        let ring = || -> Result<ShapeVisual> {
            let ring = gfx.outline(
                px(slots.width) + 2.0 * reach,
                px(slots.height) + 2.0 * reach,
                px(slots.radius) + reach,
                px(layout.focus_line),
            )?;
            ring.SetOpacity(0.0)?;
            parent.Children()?.InsertAtTop(&ring)?;
            Ok(ring)
        };
        Ok(Self {
            rings: [ring()?, ring()?],
            ring: 0,
            at: None,
            reach,
        })
    }

    /// Where the ring stands: the focused card's art's top left in pixels in the parent, or none.
    pub fn at(&self) -> Option<(f32, f32)> {
        self.at
    }

    /// Moves the ring to the card whose art's top left is at `at` (pixels in the parent), or takes it away.
    pub fn show(&mut self, motion: &Motion, at: Option<(f32, f32)>) -> Result<()> {
        if self.at == at {
            return Ok(());
        }
        if self.at.is_some() {
            motion.fade(&self.rings[self.ring].cast()?, 0.0, timing::FOCUS)?;
        }
        if let Some((x, y)) = at {
            self.ring ^= 1;
            let ring = &self.rings[self.ring];
            ring.SetOffset(point(x - self.reach, y - self.reach))?;
            motion.fade(&ring.cast()?, 1.0, timing::FOCUS)?;
        }
        self.at = at;
        Ok(())
    }

    /// Takes the ring away at once: the card it was around is gone.
    pub fn hide(&mut self) -> Result<()> {
        for ring in &self.rings {
            ring.SetOpacity(0.0)?;
        }
        self.at = None;
        Ok(())
    }

    /// Puts the rings back on top of `parent`'s children, above the cards added since.
    pub fn raise(&self, parent: &ContainerVisual) -> Result<()> {
        let children = parent.Children()?;
        for ring in &self.rings {
            children.Remove(ring)?;
            children.InsertAtTop(ring)?;
        }
        Ok(())
    }
}

fn draw_badges(
    gfx: &Graphics,
    art: &ContainerVisual,
    scale: f32,
    card: (f32, f32),
    face: &Face,
    style: &BadgeStyle,
    (marks, boxes): (&mut Vec<Drawn>, &mut Vec<BadgeAt>),
) -> Result<()> {
    let px = |epx: f32| (epx * scale).round();
    let parts = art.Children()?;
    let mut texts = Vec::new();
    for badge in &face.badges {
        let limit = badge_limit(style, card.0, badge.position);
        let line = style.font_size * scale;
        let text = gfx.text(&Text {
            text: &badge.text,
            font: Font::Badge(style.weight),
            size: style.font_size * scale,
            line,
            color: badge.ink,
            max_width: ((limit - 2.0 * style.pad_x) * scale).max(1.0),
            max_lines: 1,
            spacing: style.tracking * scale,
        })?;
        let ink_width = text.visual.Size()?.X - 2.0 * text.inset as f32;
        let width =
            (ink_width / scale + 2.0 * style.pad_x).clamp(style.height, limit.max(style.height));
        texts.push((text, width));
    }
    let sizes: Vec<_> = face
        .badges
        .iter()
        .zip(&texts)
        .map(|(badge, (_, width))| (badge.position, *width))
        .collect();
    let placed = place_badges(style, card, &sizes);
    for &(top, height, darkens_up) in &placed.scrims {
        let clear = color::with_alpha(status::SCRIM, 0.0);
        let stops = if darkens_up {
            [(0.0, status::SCRIM), (1.0, clear)]
        } else {
            [(0.0, clear), (1.0, status::SCRIM)]
        };
        let scrim = gfx.gradient(&stops, true, px(card.0), px(height))?;
        scrim.SetOffset(point(0.0, px(top)))?;
        parts.InsertAtTop(&scrim)?;
    }
    for &(x, y) in &placed.separators {
        let line = gfx.fill(
            status::SEPARATOR,
            px(style.scale).max(1.0),
            px(style.font_size),
        )?;
        line.SetOffset(point(px(x), px(y)))?;
        parts.InsertAtTop(&line)?;
    }
    for ((badge, (text, _)), place) in face.badges.iter().zip(texts).zip(&placed.badges) {
        let Some((x, y, width)) = *place else {
            continue;
        };
        let (w, h) = (px(width), px(style.height));
        let radius = px(style.radius).min(h / 2.0);
        let frame = gfx.compositor.CreateContainerVisual()?;
        frame.SetOffset(point(px(x), px(y)))?;
        if badge.fill >> 24 != 0 {
            let fill = gfx.fill(badge.fill, w, h)?;
            fill.SetClip(&gfx.rounded_clip(w, h, radius)?)?;
            frame.Children()?.InsertAtTop(&fill)?;
        }
        if style.border > 0.0 && badge.edge >> 24 != 0 {
            // A hairline stays one pixel (ui-tokens §2.3 rule 5).
            let line = (style.border * scale).round().max(1.0);
            frame
                .Children()?
                .InsertAtTop(&gfx.outline_in(badge.edge, w, h, radius, line)?)?;
        }
        text.place(
            px(style.pad_x),
            ((h - style.font_size * scale) / 2.0).round(),
        )?;
        frame.Children()?.InsertAtTop(&text.visual)?;
        parts.InsertAtTop(&frame)?;
        let label = text.rect()?;
        boxes.push((
            [px(x), px(y), w, h],
            [px(x) + label[0], px(y) + label[1], label[2], label[3]],
        ));
        marks.push(text);
    }
    Ok(())
}

/// The watch-status corner at the top right: a check when played, else the episodes left of a series.
fn draw_status(
    gfx: &Graphics,
    art: &ContainerVisual,
    scale: f32,
    width: f32,
    face: &Face,
    marks: &mut Vec<Drawn>,
) -> Result<Option<(BadgeAt, bool)>> {
    let px = |epx: f32| (epx * scale).round();
    let side = (width * 0.24).clamp(20.0, 32.0);
    let inset = (width * 0.06).clamp(4.0, 8.0);
    let h = px(side);
    let (fill, edge, label) = match (face.watched, face.episodes_left) {
        (true, _) => (status::WATCHED, status::WATCHED_EDGE, None),
        (false, Some(left)) if left > 0 => {
            (status::LEFT, status::LEFT_EDGE, Some(left.to_string()))
        }
        _ => return Ok(None),
    };
    let text = label
        .map(|label| {
            gfx.text(&Text {
                text: &label,
                font: Font::Bold,
                size: side * 0.5 * scale,
                line: h,
                color: color::PRIMARY,
                max_width: px(width),
                max_lines: 1,
                spacing: 0.0,
            })
        })
        .transpose()?;
    let w = text.as_ref().map_or(Ok(h), |text| -> Result<f32> {
        let ink = text.visual.Size()?.X - 2.0 * text.inset as f32;
        Ok((ink + 2.0 * px(5.0)).max(h))
    })?;
    let is_text = text.is_some();
    let (mark, mark_at) = match text {
        Some(text) => {
            let ink = text.visual.Size()?.X - 2.0 * text.inset as f32;
            (text, (((w - ink) / 2.0).round(), 0.0))
        }
        None => {
            let size = (h * 0.55).round();
            let inset = ((h - size) / 2.0).round();
            let check = gfx.icon(Icon::Check, size, color::PRIMARY)?;
            (check, (inset, inset))
        }
    };
    let disc = Disc {
        at: [px(width - inset) - w, px(inset), w, h],
        fill,
        edge: Some((edge, px(1.0))),
    };
    let at = disc.draw(gfx, art, mark, mark_at, marks)?;
    Ok(Some((at, is_text)))
}

/// A card's [`Mark`] (ui-components.md "Watched mark", "Play sign"; ui-pages.md B.2 item 5).
fn draw_mark(
    gfx: &Graphics,
    art: &ContainerVisual,
    layout: &Layout,
    scale: f32,
    slots: &Slots,
    mark: Mark,
    marks: &mut Vec<Drawn>,
) -> Result<BadgeAt> {
    let px = |epx: f32| (epx * scale).round();
    let ([left, top, side], icon) = mark.place(layout, (slots.width, slots.height));
    let [left, top, side, icon] = [left, top, side, icon].map(px);
    let (fill, edge, drawn) = match mark {
        Mark::Watched => (
            status::WATCHED,
            Some((status::WATCHED_EDGE, px(1.0))),
            gfx.icon(Icon::Check, icon, color::PRIMARY)?,
        ),
        Mark::Requested => (
            status::REQUESTED,
            None,
            gfx.icon(Icon::Clock, icon, color::PRIMARY)?,
        ),
        Mark::Play => (
            status::PLAY,
            None,
            gfx.glyph(Glyph::Play, icon, color::PRIMARY)?,
        ),
    };
    let disc = Disc {
        at: [left, top, side, side],
        fill,
        edge,
    };
    let inset = ((side - icon) / 2.0).round();
    disc.draw(gfx, art, drawn, (inset, inset), marks)
}

/// The circle, or pill, under a mark, in pixels on the art; `edge`: a line inside it, its colour and width.
struct Disc {
    at: [f32; 4],
    fill: u32,
    edge: Option<(u32, f32)>,
}

impl Disc {
    /// Over everything on the art, `mark` at `mark_at` in it.
    fn draw(
        &self,
        gfx: &Graphics,
        art: &ContainerVisual,
        mark: Drawn,
        mark_at: (f32, f32),
        marks: &mut Vec<Drawn>,
    ) -> Result<BadgeAt> {
        let [x, y, w, h] = self.at;
        let frame = gfx.compositor.CreateContainerVisual()?;
        frame.SetOffset(point(x, y))?;
        let parts = frame.Children()?;
        let shape = gfx.fill(self.fill, w, h)?;
        shape.SetClip(&gfx.rounded_clip(w, h, h / 2.0)?)?;
        parts.InsertAtTop(&shape)?;
        if let Some((color, line)) = self.edge {
            parts.InsertAtTop(&gfx.outline_in(color, w, h, h / 2.0, line)?)?;
        }
        mark.place(mark_at.0, mark_at.1)?;
        parts.InsertAtTop(&mark.visual)?;
        art.Children()?.InsertAtTop(&frame)?;
        let m = mark.rect()?;
        marks.push(mark);
        Ok((self.at, [x + m[0], y + m[1], m[2], m[3]]))
    }
}
