//! A card's line of text: dimmed and cut with "…" at rest; bright while its card has focus, and one that is cut then
//! scrolls inside its box (ui-components.md "Caption scroll").

use std::cell::RefCell;
use std::time::Duration;

use windows::UI::Composition::{
    AnimationIterationBehavior, CompositionClip, ContainerVisual, InsetClip, SpriteVisual,
};
use windows_core::{Interface, Result, h};
use windows_numerics::Vector2;

use super::gfx::{Drawn, Graphics, point};
use super::motion::Motion;
use super::text::Text;
use crate::card::{CAPTION_START_DELAY, CaptionScroll, caption_scroll};
use crate::layout::{color, timing};

pub struct Caption {
    /// The line at rest.
    pub line: Drawn,
    title: String,
    /// The type `title` is drawn in.
    style: Text<'static>,
    /// Where the line starts in the card, and its room to scroll in, in pixels.
    at: (f32, f32),
    width: f32,
    /// How it scrolls while focused; `None` when it fits.
    scroll: Option<CaptionScroll>,
    scrolling: RefCell<Option<Scrolling>>,
}

/// Two copies of the whole title in a clip over the line, and the clip hiding the cut line.
struct Scrolling {
    clip: ContainerVisual,
    _title: Drawn,
    _copy: SpriteVisual,
    hide: InsetClip,
}

impl Caption {
    /// `line`, which is `title` drawn in `style`, starting at `at` in its card with `width` pixels to scroll in. A title
    /// that may take more than one line stays still.
    pub fn new(
        gfx: &Graphics,
        scale: f32,
        (title, style): (&str, Text<'static>),
        line: Drawn,
        at: (f32, f32),
        width: f32,
    ) -> Result<Self> {
        line.place(at.0, at.1)?;
        line.visual.SetOpacity(color::TERTIARY_OPACITY)?;
        let whole = gfx.text_width(&Text {
            text: title,
            ..style
        })?;
        let cut = style.max_lines == 1 && whole > style.max_width;
        Ok(Self {
            line,
            title: title.to_owned(),
            style,
            at,
            width,
            scroll: cut.then(|| caption_scroll(whole, width, scale)).flatten(),
            scrolling: RefCell::new(None),
        })
    }

    /// Bright (focused) or at rest in `card`; a focused line that doesn't fit scrolls. Calling it again with the same
    /// `focused` changes nothing.
    pub fn set_focused(
        &self,
        gfx: &Graphics,
        motion: &Motion,
        card: &ContainerVisual,
        focused: bool,
    ) -> Result<()> {
        let to = if focused {
            1.0
        } else {
            color::TERTIARY_OPACITY
        };
        motion.fade(&self.line.visual.cast()?, to, timing::FOCUS)?;
        if focused {
            if self.scrolling.borrow().is_none()
                && let Some(scroll) = self.scroll
            {
                let started = self.start_scroll(gfx, card, &scroll)?;
                *self.scrolling.borrow_mut() = Some(started);
            }
        } else if let Some(scrolling) = self.scrolling.borrow_mut().take() {
            card.Children()?.Remove(&scrolling.clip)?;
            scrolling.hide.StopAnimation(h!("RightInset"))?;
            self.line.visual.SetClip(None::<&CompositionClip>)?;
        }
        Ok(())
    }

    // As CardCaptionScroll: the cut line shows for the start delay, then the whole title in its place moves.
    fn start_scroll(
        &self,
        gfx: &Graphics,
        card: &ContainerVisual,
        scroll: &CaptionScroll,
    ) -> Result<Scrolling> {
        let compositor = &gfx.compositor;
        let title = gfx.text(&Text {
            text: &self.title,
            max_width: scroll.repeat,
            ..self.style
        })?;
        let inset = title.inset as f32;
        let size = title.visual.Size()?;
        let clip = compositor.CreateContainerVisual()?;
        clip.SetSize(Vector2 {
            X: self.width,
            Y: size.Y,
        })?;
        clip.SetOffset(point(self.at.0, self.at.1 - inset))?;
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
        card.Children()?.InsertAtTop(&clip)?;

        let delay: windows::Foundation::TimeSpan =
            Duration::from_secs_f32(CAPTION_START_DELAY).into();
        let linear = compositor.CreateLinearEasingFunction()?;
        // The swap: the copy shows and the cut line is clipped away at the same frame.
        let show = compositor.CreateScalarKeyFrameAnimation()?;
        show.InsertKeyFrameWithEasingFunction(1.0, 1.0, &linear)?;
        show.SetDuration(Duration::from_millis(1).into())?;
        show.SetDelayTime(delay)?;
        clip.StartAnimation(h!("Opacity"), &show)?;
        let hide = compositor.CreateInsetClip()?;
        self.line.visual.SetClip(&hide)?;
        let away = compositor.CreateScalarKeyFrameAnimation()?;
        away.InsertKeyFrameWithEasingFunction(1.0, size.X + self.width, &linear)?;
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
}
