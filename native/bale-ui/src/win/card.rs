//! A media card as every page draws it: art on the panel fill (the card loading state), its picture faded in when it
//! arrives, the progress bar, the watch-status corner, Silo's badges and the one-line caption; and the focus ring that
//! moves between cards.

use std::cell::RefCell;
use std::time::Duration;

use windows::UI::Composition::{
    AnimationIterationBehavior, CompositionClip, ContainerVisual, InsetClip, ShapeVisual,
    SpriteVisual,
};
use windows_core::{Interface, Result, h};
use windows_numerics::Vector2;

use super::gfx::{Drawn, Graphics, point};
use super::motion::Motion;
use super::text::{Font, Text};
use crate::card::{
    BadgeStyle, CAPTION_START_DELAY, CaptionScroll, Face, badge_limit, caption_scroll, place_badges,
};
use crate::icon::Icon;
use crate::layout::{Layout, Slots, color, timing};
use crate::trueline::{CardParts, Rect};

/// The watch-status corner's look, as Bale's XAML card draws it (Themes/MediaCards.xaml).
mod status {
    pub const WATCHED: u32 = 0xFF00_BC7D;
    pub const WATCHED_EDGE: u32 = 0x59FF_FFFF;
    pub const LEFT: u32 = 0xA600_0000;
    pub const LEFT_EDGE: u32 = 0x33FF_FFFF;
    /// A band's separator and scrim.
    pub const SEPARATOR: u32 = 0x40FF_FFFF;
    pub const SCRIM: u32 = 0xBF00_0000;
}

pub struct CardView {
    pub visual: ContainerVisual,
    pub art: ContainerVisual,
    picture: Option<Drawn>,
    caption: Drawn,
    /// The caption's text and box, for its scroll.
    title: String,
    caption_box: CaptionBox,
    /// How the caption scrolls while focused; `None` when it fits.
    scroll: Option<CaptionScroll>,
    scrolling: RefCell<Option<Scrolling>>,
    /// The picture asked for and not shown yet.
    pub request: Option<u64>,
    /// Badge texts and icons: their surfaces live as long as the card.
    _marks: Vec<Drawn>,
    /// Where the progress bar's track and the badges (box, then label) are on the art, in pixels: for Trueline.
    progress_at: Option<[f32; 4]>,
    badges_at: Vec<BadgeAt>,
    /// The watch-status corner's box and its mark, and whether the mark is text (a count) or the check.
    status_at: Option<(BadgeAt, bool)>,
}

/// A badge's box and its label's, in pixels on the art.
type BadgeAt = ([f32; 4], [f32; 4]);

/// Where the caption is drawn, in pixels, and its type.
#[derive(Clone, Copy)]
struct CaptionBox {
    top: f32,
    width: f32,
    size: f32,
    line: f32,
}

/// A focused caption's scroll: two copies of the whole title in a clip over the caption, and the clip hiding the cut one.
struct Scrolling {
    clip: ContainerVisual,
    _title: Drawn,
    _copy: SpriteVisual,
    hide: InsetClip,
}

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
        if let Some(progress) = face.progress {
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
        let mut status_at = None;
        if slots.height >= slots.width {
            status_at = draw_status(gfx, &art, scale, slots.width, face, &mut marks)?;
        }
        visual.Children()?.InsertAtTop(&art)?;
        let caption_box = CaptionBox {
            top: height + px(layout.gap_s),
            width,
            size: layout.body.size * scale,
            line: px(layout.body.line),
        };
        let text = caption_text(&face.title, &caption_box, width);
        let caption = gfx.text(&text)?;
        caption.place(0.0, caption_box.top)?;
        let scroll = caption_scroll(gfx.text_width(&text)?, width, scale);
        caption.visual.SetOpacity(color::TERTIARY_OPACITY)?;
        visual.Children()?.InsertAtTop(&caption.visual)?;
        Ok(Self {
            visual,
            art,
            picture: None,
            caption,
            title: face.title.clone(),
            caption_box,
            scroll,
            scrolling: RefCell::new(None),
            request: None,
            _marks: marks,
            progress_at,
            badges_at,
            status_at,
        })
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
            caption: Some(at(self.caption.rect()?)),
            progress: self.progress_at.map(at),
            badges: self
                .badges_at
                .iter()
                .map(|(b, l)| (at(*b), at(*l)))
                .collect(),
            ring: ring.map(|r| Rect::new(art.x - r, art.y - r, art.w + 2.0 * r, art.h + 2.0 * r)),
            status: self.status_at.map(|((b, l), text)| (at(b), at(l), text)),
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
        let to = if focused {
            1.0
        } else {
            color::TERTIARY_OPACITY
        };
        motion.fade(&self.caption.visual.cast()?, to, timing::FOCUS)?;
        if focused {
            if self.scrolling.borrow().is_none()
                && let Some(scroll) = self.scroll
            {
                let started = self.start_scroll(gfx, &scroll)?;
                *self.scrolling.borrow_mut() = Some(started);
            }
        } else if let Some(scrolling) = self.scrolling.borrow_mut().take() {
            self.visual.Children()?.Remove(&scrolling.clip)?;
            scrolling.hide.StopAnimation(h!("RightInset"))?;
            self.caption.visual.SetClip(None::<&CompositionClip>)?;
        }
        Ok(())
    }

    // As CardCaptionScroll: the cut caption shows for the start delay, then the whole title in its place moves.
    fn start_scroll(&self, gfx: &Graphics, scroll: &CaptionScroll) -> Result<Scrolling> {
        let compositor = &gfx.compositor;
        let caption = &self.caption_box;
        let mut text = caption_text(&self.title, caption, scroll.repeat);
        text.color = color::PRIMARY;
        let title = gfx.text(&text)?;
        let inset = title.inset as f32;
        let size = title.visual.Size()?;
        let clip = compositor.CreateContainerVisual()?;
        clip.SetSize(Vector2 {
            X: caption.width,
            Y: size.Y,
        })?;
        clip.SetOffset(point(0.0, caption.top - inset))?;
        clip.SetClip(&compositor.CreateInsetClip()?)?;
        let strip = compositor.CreateContainerVisual()?;
        strip.SetOffset(point(0.0, inset))?;
        title.place(0.0, 0.0)?;
        let copy = compositor.CreateSpriteVisual()?;
        copy.SetBrush(&title.visual.Brush()?)?;
        copy.SetSize(size)?;
        copy.SetOffset(point(scroll.repeat - inset, -inset))?;
        strip.Children()?.InsertAtTop(&title.visual)?;
        strip.Children()?.InsertAtTop(&copy)?;
        clip.Children()?.InsertAtTop(&strip)?;
        clip.SetOpacity(0.0)?;
        self.visual.Children()?.InsertAtTop(&clip)?;

        let delay: windows::Foundation::TimeSpan =
            Duration::from_secs_f32(CAPTION_START_DELAY).into();
        let linear = compositor.CreateLinearEasingFunction()?;
        // The swap: the copy shows and the cut caption is clipped away at the same frame.
        let show = compositor.CreateScalarKeyFrameAnimation()?;
        show.InsertKeyFrameWithEasingFunction(1.0, 1.0, &linear)?;
        show.SetDuration(Duration::from_millis(1).into())?;
        show.SetDelayTime(delay)?;
        clip.StartAnimation(h!("Opacity"), &show)?;
        let hide = compositor.CreateInsetClip()?;
        self.caption.visual.SetClip(&hide)?;
        let away = compositor.CreateScalarKeyFrameAnimation()?;
        away.InsertKeyFrameWithEasingFunction(1.0, size.X + caption.width, &linear)?;
        away.SetDuration(Duration::from_millis(1).into())?;
        away.SetDelayTime(delay)?;
        hide.StartAnimation(h!("RightInset"), &away)?;

        let turn = compositor.CreateScalarKeyFrameAnimation()?;
        turn.InsertKeyFrameWithEasingFunction(0.0, 0.0, &linear)?;
        turn.InsertKeyFrameWithEasingFunction(
            scroll.at_end / scroll.duration,
            -scroll.overflow,
            &linear,
        )?;
        turn.InsertKeyFrameWithEasingFunction(
            scroll.after_rest / scroll.duration,
            -scroll.overflow,
            &linear,
        )?;
        turn.InsertKeyFrameWithEasingFunction(1.0, -scroll.repeat, &linear)?;
        turn.SetDuration(Duration::from_secs_f32(scroll.duration).into())?;
        turn.SetDelayTime(delay)?;
        turn.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        strip.StartAnimation(h!("Offset.X"), &turn)?;
        Ok(Scrolling {
            clip,
            _title: title,
            _copy: copy,
            hide,
        })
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

/// The caption's one line, at most `max_width` pixels wide.
fn caption_text<'a>(title: &'a str, caption: &CaptionBox, max_width: f32) -> Text<'a> {
    Text {
        text: title,
        font: Font::Regular,
        size: caption.size,
        line: caption.line,
        color: color::PRIMARY,
        max_width,
        max_lines: 1,
        spacing: 0.0,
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
    let (h, line) = (px(side), px(1.0));
    let parts = art.Children()?;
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
    let frame = gfx.compositor.CreateContainerVisual()?;
    let at = (px(width - inset) - w, px(inset));
    frame.SetOffset(point(at.0, at.1))?;
    let is_text = text.is_some();
    let shape = gfx.fill(fill, w, h)?;
    shape.SetClip(&gfx.rounded_clip(w, h, h / 2.0)?)?;
    frame.Children()?.InsertAtTop(&shape)?;
    frame
        .Children()?
        .InsertAtTop(&gfx.outline_in(edge, w, h, h / 2.0, line)?)?;
    let mark = match text {
        Some(text) => {
            let ink = text.visual.Size()?.X - 2.0 * text.inset as f32;
            text.place(((w - ink) / 2.0).round(), 0.0)?;
            text
        }
        None => {
            let size = (h * 0.55).round();
            let icon = gfx.icon(Icon::Check, size, color::PRIMARY)?;
            icon.place(((h - size) / 2.0).round(), ((h - size) / 2.0).round())?;
            icon
        }
    };
    frame.Children()?.InsertAtTop(&mark.visual)?;
    parts.InsertAtTop(&frame)?;
    let m = mark.rect()?;
    marks.push(mark);
    Ok(Some((
        ([at.0, at.1, w, h], [at.0 + m[0], at.1 + m[1], m[2], m[3]]),
        is_text,
    )))
}
