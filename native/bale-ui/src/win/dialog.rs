//! The modal dialog (ui-components.md B.4; SkylineModalDialog in its LayoutV2 look), drawn for a host that keeps
//! what the buttons do: the dialog scrim over the window, the dialog surface centred, the title (semibold, centred),
//! the message (tertiary ink, left-aligned, its block centred), and one row of buttons a button high, M apart, centred:
//! the rest fill, white with dark text when focused (a destructive label red on both) and the focus ring around it.
//! It has a slot of its own beside the page's, so it opens over a Rust page as over a XAML one. Events: focus, a
//! button chosen.

use std::sync::Arc;

use windows::UI::Composition::{Compositor, ContainerVisual};
use windows_core::Result;

use super::gfx::{Drawn, Graphics, point};
use super::system::{GpuMemory, Memory, UiThread};
use super::text::{Font, Text};
use crate::dialog::{Buttons, Move};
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

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Content {
    pub title: String,
    pub message: Option<String>,
    pub buttons: Vec<Button>,
    /// The button focus starts on.
    pub focus: usize,
    pub places: Places,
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
        self.send(Event::Focus(self.model.at(), self.focus_name()));
    }

    pub fn focus_name(&self) -> String {
        self.content
            .buttons
            .get(self.model.at())
            .map(|b| b.label.clone())
            .unwrap_or_default()
    }

    pub fn at(&self) -> usize {
        self.model.at()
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
