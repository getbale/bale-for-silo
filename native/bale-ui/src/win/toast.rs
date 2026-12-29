//! The toast drawn with Composition (ui-components.md B.3 item 6; layout in `crate::toast`). One card at a time in a
//! host-owned container over the window: a new toast replaces the one showing. It fades in, stays [`SHOWN_MS`] and fades
//! out on its own, as one opacity animation: nothing is sent or drawn per frame. Passive: no keys, no focus.

use std::path::Path;
use std::time::Duration;

use windows::UI::Composition::{Compositor, ContainerVisual};
use windows_core::{HSTRING, Result};

use super::gfx::{Drawn, Graphics, Shade, point};
use super::text::{Font, Text};
use crate::icon::Icon;
use crate::layout::{Layout, XBOX, ratio};
pub use crate::toast::Content;
use crate::toast::{
    CAPTION_COLOR, FADE_MS, Kind, Metrics, Place, SHADOW_OPACITY, SHOWN_MS, SURFACE, TITLE_COLOR,
    place,
};

pub struct ToastView {
    gfx: Graphics,
    root: ContainerVisual,
    card: Option<ContainerVisual>,
    drawn: Vec<Drawn>,
    /// When the card showing started, to tell whether a new one replaces it.
    shown_at: Option<std::time::Instant>,
}

impl ToastView {
    pub fn new(compositor: &Compositor, root: &ContainerVisual, fonts: &Path) -> Result<Self> {
        Ok(Self {
            gfx: Graphics::new(compositor, fonts)?,
            root: root.clone(),
            card: None,
            drawn: Vec::new(),
            shown_at: None,
        })
    }

    fn showing(&self) -> bool {
        self.shown_at
            .is_some_and(|at| at.elapsed().as_secs_f32() * 1000.0 < FADE_MS + SHOWN_MS)
    }

    /// Draws `content` at `scale` pixels per epx and starts its time; returns where it is.
    pub fn show(&mut self, scale: f32, content: &Content) -> Result<Place> {
        let replacing = self.showing();
        self.clear()?;
        // The window is in epx here.
        let k = ratio(content.window, &XBOX);
        let m = Metrics::new(&Layout::new(XBOX), k);
        let px = |v: f32| (v * scale).round();
        let title_style = |max_width: f32, max_lines: u32| Text {
            text: &content.title,
            font: Font::Bold,
            size: m.title.size * scale,
            line: px(m.title.line),
            color: TITLE_COLOR,
            max_width,
            max_lines,
            spacing: 0.0,
        };
        let detail = content.detail.as_deref().filter(|d| !d.is_empty());
        let detail_text = detail.unwrap_or_default();
        let caption_style = |max_width: f32| Text {
            text: detail_text,
            font: Font::Regular,
            size: m.caption.size * scale,
            line: px(m.caption.line),
            color: CAPTION_COLOR,
            max_width,
            max_lines: 1,
            spacing: 0.0,
        };
        let title_width = self.gfx.advance(&title_style(f32::MAX, 1))? / scale;
        let caption_width = match detail {
            Some(_) => Some(self.gfx.advance(&caption_style(f32::MAX))? / scale),
            None => None,
        };
        let gfx = &self.gfx;
        let at = place(&m, &content.anchor, title_width, caption_width, |width| {
            gfx.line_count(&title_style(px(width) + 1.0, 8))
                .unwrap_or(2)
        });

        let card = gfx.compositor.CreateContainerVisual()?;
        let [x, y, w, h] = at.rect;
        card.SetOffset(point(px(x), px(y)))?;
        let (shadow, mask) = gfx.panel_shadow(
            (w, h),
            m.radius,
            scale,
            &[Shade {
                color: 0xFF00_0000,
                opacity: SHADOW_OPACITY,
                blur: m.shadow_blur,
                y: m.shadow_y,
            }],
        )?;
        card.Children()?.InsertAtTop(&shadow)?;
        self.drawn.push(mask);
        let (cw, ch) = (px(x + w) - px(x), px(y + h) - px(y));
        let face = gfx.compositor.CreateContainerVisual()?;
        face.SetSize(windows_numerics::Vector2 { X: cw, Y: ch })?;
        face.SetClip(&gfx.rounded_clip(cw, ch, px(m.radius))?)?;
        face.Children()?.InsertAtTop(&gfx.fill(SURFACE, cw, ch)?)?;
        face.Children()?
            .InsertAtTop(&gfx.fill(content.mark, px(m.stripe).max(1.0), ch)?)?;
        card.Children()?.InsertAtTop(&face)?;

        let icon = gfx.icon(
            match content.kind {
                Kind::Done => Icon::Check,
                Kind::Info => Icon::Info,
            },
            px(m.icon),
            content.mark,
        )?;
        icon.place(px(at.icon[0]) - px(x), px(at.icon[1]) - px(y))?;
        card.Children()?.InsertAtTop(&icon.visual)?;
        self.drawn.push(icon);
        let title = gfx.text(&title_style(px(at.title[2]) + 1.0, at.title_lines))?;
        title.place(px(at.title[0]) - px(x), px(at.title[1]) - px(y))?;
        card.Children()?.InsertAtTop(&title.visual)?;
        self.drawn.push(title);
        if let Some(rect) = at.caption {
            let caption = gfx.text(&caption_style(px(rect[2]) + 1.0))?;
            caption.place(px(rect[0]) - px(x), px(rect[1]) - px(y))?;
            card.Children()?.InsertAtTop(&caption.visual)?;
            self.drawn.push(caption);
        }

        self.root.Children()?.InsertAtTop(&card)?;
        fade(gfx, &card, replacing)?;
        self.card = Some(card);
        self.shown_at = Some(std::time::Instant::now());
        Ok(at)
    }

    /// Removes the card at once and frees its surfaces.
    pub fn clear(&mut self) -> Result<()> {
        if let Some(card) = self.card.take() {
            self.root.Children()?.Remove(&card)?;
        }
        self.drawn.clear();
        self.shown_at = None;
        Ok(())
    }
}

/// One opacity run: in over [`FADE_MS`] (none when it replaces a card showing), [`SHOWN_MS`] whole, out over
/// [`FADE_MS`].
fn fade(gfx: &Graphics, card: &ContainerVisual, replacing: bool) -> Result<()> {
    let total = FADE_MS + SHOWN_MS + FADE_MS;
    let run = gfx.compositor.CreateScalarKeyFrameAnimation()?;
    let linear = gfx.compositor.CreateLinearEasingFunction()?;
    run.InsertKeyFrameWithEasingFunction(0.0, if replacing { 1.0 } else { 0.0 }, &linear)?;
    run.InsertKeyFrameWithEasingFunction(FADE_MS / total, 1.0, &linear)?;
    run.InsertKeyFrameWithEasingFunction((FADE_MS + SHOWN_MS) / total, 1.0, &linear)?;
    run.InsertKeyFrameWithEasingFunction(1.0, 0.0, &linear)?;
    run.SetDuration(Duration::from_secs_f32(total / 1000.0).into())?;
    card.SetOpacity(0.0)?;
    card.StartAnimation(&HSTRING::from("Opacity"), &run)
}
