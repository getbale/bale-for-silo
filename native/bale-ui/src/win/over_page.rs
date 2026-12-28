//! Draws what stands over a page (sizes and places in `crate::over_page`), in a container over the page and its bar. It has no
//! keys of its own. One per thread: the page on screen is the only one that has something over it.

use std::path::{Path, PathBuf};
use std::time::Duration;

use windows::UI::Composition::{
    AnimationIterationBehavior, ContainerVisual, SpriteVisual, Visual, VisualCollection,
};
use windows_core::{Interface, Result, h};
use windows_numerics::Vector2;

use super::gfx::{Drawn, Graphics, point};
use super::motion::Motion;
use super::pictures::decode_now;
use super::text::{Font, Text};
use crate::layout::{Layout, TextSize, XBOX, color, scale_for};
use crate::log;
use crate::over_page::{
    self, BUTTON_EDGE, BUTTON_FOCUSED_INK, BUTTON_GROUND, BUTTON_LINE, BUTTON_TEXT, Content, Cover,
    NOTICE_INK, RETRY, Rect, SEGMENT, STILL_SEGMENT, SWEEP_MS, TRACK, WARNING_GROUND, WARNING_INK,
    WARNING_LINES, WARNING_TEXT, WORDMARK,
};

super::slot::page_slot!(OverPageView);

pub struct OverPageView {
    gfx: Graphics,
    root: ContainerVisual,
    /// The app's own files.
    assets: PathBuf,
    /// In pixels.
    window: (f32, f32),
    content: Content,
    drawn: Vec<Drawn>,
}

/// Opens it in `place`, which lies over the whole page and its bar. `window`: the page's size in pixels. It shows nothing yet.
pub fn open(place: &ContainerVisual, window: (f32, f32), assets: &Path) -> Result<()> {
    install(OverPageView {
        gfx: Graphics::new(&place.Compositor()?, &assets.join("Fonts"))?,
        root: place.clone(),
        assets: assets.to_path_buf(),
        window,
        content: Content::default(),
        drawn: Vec::new(),
    });
    Ok(())
}

pub fn set(content: Content) {
    with("over the page", |view| view.set(content));
}

pub fn resize(window: (f32, f32)) {
    with("over the page resize", |view| view.resize(window));
}

/// What it shows, for the debug server.
pub fn shown() -> Content {
    with("over the page stats", |view| Ok(view.content.clone())).unwrap_or_default()
}

/// Where and how large one drawing is made.
struct Ground<'a> {
    gfx: &'a Graphics,
    children: VisualCollection,
    window: (f32, f32),
    /// Pixels per epx.
    scale: f32,
}

impl OverPageView {
    fn set(&mut self, content: Content) -> Result<()> {
        if content == self.content {
            return Ok(());
        }
        self.content = content;
        self.draw()
    }

    fn resize(&mut self, window: (f32, f32)) -> Result<()> {
        if window == self.window {
            return Ok(());
        }
        self.window = window;
        self.draw()
    }

    pub fn recover(&mut self) {
        if self.gfx.is_lost() {
            log::write("graphics device lost: rebuilding what is over the page");
            if self.gfx.recreate_device().is_ok()
                && let Err(error) = self.draw()
            {
                log::write(&format!("over the page: {error}"));
            }
        }
    }

    fn draw(&mut self) -> Result<()> {
        let children = self.root.Children()?;
        children.RemoveAll()?;
        self.drawn.clear();
        let layout = Layout::new(XBOX);
        let ground = Ground {
            gfx: &self.gfx,
            children,
            window: self.window,
            scale: scale_for(self.window, &XBOX),
        };
        let content = &self.content;
        if let Some(notice) = &content.notice {
            self.drawn.push(ground.notice(&layout, notice)?);
        }
        if let Some(warning) = &content.warning {
            let has_focus = content.retry_has_focus && !matches!(content.cover, Cover::Error(_));
            self.drawn.extend(ground.warning(warning, has_focus)?);
        }
        match &content.cover {
            Cover::None => {}
            Cover::Start { mark } => {
                let wordmark = self.assets.join("StartupWordmark.png");
                self.drawn.extend(ground.start(&layout, &wordmark, *mark)?);
            }
            Cover::Error(message) => {
                let error = ground.error(&layout, message, content.retry_has_focus)?;
                self.drawn.extend(error);
            }
        }
        Ok(())
    }
}

impl Ground<'_> {
    fn px(&self, epx: f32) -> f32 {
        (epx * self.scale).round()
    }

    fn window_epx(&self) -> (f32, f32) {
        (self.window.0 / self.scale, self.window.1 / self.scale)
    }

    fn line<'a>(&self, text: &'a str, font: Font<&'a str>, size: TextSize, ink: u32) -> Text<'a> {
        Text {
            text,
            font,
            size: size.size * self.scale,
            line: self.px(size.line),
            color: ink,
            max_width: self.window.0,
            max_lines: 1,
            spacing: 0.0,
        }
    }

    fn put(&self, drawn: &Drawn, at: Rect) -> Result<()> {
        drawn.place(self.px(at[0]), self.px(at[1]))?;
        self.children.InsertAtTop(&drawn.visual)
    }

    /// The colour under a line, or a button's.
    fn fill(&self, ink: u32, at: Rect) -> Result<SpriteVisual> {
        let fill = self.gfx.fill(ink, self.px(at[2]), self.px(at[3]))?;
        fill.SetOffset(point(self.px(at[0]), self.px(at[1])))?;
        self.children.InsertAtTop(&fill)?;
        Ok(fill)
    }

    fn notice(&self, layout: &Layout, text: &str) -> Result<Drawn> {
        let at = over_page::notice(layout);
        let line = Text {
            max_width: self.px(at[2]),
            ..self.line(text, Font::Regular, layout.caption, NOTICE_INK)
        };
        let drawn = self.gfx.text(&line)?;
        self.put(&drawn, at)?;
        Ok(drawn)
    }

    fn warning(&self, text: &str, has_focus: bool) -> Result<[Drawn; 2]> {
        let ink = if has_focus {
            BUTTON_FOCUSED_INK
        } else {
            WARNING_INK
        };
        let label = self.line(RETRY, Font::Semibold, BUTTON_TEXT, ink);
        let label_width = self.gfx.advance(&label)?.ceil() / self.scale;
        let window = self.window_epx();
        let room = over_page::warning_room(window, label_width);
        let words = Text {
            max_width: self.px(room),
            max_lines: WARNING_LINES,
            ..self.line(text, Font::Regular, WARNING_TEXT, WARNING_INK)
        };
        let lines = self.gfx.line_count(&words)?.clamp(1, WARNING_LINES);
        let at = over_page::warning(window, label_width, lines);
        self.fill(WARNING_GROUND, at.ground)?;
        self.button(at.button, has_focus)?;
        let (words, label) = (self.gfx.text(&words)?, self.gfx.text(&label)?);
        self.put(&words, at.text)?;
        self.put(&label, at.label)?;
        Ok([words, label])
    }

    /// The hairline is around the colour, not over it, as XAML draws a border.
    fn button(&self, at: Rect, has_focus: bool) -> Result<()> {
        let line = (BUTTON_LINE * self.scale).max(1.0).round();
        let (width, height) = (self.px(at[2]), self.px(at[3]));
        let ink = if has_focus {
            WARNING_INK
        } else {
            BUTTON_GROUND
        };
        let (inner_width, inner_height) = (width - 2.0 * line, height - 2.0 * line);
        let body = self.gfx.fill(ink, inner_width, inner_height)?;
        let round = inner_height / 2.0;
        body.SetClip(&self.gfx.rounded_clip(inner_width, inner_height, round)?)?;
        let (left, top) = (self.px(at[0]), self.px(at[1]));
        body.SetOffset(point(left + line, top + line))?;
        self.children.InsertAtTop(&body)?;
        let edge = self
            .gfx
            .outline_in(BUTTON_EDGE, width, height, height / 2.0, line)?;
        edge.SetOffset(point(left, top))?;
        self.children.InsertAtTop(&edge)
    }

    /// Bale's start screen covers everything.
    fn start(&self, layout: &Layout, wordmark: &Path, mark: u32) -> Result<Option<Drawn>> {
        let window = self.window_epx();
        self.fill(color::PAGE, [0.0, 0.0, window.0, window.1])?;
        self.start_bar(over_page::start_bar(layout, window), mark)?;
        // Without its picture the bar says that Bale is starting.
        match self.wordmark(wordmark, over_page::wordmark(window)) {
            Ok(drawn) => Ok(Some(drawn)),
            Err(error) => {
                log::write(&format!("start screen: no wordmark: {error}"));
                Ok(None)
            }
        }
    }

    /// It is centred to the half pixel, and not moved to a whole one.
    fn wordmark(&self, file: &Path, at: Rect) -> Result<Drawn> {
        let failed =
            |why: String| windows_core::Error::new(windows::Win32::Foundation::E_FAIL, why);
        let bytes = std::fs::read(file).map_err(|error| failed(error.to_string()))?;
        let drawn = self
            .gfx
            .picture(&decode_now(&bytes, WORDMARK).map_err(failed)?)?;
        let [left, top, width, height] = at.map(|epx| epx * self.scale);
        drawn.visual.SetSize(Vector2 {
            X: width,
            Y: height,
        })?;
        drawn.visual.SetOffset(point(left, top))?;
        self.children.InsertAtTop(&drawn.visual)?;
        Ok(drawn)
    }

    fn start_bar(&self, at: Rect, mark: u32) -> Result<()> {
        let compositor = &self.gfx.compositor;
        let (width, height) = (self.px(at[2]), self.px(at[3]));
        let slot = compositor.CreateContainerVisual()?;
        slot.SetSize(Vector2 {
            X: width,
            Y: height,
        })?;
        slot.SetOffset(point(self.px(at[0]), self.px(at[1])))?;
        slot.SetClip(&compositor.CreateInsetClip()?)?;
        let track = self.gfx.fill(TRACK, width, height)?;
        track.SetClip(&self.gfx.rounded_clip(width, height, height / 2.0)?)?;
        slot.Children()?.InsertAtTop(&track)?;
        let is_animated = Motion::new(compositor)?.is_animated();
        let share = if is_animated { SEGMENT } else { STILL_SEGMENT };
        let length = self.px(at[2] * share);
        let segment = self.gfx.fill(mark, length, height)?;
        segment.SetClip(&self.gfx.rounded_clip(length, height, height / 2.0)?)?;
        slot.Children()?.InsertAtTop(&segment)?;
        self.children.InsertAtTop(&slot)?;
        if is_animated {
            sweep(&segment.cast()?, -length, width)?;
        }
        Ok(())
    }

    fn error(&self, layout: &Layout, message: &str, has_focus: bool) -> Result<Vec<Drawn>> {
        let top = ((self.window.1 - self.px(layout.heading.line)) / 2.0).round();
        super::grid::draw_error(
            self.gfx,
            &self.children,
            (self.window.0, top),
            (layout, self.scale),
            message,
            has_focus.then_some(0),
            [RETRY],
        )
    }
}

/// Over and over, slow at both ends.
fn sweep(visual: &Visual, from: f32, to: f32) -> Result<()> {
    let compositor = visual.Compositor()?;
    let run = compositor.CreateScalarKeyFrameAnimation()?;
    // SineEase EaseInOut.
    let sine = compositor.CreateCubicBezierEasingFunction(
        Vector2 { X: 0.37, Y: 0.0 },
        Vector2 { X: 0.63, Y: 1.0 },
    )?;
    run.InsertKeyFrame(0.0, from)?;
    run.InsertKeyFrameWithEasingFunction(1.0, to, &sine)?;
    run.SetDuration(Duration::from_millis(SWEEP_MS).into())?;
    run.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
    visual.StartAnimation(h!("Offset.X"), &run)
}
