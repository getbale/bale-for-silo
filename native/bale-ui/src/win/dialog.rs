//! The modal dialog (ui-components.md B.4; SkylineModalDialog in its LayoutV2 look), drawn for a host that keeps
//! what the buttons do: the dialog scrim over the window, the dialog surface centred, the title (semibold, centred),
//! the message (tertiary ink, left-aligned, its block centred), and one row of buttons a button high, M apart, centred:
//! the rest fill, white with dark text when focused (a destructive label red on both) and the focus ring around it.
//! It has a slot of its own beside the page's, so it opens over a Rust page as over a XAML one. Events: focus, a
//! button chosen.

use std::sync::Arc;

use windows::UI::Composition::{Compositor, ContainerVisual};
use windows_core::{Interface, Result};

use super::gfx::{Drawn, Graphics, point};
use super::system::{GpuMemory, Memory, UiThread};
use super::text::{Font, Text};
use crate::dialog::{BACKSPACE, Buttons, Keypad, Move};
use crate::input::Action;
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

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Button {
    pub label: String,
    pub destructive: bool,
    pub enabled: bool,
}

/// LayoutTokens, in epx: the dialog's width, its inner width, a button's width (DialogButtonWidth for the count) and
/// corner radius.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Places {
    pub width: f32,
    pub inner: f32,
    pub button_width: f32,
    pub button_radius: f32,
}

/// The link dialog's body (LinkQrDialog): the QR code as an SVG (dark modules on a clear field) in a white frame, the
/// address under it. SkylineLinkQr*: the frame's side, corner radius and padding, the address's width at most, the gap.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Qr {
    pub svg: String,
    pub address: String,
    pub frame: f32,
    pub radius: f32,
    pub pad: f32,
    pub address_width: f32,
    pub gap: f32,
}

/// The PIN pad (ProfilePinDialog) at the places the host's own card measured, in epx from the window's top left: the
/// card, the name's, the status's, the dots' and the keypad's tops. The profile picture stays the host's, over it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pin {
    pub name: String,
    pub status: String,
    pub error: bool,
    pub digits: usize,
    pub card: [f32; 4],
    pub name_top: f32,
    pub status_top: f32,
    pub dots_top: f32,
    pub keypad_top: f32,
    /// ProfilesLayout: the dot's size, gap and stroke, the keys' gap; the panel's radius; the keys' rest fill.
    pub dot: (f32, f32, f32),
    pub key_gap: f32,
    pub radius: f32,
    pub key_fill: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Content {
    pub title: String,
    pub message: Option<String>,
    pub buttons: Vec<Button>,
    /// The button focus starts on.
    pub focus: usize,
    pub places: Places,
    pub qr: Option<Qr>,
    /// The PIN pad instead of a dialog: no title, message or buttons.
    pub pin: Option<Pin>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Focus(usize, String),
    Choose(usize),
}

pub struct DialogView {
    gfx: Graphics,
    ui: UiThread,
    events: Arc<dyn Fn(Event) + Send + Sync>,
    layer: ContainerVisual,
    window: (f32, f32),
    content: Content,
    model: Buttons,
    keypad: Keypad,
    active: bool,
    rebuilding: bool,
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
            ui,
            events,
            layer,
            window,
            content: Content::default(),
            model: Buttons::default(),
            keypad: Keypad::default(),
            active: true,
            rebuilding: false,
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
        let title = self.gfx.text(&title_text)?;
        let title_w = title.visual.Size()?.X - 2.0 * title.inset as f32;
        let mut y = pad + title_h;
        // The message, under S.
        let most = self.px(layout.dialog_inner_max_height)
            - title_h
            - self.px(layout.gap_s)
            - self.px(layout.gap_l)
            - self.px(layout.button_height);
        let message = match &self.content.message {
            Some(message) if !message.trim().is_empty() => {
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
        let [cx, cy, cw, ch] = pin.card.map(|v| self.px(v));
        let surface = self.gfx.fill(SURFACE, cw, ch)?;
        surface.SetClip(&self.gfx.rounded_clip(cw, ch, self.px(pin.radius))?)?;
        surface.SetOffset(point(cx, cy))?;
        layer.InsertAtTop(&surface)?;
        self.marks
            .push(("card".into(), pin.name.clone(), [cx, cy, cw, ch]));
        let inner = cw - 2.0 * self.px(layout.gap_l);
        let centred = |drawn: &Drawn, top: f32| -> Result<()> {
            let w = drawn.visual.Size()?.X - 2.0 * drawn.inset as f32;
            drawn.place(cx + ((cw - w) / 2.0).round(), self.px(top))
        };
        if !pin.name.is_empty() {
            let name = self.gfx.text(&Text {
                text: &pin.name,
                ..self.style(Font::Semibold, layout.heading, color::PRIMARY, inner, 1)
            })?;
            centred(&name, pin.name_top)?;
            layer.InsertAtTop(&name.visual)?;
            drawn.push(name);
        }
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
        centred(&status, pin.status_top)?;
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
            let y = self.px(pin.dots_top);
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
                    self.px(pin.keypad_top) + row as f32 * (key + key_gap),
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
