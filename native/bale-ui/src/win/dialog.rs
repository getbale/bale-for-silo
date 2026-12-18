//! The modal dialog (ui-components.md B.3; SkylineModalDialog in its LayoutV2 look), drawn for a host that keeps
//! what the buttons do: the dialog scrim over the window, the dialog surface centred, the title (semibold, centred),
//! the message (tertiary ink, left-aligned, its block centred), and one row of buttons a button high, M apart, centred:
//! the rest fill, white with dark text when focused (a destructive label red on both) and the focus ring around it.
//! It has a slot of its own beside the page's, so it opens over a Rust page as over a XAML one. Events: focus, a
//! button chosen.

use std::sync::Arc;

use windows::UI::Composition::{Compositor, ContainerVisual, Visual};
use windows_core::{Interface, Result};
use windows_numerics::Vector2;

use super::gfx::{Drawn, Graphics, Shade, point};
use super::motion::Motion;
use super::system::{GpuMemory, Memory, UiThread};
use super::text::{Font, Text};
use crate::dialog::{BACKSPACE, Buttons, Keypad, Move, Reader, ReaderScroll, pin_places};
use crate::input::Action;
use crate::layout::timing;
use crate::layout::{Layout, XBOX, color, scale_for};
use crate::log;
use crate::trueline::{Item as Part, Rect, Screen};

super::slot::page_slot!(DialogView);

/// ui-tokens `dialog`: the scrim's opacity and the surface; SkylineModalDialog.LayoutV2's fills and inks.
const SCRIM: f32 = 0.62;
const SURFACE: u32 = 0xFF1B_1D22;
const REST_FILL: u32 = 0x1AFF_FFFF;
const FOCUSED_TEXT: u32 = 0xFF11_1111;
const DANGER_LIGHT: u32 = 0xFFD2_2F3F;
const DANGER_DARK: u32 = 0xFFFF_6B78;
const TERTIARY: u32 = 0xFFC8_CCD2;
/// A disabled button's opacity.
const DISABLED: f32 = 0.4;
/// The message's lines at most: the dialog's inner height bounds them further.
const MESSAGE_LINES: u32 = 12;
/// Floating-surface shadow from ui-tokens, in Xbox epx.
const READER_SHADE: Shade = Shade {
    color: 0xFF00_0000,
    opacity: 0.50,
    blur: 40.0,
    y: 12.0,
};

pub use crate::dialog::{Button, Content, Pin, Places, Qr};

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Focus(usize, String),
    Choose(usize),
}

pub struct DialogView {
    gfx: Graphics,
    motion: Motion,
    reader_scroll: ReaderScroll,
    reader_lines: Option<ContainerVisual>,
    ui: UiThread,
    events: Arc<dyn Fn(Event) + Send + Sync>,
    layer: ContainerVisual,
    window: (f32, f32),
    content: Content,
    model: Buttons,
    keypad: Keypad,
    active: bool,
    rebuilding: bool,
    pictures: super::round::Pictures,
    _drawn: Vec<Drawn>,
    marks: Vec<(String, String, [f32; 4])>,
}

impl DialogView {
    pub fn new(
        compositor: &Compositor,
        root: &ContainerVisual,
        window: (f32, f32),
        fonts: &std::path::Path,
        ui: UiThread,
        events: Arc<dyn Fn(Event) + Send + Sync>,
    ) -> Result<Self> {
        let gfx = Graphics::new(compositor, fonts)?;
        let layer = compositor.CreateContainerVisual()?;
        root.Children()?.InsertAtTop(&layer)?;
        Ok(Self {
            gfx,
            motion: Motion::new(compositor)?,
            reader_scroll: ReaderScroll::default(),
            reader_lines: None,
            ui,
            events,
            layer,
            window,
            content: Content::default(),
            model: Buttons::default(),
            keypad: Keypad::default(),
            active: true,
            rebuilding: false,
            pictures: super::round::Pictures::default(),
            _drawn: Vec::new(),
            marks: Vec::new(),
        })
    }

    fn send(&self, event: Event) {
        let events = self.events.clone();
        self.ui.post(move || events(event));
    }

    fn scale(&self) -> f32 {
        scale_for(self.window, &XBOX)
    }

    fn px(&self, epx: f32) -> f32 {
        (epx * self.scale()).round()
    }

    /// The dialog as the host has it now; focus goes to its start button when the buttons changed.
    pub fn set(&mut self, content: Content) -> Result<()> {
        if content == self.content {
            return Ok(());
        }
        if content.pin.is_some() != self.content.pin.is_some() {
            self.keypad.reset();
        }
        if content
            .reader
            .as_ref()
            .and_then(|body| body.synopsis.as_ref())
            != self
                .content
                .reader
                .as_ref()
                .and_then(|body| body.synopsis.as_ref())
            || content.scroll != self.content.scroll
            || (content.scroll && content.message != self.content.message)
        {
            self.reader_scroll = ReaderScroll::default();
        }
        let restart = content.buttons != self.content.buttons
            || content.focus != self.content.focus
            || content.title != self.content.title;
        let at = if restart {
            content.focus
        } else {
            self.model.at()
        };
        self.content = content;
        self.model.set(self.content.buttons.len(), at);
        self.draw()?;
        self.tell();
        Ok(())
    }

    pub fn input(&mut self, action: Action) -> Result<Move> {
        if self.content.pin.is_some() {
            let moved = self.keypad.apply(action);
            match moved {
                Move::Moved => {
                    self.draw()?;
                    self.tell();
                }
                Move::Choose(key) => self.send(Event::Choose(key)),
                _ => {}
            }
            return Ok(moved);
        }
        if let Some(lines) = &self.reader_lines {
            let line = self.px(Layout::new(XBOX).body.line);
            if let Some(target) = self.reader_scroll.step(action, line) {
                self.motion
                    .slide_y(&lines.cast::<Visual>()?, -target, timing::SCROLL)?;
                return Ok(Move::Moved);
            }
        }
        let moved = self.model.apply(action);
        match moved {
            Move::Moved => {
                self.draw()?;
                self.tell();
            }
            Move::Choose(i) => {
                if !self.content.buttons.get(i).is_some_and(|b| b.enabled) {
                    return Ok(Move::Nothing);
                }
                self.send(Event::Choose(i));
            }
            _ => {}
        }
        Ok(moved)
    }

    fn tell(&self) {
        self.send(Event::Focus(self.at(), self.focus_name()));
    }

    fn key_label(key: usize) -> String {
        if key == BACKSPACE {
            "Backspace".into()
        } else {
            key.to_string()
        }
    }

    pub fn focus_name(&self) -> String {
        if self.content.pin.is_some() {
            return Self::key_label(self.keypad.focused());
        }
        self.content
            .buttons
            .get(self.model.at())
            .map(|b| b.label.clone())
            .unwrap_or_default()
    }

    /// The focused button, or on the PIN pad the focused key (0–9, 10 Backspace).
    pub fn at(&self) -> usize {
        if self.content.pin.is_some() {
            self.keypad.focused()
        } else {
            self.model.at()
        }
    }

    /// The buttons, the title's and the message's presence, the card's rect in epx.
    pub fn stats(&self) -> (usize, String, bool, [f32; 4]) {
        let card = self
            .marks
            .iter()
            .find(|(id, _, _)| id == "card")
            .map_or([0.0; 4], |(_, _, r)| r.map(|v| v / self.scale()));
        (
            self.content.buttons.len(),
            self.content.title.clone(),
            self.content.message.is_some(),
            card,
        )
    }

    pub fn avatar_status(&self) -> Option<bool> {
        let pin = self.content.pin.as_ref()?;
        Some(self.pictures.loaded(&pin.avatar.path))
    }

    pub fn kind(&self) -> &'static str {
        if self.content.reader.is_some() {
            "reader"
        } else if self.content.qr.is_some() {
            "link-qr"
        } else if self.content.pin.is_some() {
            "pin"
        } else {
            "confirmation"
        }
    }

    pub fn reader_stats(&self) -> Option<(f32, f32)> {
        self.content.reader.as_ref().map(|_| {
            (
                self.reader_scroll.target() / self.scale(),
                self.reader_scroll.limit() / self.scale(),
            )
        })
    }

    /// A text style; the caller puts its text in.
    fn style(
        &self,
        font: Font,
        size: crate::layout::TextSize,
        ink: u32,
        width: f32,
        lines: u32,
    ) -> Text<'static> {
        Text {
            text: "",
            font,
            size: size.size * self.scale(),
            line: self.px(size.line),
            color: ink,
            max_width: width.max(1.0),
            max_lines: lines,
            spacing: 0.0,
        }
    }

    fn draw(&mut self) -> Result<()> {
        self.layer.Children()?.RemoveAll()?;
        self.marks.clear();
        self.reader_lines = None;
        if let Some(pin) = self.content.pin.clone() {
            return self.draw_pin(&pin);
        }
        if self.content.buttons.is_empty() {
            self._drawn = Vec::new();
            return Ok(());
        }
        let layout = Layout::new(XBOX);
        let p = self.content.places.clone();
        let (width, height) = self.window;
        let compositor = self.gfx.compositor.clone();
        let mut drawn = Vec::new();
        let layer = self.layer.Children()?;
        layer.InsertAtTop(&self.gfx.fill(
            color::with_alpha(0xFF00_0000, SCRIM),
            width,
            height,
        )?)?;

        let pad = self.px(layout.dialog_padding);
        let card_w = self.px(p.width);
        let inner = self.px(p.inner).min(card_w - 2.0 * pad);
        // The title, wrapped and centred line by line as one block: a title is one line in practice.
        let title_text = Text {
            text: &self.content.title,
            ..self.style(
                Font::Semibold,
                layout.dialog_title,
                color::PRIMARY,
                inner,
                3,
            )
        };
        let title_h = self.gfx.text_height(&title_text)?;
        let title = if self.content.reader.is_some() {
            self.gfx.text_centered(&title_text)?
        } else {
            self.gfx.text(&title_text)?
        };
        let title_w = title.visual.Size()?.X - 2.0 * title.inset as f32;
        let mut y = pad + title_h;
        // The message, under S.
        let most = self.px(layout.dialog_inner_max_height)
            - title_h
            - self.px(layout.gap_s)
            - self.px(layout.gap_l)
            - self.px(layout.button_height);
        let scrolled = match self.content.message.clone() {
            Some(message)
                if self.content.scroll
                    && self.content.reader.is_none()
                    && !message.trim().is_empty() =>
            {
                Some(self.draw_scrolled_message(&message, &mut y, inner, &layout, &mut drawn)?)
            }
            _ => None,
        };
        let message = match &self.content.message {
            Some(message)
                if !self.content.scroll
                    && self.content.reader.is_none()
                    && !message.trim().is_empty() =>
            {
                let line = self.px(layout.body.line).max(1.0);
                let lines = ((most / line).floor() as u32).clamp(1, MESSAGE_LINES);
                let text = Text {
                    text: message,
                    ..self.style(Font::Regular, layout.body, TERTIARY, inner, lines)
                };
                let h = self.gfx.text_height(&text)?;
                let drawn = self.gfx.text(&text)?;
                let w = drawn.visual.Size()?.X - 2.0 * drawn.inset as f32;
                y += self.px(layout.gap_s);
                let top = y;
                y += h;
                Some((drawn, w, top))
            }
            _ => None,
        };
        // The link dialog's body under the text: the QR in its white frame, the address under it.
        let qr = match self.content.qr.clone() {
            Some(qr) => {
                let frame = self.px(qr.frame);
                let side = (frame - 2.0 * self.px(qr.pad)).max(1.0);
                let code = self.gfx.svg(qr.svg.as_bytes(), side as u32)?;
                let text = Text {
                    text: &qr.address,
                    ..self.style(
                        Font::Regular,
                        layout.caption,
                        color::PRIMARY,
                        self.px(qr.address_width).min(inner),
                        3,
                    )
                };
                let address_h = self.gfx.text_height(&text)?;
                let address = self.gfx.text_centered(&text)?;
                let address_w = address.visual.Size()?.X - 2.0 * address.inset as f32;
                let top = y;
                y += frame + self.px(qr.gap) + address_h;
                Some((qr, frame, side, code, address, address_w, top))
            }
            None => None,
        };
        let reader = self
            .content
            .reader
            .clone()
            .map(|body| self.draw_reader(&body, &mut y, inner, &layout, &mut drawn))
            .transpose()?;
        // The buttons, L under the text.
        y += self.px(layout.gap_l);
        let buttons_top = y;
        let button_h = self.px(layout.button_height);
        let card_h = y + button_h + pad;
        let (x0, y0) = (
            ((width - card_w) / 2.0).round(),
            ((height - card_h) / 2.0).round(),
        );
        let card = compositor.CreateContainerVisual()?;
        card.SetOffset(point(x0, y0))?;
        if reader.is_some() {
            let scale = self.scale();
            let (shadow, mask) = self.gfx.panel_shadow(
                (p.width, card_h / scale),
                layout.dialog_radius,
                scale,
                &[READER_SHADE],
            )?;
            card.Children()?.InsertAtTop(&shadow)?;
            drawn.push(mask);
        }
        let surface = self.gfx.fill(SURFACE, card_w, card_h)?;
        surface.SetClip(&self.gfx.rounded_clip(
            card_w,
            card_h,
            self.px(layout.dialog_radius),
        )?)?;
        card.Children()?.InsertAtTop(&surface)?;
        title.place(((card_w - title_w) / 2.0).round(), pad)?;
        card.Children()?.InsertAtTop(&title.visual)?;
        self.marks.push((
            "title".into(),
            self.content.title.clone(),
            [
                x0 + ((card_w - title_w) / 2.0).round(),
                y0 + pad,
                title_w,
                title_h,
            ],
        ));
        drawn.push(title);
        if let Some(body) = reader {
            card.Children()?.InsertAtTop(&body)?;
        }
        if let Some(body) = scrolled {
            card.Children()?.InsertAtTop(&body)?;
        }
        if let Some((text, w, top)) = message {
            text.place(((card_w - w) / 2.0).round(), top)?;
            card.Children()?.InsertAtTop(&text.visual)?;
            drawn.push(text);
        }
        if let Some((qr, frame, side, code, address, address_w, top)) = qr {
            let x = ((card_w - frame) / 2.0).round();
            let white = self.gfx.fill(color::PRIMARY, frame, frame)?;
            white.SetClip(&self.gfx.rounded_clip(frame, frame, self.px(qr.radius))?)?;
            white.SetOffset(point(x, top))?;
            card.Children()?.InsertAtTop(&white)?;
            let inset = ((frame - side) / 2.0).round();
            code.place(x + inset, top + inset)?;
            card.Children()?.InsertAtTop(&code.visual)?;
            self.marks.push((
                "qr".into(),
                qr.address.clone(),
                [x0 + x, y0 + top, frame, frame],
            ));
            drawn.push(code);
            address.place(
                ((card_w - address_w) / 2.0).round(),
                top + frame + self.px(qr.gap),
            )?;
            card.Children()?.InsertAtTop(&address.visual)?;
            drawn.push(address);
        }
        let count = self.content.buttons.len() as f32;
        let button_w = self.px(p.button_width);
        let gap = self.px(layout.gap_m);
        let row_w = count * button_w + (count - 1.0) * gap;
        let radius = self.px(p.button_radius);
        let focus = self.active.then(|| self.model.at());
        for (k, button) in self.content.buttons.clone().iter().enumerate() {
            let focused = focus == Some(k);
            let x = ((card_w - row_w) / 2.0).round() + k as f32 * (button_w + gap);
            let visual = compositor.CreateContainerVisual()?;
            visual.SetOffset(point(x, buttons_top))?;
            let fill = self.gfx.fill(
                if focused { color::PRIMARY } else { REST_FILL },
                button_w,
                button_h,
            )?;
            fill.SetClip(&self.gfx.rounded_clip(button_w, button_h, radius)?)?;
            visual.Children()?.InsertAtTop(&fill)?;
            let ink = match (focused, button.destructive) {
                (true, true) => DANGER_LIGHT,
                (true, false) => FOCUSED_TEXT,
                (false, true) => DANGER_DARK,
                (false, false) => color::PRIMARY,
            };
            let label_text = Text {
                text: &button.label,
                ..self.style(
                    Font::Semibold,
                    layout.body,
                    ink,
                    button_w - 2.0 * self.px(layout.gap_s),
                    1,
                )
            };
            let label = self.gfx.text(&label_text)?;
            let label_w = label.visual.Size()?.X - 2.0 * label.inset as f32;
            label.place(
                ((button_w - label_w) / 2.0).round(),
                ((button_h - self.px(layout.body.line)) / 2.0).round() - self.px(layout.label_lift),
            )?;
            visual.Children()?.InsertAtTop(&label.visual)?;
            drawn.push(label);
            if focused {
                let reach = self.px(layout.focus_reach);
                let ring = self.gfx.outline(
                    button_w + 2.0 * reach,
                    button_h + 2.0 * reach,
                    radius + reach,
                    self.px(layout.focus_line),
                )?;
                ring.SetOffset(point(-reach, -reach))?;
                visual.Children()?.InsertAtTop(&ring)?;
            }
            if !button.enabled {
                visual.SetOpacity(DISABLED)?;
            }
            card.Children()?.InsertAtTop(&visual)?;
            self.marks.push((
                format!("button{k}"),
                button.label.clone(),
                [x0 + x, y0 + buttons_top, button_w, button_h],
            ));
        }
        layer.InsertAtTop(&card)?;
        self.marks.push((
            "card".into(),
            self.content.title.clone(),
            [x0, y0, card_w, card_h],
        ));
        self._drawn = drawn;
        Ok(())
    }

    /// A message that scrolls: S under the title, tertiary and left-aligned in the inner width, in a viewport that ends
    /// where the buttons need their room; Up/Down move it three lines (`ReaderScroll`).
    fn draw_scrolled_message(
        &mut self,
        message: &str,
        y: &mut f32,
        inner: f32,
        layout: &Layout,
        drawn: &mut Vec<Drawn>,
    ) -> Result<ContainerVisual> {
        let pad = self.px(layout.dialog_padding);
        let line = self.px(layout.body.line).max(1.0);
        let text = Text {
            text: message,
            ..self.style(
                Font::Regular,
                layout.body,
                TERTIARY,
                inner,
                whole_text_lines(message),
            )
        };
        let (tiles, height) = self.gfx.text_tiles(&text)?;
        *y += self.px(layout.gap_s);
        let inner_bottom = self.px(layout.dialog_inner_max_height) + pad;
        let reserved = self.px(layout.gap_l) + self.px(layout.button_height);
        let visible = height.min((inner_bottom - reserved - *y).max(line));
        self.reader_scroll.resize(height, visible);
        let clip = self.gfx.compositor.CreateContainerVisual()?;
        clip.SetOffset(point(pad, *y))?;
        clip.SetSize(Vector2 {
            X: inner,
            Y: visible,
        })?;
        clip.SetClip(&self.gfx.compositor.CreateInsetClip()?)?;
        let lines = self.gfx.compositor.CreateContainerVisual()?;
        lines.SetOffset(point(0.0, -self.reader_scroll.target()))?;
        for tile in &tiles {
            lines.Children()?.InsertAtTop(&tile.visual)?;
        }
        clip.Children()?.InsertAtTop(&lines)?;
        self.reader_lines = Some(lines);
        drawn.extend(tiles);
        *y += visible;
        Ok(clip)
    }

    /// Keep metadata and Close outside the synopsis viewport. Only the text layer translates.
    fn draw_reader(
        &mut self,
        body: &Reader,
        y: &mut f32,
        inner: f32,
        layout: &Layout,
        drawn: &mut Vec<Drawn>,
    ) -> Result<ContainerVisual> {
        let details = self.gfx.compositor.CreateContainerVisual()?;
        let pad = self.px(layout.dialog_padding);
        details.SetOffset(point(pad, 0.0))?;
        let line = self.px(layout.body.line).max(1.0);
        for (paragraph, font, ink, gap) in [
            (&body.facts, Font::Regular, color::QUATERNARY, layout.gap_s),
            (&body.tagline, Font::Italic, color::SECONDARY, layout.gap_m),
        ] {
            if let Some(text) = paragraph {
                let text = Text {
                    text,
                    ..self.style(font, layout.body, ink, inner, whole_text_lines(text))
                };
                let part = self.gfx.text_centered(&text)?;
                *y += self.px(gap);
                super::grid::centre(&part, inner, *y)?;
                *y += self.gfx.text_height(&text)?;
                details.Children()?.InsertAtTop(&part.visual)?;
                drawn.push(part);
            }
        }
        if let Some(synopsis) = &body.synopsis {
            let text = Text {
                text: synopsis,
                ..self.style(
                    Font::Regular,
                    layout.body,
                    color::PRIMARY,
                    inner,
                    whole_text_lines(synopsis),
                )
            };
            let (tiles, height) = self.gfx.text_tiles(&text)?;
            *y += self.px(layout.gap_s);
            let inner_bottom = self.px(layout.dialog_inner_max_height) + pad;
            let reserved = self.px(layout.gap_l) + self.px(layout.button_height);
            let visible = height.min((inner_bottom - reserved - *y).max(line));
            self.reader_scroll.resize(height, visible);
            let clip = self.gfx.compositor.CreateContainerVisual()?;
            clip.SetOffset(point(0.0, *y))?;
            clip.SetSize(Vector2 {
                X: inner,
                Y: visible,
            })?;
            clip.SetClip(&self.gfx.compositor.CreateInsetClip()?)?;
            let lines = self.gfx.compositor.CreateContainerVisual()?;
            lines.SetOffset(point(0.0, -self.reader_scroll.target()))?;
            for tile in &tiles {
                lines.Children()?.InsertAtTop(&tile.visual)?;
            }
            clip.Children()?.InsertAtTop(&lines)?;
            details.Children()?.InsertAtTop(&clip)?;
            self.reader_lines = Some(lines);
            drawn.extend(tiles);
            *y += visible;
        } else {
            self.reader_scroll.resize(0.0, 0.0);
        }
        Ok(details)
    }

    /// The PIN pad: the scrim, the card's surface, the name, the status (the destructive ink on an error), four dots
    /// (filled for each digit typed, a ring otherwise) and the keypad of round keys, white when focused, the ring
    /// around the focused one. The places are the host's card's.
    fn draw_pin(&mut self, pin: &Pin) -> Result<()> {
        let layout = Layout::new(XBOX);
        let (width, height) = self.window;
        let compositor = self.gfx.compositor.clone();
        let layer = self.layer.Children()?;
        let mut drawn = Vec::new();
        layer.InsertAtTop(&self.gfx.fill(
            color::with_alpha(0xFF00_0000, SCRIM),
            width,
            height,
        )?)?;
        let inner = self.px(pin.width) - 2.0 * self.px(layout.gap_l);
        let status = self.gfx.text(&Text {
            text: &pin.status,
            ..self.style(
                Font::Regular,
                layout.body,
                if pin.error { DANGER_DARK } else { TERTIARY },
                inner,
                3,
            )
        })?;
        let status_height = self.gfx.text_height(&Text {
            text: &pin.status,
            ..self.style(Font::Regular, layout.body, TERTIARY, inner, 3)
        })? / self.scale();
        let window = (width / self.scale(), height / self.scale());
        let places = pin_places(&layout, window, pin, status_height);
        let [cx, cy, cw, ch] = places.card.map(|v| self.px(v));
        let surface = self.gfx.fill(SURFACE, cw, ch)?;
        surface.SetClip(&self.gfx.rounded_clip(cw, ch, self.px(pin.radius))?)?;
        surface.SetOffset(point(cx, cy))?;
        layer.InsertAtTop(&surface)?;
        self.marks
            .push(("card".into(), pin.name.clone(), [cx, cy, cw, ch]));
        let rect = places.picture.map(|v| self.px(v));
        self.pictures
            .profile(&self.gfx, &self.layer, &pin.avatar, rect, &mut drawn)?;
        let centred = |drawn: &Drawn, top: f32| -> Result<()> {
            let w = drawn.visual.Size()?.X - 2.0 * drawn.inset as f32;
            drawn.place(cx + ((cw - w) / 2.0).round(), self.px(top))
        };
        if !pin.name.is_empty() {
            let name = self.gfx.text(&Text {
                text: &pin.name,
                ..self.style(Font::Semibold, layout.heading, color::PRIMARY, inner, 1)
            })?;
            centred(&name, places.name_top)?;
            layer.InsertAtTop(&name.visual)?;
            drawn.push(name);
        }
        centred(&status, places.status_top)?;
        layer.InsertAtTop(&status.visual)?;
        drawn.push(status);
        // The dots.
        let (size, gap, stroke) = (
            self.px(pin.dot.0),
            self.px(pin.dot.1),
            self.px(pin.dot.2).max(1.0),
        );
        let dots_w = 4.0 * size + 3.0 * gap;
        let left = cx + ((cw - dots_w) / 2.0).round();
        for k in 0..4 {
            let x = left + k as f32 * (size + gap);
            let y = self.px(places.dots_top);
            let dot = if k < pin.digits {
                let fill = self.gfx.fill(color::PRIMARY, size, size)?;
                fill.SetClip(&self.gfx.rounded_clip(size, size, size / 2.0)?)?;
                fill.SetOffset(point(x, y))?;
                fill.cast()?
            } else {
                let ring = self.gfx.outline_in(
                    color::with_alpha(color::PRIMARY, 0.40),
                    size,
                    size,
                    size / 2.0,
                    stroke,
                )?;
                ring.SetOffset(point(x, y))?;
                ring.cast()?
            };
            let dot: windows::UI::Composition::Visual = dot;
            layer.InsertAtTop(&dot)?;
        }
        // The keypad.
        let key = self.px(layout.button_height);
        let key_gap = self.px(pin.key_gap);
        let pad_w = 3.0 * key + 2.0 * key_gap;
        let pad_left = cx + ((cw - pad_w) / 2.0).round();
        let focus = self.active.then(|| self.keypad.at());
        for row in 0..4 {
            for column in 0..3 {
                let Some(value) = Keypad::key(row, column) else {
                    continue;
                };
                let focused = focus == Some((row, column));
                let visual = compositor.CreateContainerVisual()?;
                let (x, y) = (
                    pad_left + column as f32 * (key + key_gap),
                    self.px(places.keypad_top) + row as f32 * (key + key_gap),
                );
                visual.SetOffset(point(x, y))?;
                let fill = self.gfx.fill(
                    if focused {
                        color::PRIMARY
                    } else {
                        pin.key_fill
                    },
                    key,
                    key,
                )?;
                fill.SetClip(&self.gfx.rounded_clip(key, key, key / 2.0)?)?;
                visual.Children()?.InsertAtTop(&fill)?;
                let text = if value == BACKSPACE {
                    "⌫".to_string()
                } else {
                    value.to_string()
                };
                let label = self.gfx.text(&Text {
                    text: &text,
                    ..self.style(
                        Font::Medium,
                        layout.heading,
                        if focused {
                            FOCUSED_TEXT
                        } else {
                            color::PRIMARY
                        },
                        key,
                        1,
                    )
                })?;
                let label_w = label.visual.Size()?.X - 2.0 * label.inset as f32;
                label.place(
                    ((key - label_w) / 2.0).round(),
                    ((key - self.px(layout.heading.line)) / 2.0).round()
                        - self.px(layout.label_lift),
                )?;
                visual.Children()?.InsertAtTop(&label.visual)?;
                drawn.push(label);
                if focused {
                    let reach = self.px(layout.focus_reach);
                    let ring = self.gfx.outline(
                        key + 2.0 * reach,
                        key + 2.0 * reach,
                        key / 2.0 + reach,
                        self.px(layout.focus_line),
                    )?;
                    ring.SetOffset(point(-reach, -reach))?;
                    visual.Children()?.InsertAtTop(&ring)?;
                }
                layer.InsertAtTop(&visual)?;
                self.marks.push((
                    format!("key{value}"),
                    Self::key_label(value),
                    [x, y, key, key],
                ));
            }
        }
        self._drawn = drawn;
        Ok(())
    }

    pub fn set_active(&mut self, active: bool) -> Result<()> {
        if active != self.active {
            self.active = active;
            self.draw()?;
        }
        Ok(())
    }

    pub fn resize(&mut self, window: (f32, f32)) -> Result<()> {
        if window != self.window {
            self.window = window;
            self.draw()?;
        }
        Ok(())
    }

    pub fn set_accent(&mut self, argb: u32) -> Result<()> {
        let _ = self.gfx.accent.set(argb);
        Ok(())
    }

    pub fn check_device(&mut self) {
        self.recover();
    }

    fn recover(&mut self) {
        if !self.rebuilding && self.gfx.is_lost() {
            log::write("graphics device lost: rebuilding the dialog");
            self.rebuilding = true;
            self.ui.post_idle(|| {
                with("rebuild", DialogView::rebuild);
            });
        }
    }

    pub fn rebuild(&mut self) -> Result<()> {
        self.rebuilding = false;
        self.gfx.recreate_device()?;
        self.pictures = super::round::Pictures::default();
        self.draw()
    }

    pub fn trim(&self) {
        self.gfx.trim();
    }

    pub fn memory(&self) -> Memory {
        self.gfx.memory()
    }

    pub fn gpu_memory(&self) -> Result<GpuMemory> {
        self.gfx.gpu_memory()
    }

    pub fn trueline(&self) -> Option<String> {
        let layout = Layout::new(XBOX);
        let scale = self.scale();
        let size = (self.window.0 / scale, self.window.1 / scale);
        let mut screen = Screen::new("Rust dialog", &layout, size, false);
        for (id, name, px) in &self.marks {
            let kind = match id.as_str() {
                "title" => "text",
                "card" => "panel",
                _ => "button",
            };
            let mut part = Part::new(
                id.as_str(),
                kind,
                name.as_str(),
                Rect::from_px(*px, scale, (0.0, 0.0)),
            );
            if id.starts_with("button") {
                part = part.with("spaced", "buttons");
            }
            screen.push(part);
        }
        Some(screen.to_json())
    }
}

// Even with one code point per line, the layout can keep every character and a trailing empty line.
fn whole_text_lines(text: &str) -> u32 {
    u32::try_from(text.chars().count())
        .unwrap_or(u32::MAX - 1)
        .saturating_add(1)
        .max(2)
}
