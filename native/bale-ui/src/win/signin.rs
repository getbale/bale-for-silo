//! The sign-in pages (ui-pages.md B.2 item 9; MainPage.LayoutV2.cs), drawn for a host that keeps every decision: a
//! column on the content edge, vertically centred between the top bar and the safe bottom (a title, lines of text,
//! text fields, button rows, a caption and rows), and the card over the last three poster slots. The text fields stay
//! the host's own: the page leaves their place empty and reports it, and the host lays its text box over it. The host
//! sends the page as JSON. Events: a control chosen, focus, a field's place.

use std::sync::Arc;

use windows::UI::Composition::{Compositor, ContainerVisual};
use windows_core::{Interface, Result};
use windows_numerics::Vector2;

use super::gfx::{Drawn, Graphics, point};
use super::motion::Motion;
use super::settings::choice::{ChoiceData, ChoiceRows, ChoiceScene, draw_choice};
use super::system::{GpuMemory, Memory, UiThread};
use super::text::{Font, Text};
use crate::icon::Icon;
use crate::input::Action;
use crate::layout::{Layout, TextSize, XBOX, color, scale_for};
use crate::log;
use crate::settings::{Choice, ChoiceMove};
use crate::signin::{Column, Move, column_top};
use crate::trueline::{Item as Part, Rect, Screen};

super::slot::page_slot!(SignInView);

const TERTIARY: u32 = 0xFFC8_CCD2;
const DESTRUCTIVE_ON_DARK: u32 = 0xFFFF_6B78;
const DESTRUCTIVE_ON_LIGHT: u32 = 0xFFD2_2F3F;
/// The buttons' rest fill and the rows' (ui-tokens pill and rest fills).
const BUTTON_FILL: f32 = 0.10;
const ROW_FILL: f32 = 0.06;
/// A focused row's value and chevron (PillChrome.FocusedValue).
const FOCUSED_VALUE: u32 = 0xFF55_5555;
/// A button that can't act yet.
const NOT_READY: f32 = 0.4;
/// A toggle pill that is on, and an off pill's label (LayoutColors.PillSelectedOpacity, PillLabelOpacity).
const PILL_SELECTED: f32 = 0.20;
const PILL_LABEL_REST: f32 = 0.60;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Gap {
    #[default]
    None,
    S,
    M,
    L,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ink {
    #[default]
    Secondary,
    Tertiary,
    Quaternary,
    Destructive,
}

/// How wide a field is (SignInLayout).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Width {
    #[default]
    Column,
    /// The column less the reveal button and S.
    Password,
    /// Two poster slots.
    Port,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Button {
    pub label: String,
    pub ready: bool,
    /// Delete profile: destructive ink.
    pub destructive: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Title(String),
    Text {
        text: String,
        ink: Ink,
    },
    /// The host's text field; `name` is what Narrator says.
    Field {
        name: String,
        width: Width,
        /// A round button S after it (show password).
        button: Option<Round>,
    },
    /// An info line: the info icon S before secondary text, and a destructive part after it (Not encrypted).
    Notice {
        text: String,
        alert: String,
    },
    Buttons(Vec<Button>),
    /// Toggle pills in a row, one of them on (Advanced's Auto / HTTPS / HTTP, LayoutV2Pill).
    Pills(Vec<Pill>),
    /// A caption over rows (FOUND NEARBY).
    Header(String),
    Row {
        name: String,
        value: String,
        /// The row opens something (›); Kids profile doesn't.
        chevron: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pill {
    pub label: String,
    pub checked: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub item: Item,
    pub gap: Gap,
    /// Where a move up or down into this row lands, always (MainPage.Entry), else where it was left.
    pub entry: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Round {
    pub icon: Icon,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    pub title: String,
    pub text: String,
}

/// The code page's card (MainPage CodeCard): the QR in its white frame (or the wait mark, or a line saying to use the
/// address), the code and where to enter it under it; or, once the code is gone, an icon in their place; and the
/// pairing line under all of it, with the small wait mark before it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Code {
    /// The QR as SVG (dark modules on a clear field).
    pub qr: Option<String>,
    /// No QR yet: the dark wait mark in the frame.
    pub waiting: bool,
    /// The QR failed: this line in the frame instead.
    pub fallback: Option<String>,
    pub code: String,
    pub activate: String,
    /// The code is gone (approved, declined, failed): this icon in place of the frame, the code and the address.
    pub icon: Option<Icon>,
    pub status: String,
    /// The small wait mark before the pairing line.
    pub busy: bool,
    /// The marks' bands (ProfileAccent.Mark), ARGB.
    pub mark: u32,
    /// What Narrator says for the QR.
    pub qr_name: String,
}

/// The profile editor's card: the profile picture, the name under it, a button under that (Right of every row).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Side {
    pub avatar: crate::profiles::AvatarPicture,
    pub name: String,
    pub button: String,
    /// No name typed: `name` is the placeholder ("Name"), drawn in the caption colour.
    pub placeholder: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Content {
    pub items: Vec<Placed>,
    pub card: Option<Card>,
    /// The code page's card, in the phone card's place.
    pub code: Option<Code>,
    pub side: Option<Side>,
    /// The focused row's description on the safe bottom (ProfileEditorPage.Description), destructive for an error.
    pub description: Option<(String, bool)>,
    /// The title's top in epx as the host's own layout has it (scrolled with the keyboard up, and with whatever space
    /// the host's column keeps above it); else the column is placed by `column_top` (centred between the top bar and
    /// the safe bottom, scrolled to the focused control above the on-screen keyboard).
    pub top: Option<f32>,
    /// The page waits for what it edits (ProfileEditorPage loading a profile): only the skeleton shows, a placeholder
    /// in the place and shape of each field, row, the first button, the side picture and its button, and keys but
    /// Back do nothing.
    pub loading: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Select on an item's control (`index` inside a button row, else 0).
    Chosen(usize, usize),
    /// Focus moved to an item's control; its name for Narrator.
    Focus(usize, usize, String),
    /// Where a field is, in epx: x, y, width, height.
    Field(usize, [f32; 4]),
    /// Where the side card's picture goes, in epx.
    Picture([f32; 4]),
    ChoiceFocus(usize, String),
    ChoiceChosen(usize),
}

/// A drawn part for Trueline: id, kind, name, pixels.
type Mark = (String, &'static str, String, [f32; 4]);

struct OpenChoice {
    data: ChoiceData,
    focus: Choice,
    overlay: ContainerVisual,
    scene: Option<ChoiceScene>,
}

pub struct SignInView {
    gfx: Graphics,
    ui: UiThread,
    events: Arc<dyn Fn(Event) + Send + Sync>,
    root: ContainerVisual,
    window: (f32, f32),
    content: Content,
    model: Column,
    choice: Option<OpenChoice>,
    motion: Motion,
    /// Each focus row's item.
    row_items: Vec<usize>,
    active: bool,
    rebuilding: bool,
    pictures: super::round::Pictures,
    _drawn: Vec<Drawn>,
    marks: Vec<Mark>,
    /// The fields' places as last reported.
    fields: Vec<(usize, [f32; 4])>,
    picture: Option<[f32; 4]>,
    tops: (f32, f32),
    /// The on-screen keyboard's covered height at the bottom, in epx (0 while it is down).
    keyboard: f32,
    /// The column's scroll while it doesn't fit its space, in pixels (`column_top`).
    offset: f32,
    /// The skeleton's light while the page loads.
    _sweep: Option<super::grid::Sweep>,
}

impl SignInView {
    pub fn new(
        compositor: &Compositor,
        root: &ContainerVisual,
        window: (f32, f32),
        fonts: &std::path::Path,
        ui: UiThread,
        events: Arc<dyn Fn(Event) + Send + Sync>,
    ) -> Result<Self> {
        Ok(Self {
            gfx: Graphics::new(compositor, fonts)?,
            ui,
            events,
            root: root.clone(),
            window,
            content: Content::default(),
            model: Column::default(),
            choice: None,
            motion: Motion::new(compositor)?,
            row_items: Vec::new(),
            active: true,
            rebuilding: false,
            pictures: super::round::Pictures::default(),
            _drawn: Vec::new(),
            marks: Vec::new(),
            fields: Vec::new(),
            picture: None,
            tops: (0.0, 0.0),
            keyboard: 0.0,
            offset: 0.0,
            _sweep: None,
        })
    }

    fn send(&self, event: Event) {
        let events = self.events.clone();
        self.ui.post(move || events(event));
    }

    /// The page as it is now; focus keeps its row and place as far as they still exist.
    pub fn set(&mut self, content: Content) -> Result<()> {
        if content == self.content {
            return Ok(());
        }
        let before = (self.focused(), self.focused_name());
        self.content = content;
        self.row_items.clear();
        let mut rows = Vec::new();
        let mut entries = Vec::new();
        for (k, placed) in self.content.items.iter().enumerate() {
            let count = match &placed.item {
                Item::Field { button, .. } => 1 + usize::from(button.is_some()),
                Item::Row { .. } => 1,
                Item::Buttons(buttons) => buttons.len(),
                Item::Pills(pills) => pills.len(),
                _ => 0,
            };
            if count > 0 {
                self.row_items.push(k);
                rows.push(count);
                entries.push(placed.entry);
            }
        }
        self.model.set(rows);
        self.model.set_entries(entries);
        self.model.set_side(self.content.side.is_some());
        self.draw()?;
        // A value that changed in place (Kids profile On) is said again, as the focus name changed.
        if (self.focused(), self.focused_name()) != before {
            self.tell();
        }
        Ok(())
    }

    /// The focused (item, index).
    pub fn focused(&self) -> Option<(usize, usize)> {
        let (row, index) = self.model.at();
        self.item_of(row).map(|item| (item, index))
    }

    /// A focus row's item; the side control is item `items.len()`.
    fn item_of(&self, row: usize) -> Option<usize> {
        if row == self.row_items.len() && self.content.side.is_some() {
            Some(self.content.items.len())
        } else {
            self.row_items.get(row).copied()
        }
    }

    /// Puts focus on an item's control.
    pub fn focus(&mut self, item: usize, index: usize) -> Result<()> {
        let row = if item == self.content.items.len() && self.content.side.is_some() {
            Some(self.row_items.len())
        } else {
            self.row_items.iter().position(|&k| k == item)
        };
        if let Some(row) = row
            && self.model.focus(row, index)
        {
            self.draw()?;
            self.tell();
        }
        Ok(())
    }

    pub fn open_choice(&mut self, data: ChoiceData, overlay: ContainerVisual) -> Result<()> {
        if data.options.is_empty() {
            return Ok(());
        }
        let focus = Choice::new(data.options.len(), data.selected);
        self.close_choice()?;
        self.choice = Some(OpenChoice {
            data,
            focus,
            overlay,
            scene: None,
        });
        if let Err(error) = self.draw() {
            let _ = self.close_choice();
            return Err(error);
        }
        self.tell();
        Ok(())
    }

    pub fn update_choice(&mut self, checks: Option<Vec<usize>>) -> Result<()> {
        if let Some(choice) = &mut self.choice {
            let before = choice.data.checks.clone();
            choice.data.checks = checks;
            let previous = before.as_deref().unwrap_or_default();
            let current = choice.data.checks.as_deref().unwrap_or_default();
            let changed: Vec<_> = (0..choice.data.options.len())
                .filter(|index| previous.contains(index) != current.contains(index))
                .collect();
            if let Some(scene) = &mut choice.scene {
                scene.redraw(
                    &self.gfx,
                    &self.motion,
                    self.window,
                    &choice.data,
                    choice.focus,
                    ChoiceRows::Updated(&changed),
                )?;
            }
            self.tell();
        }
        Ok(())
    }

    pub fn close_choice(&mut self) -> Result<()> {
        if let Some(choice) = self.choice.take() {
            choice.overlay.Children()?.RemoveAll()?;
            self.draw()?;
            self.tell();
        }
        Ok(())
    }

    pub fn input(&mut self, action: Action) -> Result<Move> {
        if let Some(choice) = &mut self.choice {
            let before = choice.focus.index;
            match choice.focus.apply(action) {
                ChoiceMove::Moved => {
                    if let Some(scene) = &mut choice.scene {
                        scene.redraw(
                            &self.gfx,
                            &self.motion,
                            self.window,
                            &choice.data,
                            choice.focus,
                            ChoiceRows::Moved(&[before, choice.focus.index]),
                        )?;
                    }
                    self.tell();
                }
                ChoiceMove::Chosen(index) => self.send(Event::ChoiceChosen(index)),
                ChoiceMove::Closed => return Ok(Move::Back),
                ChoiceMove::Nothing => {}
            }
            return Ok(Move::Nothing);
        }
        if self.content.loading {
            return Ok(if action == Action::Back {
                Move::Back
            } else {
                Move::Nothing
            });
        }
        let moved = self.model.apply(action);
        match moved {
            Move::Moved => {
                self.draw()?;
                self.tell();
            }
            Move::Chosen(row, index) => {
                if let Some(item) = self.item_of(row) {
                    self.send(Event::Chosen(item, index));
                }
            }
            _ => {}
        }
        Ok(moved)
    }

    /// What focus is on, as Narrator hears it (debug stats).
    pub fn focused_name(&self) -> String {
        let Some((item, index)) = self.focused() else {
            return String::new();
        };
        self.name_of(item, index)
    }

    fn tell(&self) {
        if let Some(choice) = &self.choice {
            let index = choice.focus.index;
            let label = &choice.data.options[index];
            let name = if choice.data.checked(index) {
                format!("{label}, Selected")
            } else {
                label.clone()
            };
            self.send(Event::ChoiceFocus(index, name));
            return;
        }
        let Some((item, index)) = self.focused() else {
            return;
        };
        let name = self.name_of(item, index);
        self.send(Event::Focus(item, index, name));
    }

    fn name_of(&self, item: usize, index: usize) -> String {
        if item == self.content.items.len() {
            return self
                .content
                .side
                .as_ref()
                .map(|s| s.button.clone())
                .unwrap_or_default();
        }
        match &self.content.items[item].item {
            Item::Field { button, .. } if index == 1 => {
                button.as_ref().map(|b| b.name.clone()).unwrap_or_default()
            }
            Item::Field { name, .. } => name.clone(),
            Item::Buttons(buttons) => buttons
                .get(index)
                .map(|b| b.label.clone())
                .unwrap_or_default(),
            Item::Row { name, value, .. } => format!("{name}, {value}"),
            Item::Pills(pills) => pills
                .get(index)
                .map(|p| p.label.clone())
                .unwrap_or_default(),
            _ => String::new(),
        }
    }

    pub fn set_active(&mut self, active: bool) -> Result<()> {
        if active != self.active {
            self.active = active;
            self.draw()?;
        }
        Ok(())
    }

    /// The on-screen keyboard now covers `occluded` epx of the bottom (0: it is down); the column moves so the focused
    /// control stays above it.
    pub fn set_keyboard(&mut self, occluded: f32) -> Result<()> {
        let occluded = occluded.max(0.0);
        if (occluded - self.keyboard).abs() > 0.01 {
            self.keyboard = occluded;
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

    pub fn trim(&self) {
        self.gfx.trim();
    }

    /// Inter as DirectWrite loaded it (Graphics::text_probe).
    pub fn text_probe(&self) -> Result<(String, u32, f32, f32)> {
        self.gfx.text_probe()
    }

    pub fn memory(&self) -> Memory {
        self.gfx.memory()
    }

    pub fn gpu_memory(&self) -> Result<GpuMemory> {
        self.gfx.gpu_memory()
    }

    /// The column's centred top and the top it is drawn at (from the host's title top), in epx (debug stats).
    pub fn tops(&self) -> (f32, f32) {
        self.tops
    }

    pub fn avatar_status(&self) -> Option<bool> {
        self.content
            .side
            .as_ref()
            .map(|side| self.pictures.loaded(&side.avatar.path))
    }

    pub fn items(&self) -> usize {
        self.content.items.len()
    }

    pub fn rebuild(&mut self) -> Result<()> {
        self.rebuilding = false;
        self.root.Children()?.RemoveAll()?;
        self.gfx.recreate_device()?;
        self.pictures = super::round::Pictures::default();
        self.draw()
    }

    fn recover(&mut self) {
        if !self.rebuilding && self.gfx.is_lost() {
            log::write("graphics device lost: rebuilding sign-in");
            self.rebuilding = true;
            self.ui.post_idle(|| {
                with("rebuild", SignInView::rebuild);
            });
        }
    }

    /// A wrapped block of text at most `max` wide, its lines narrowed until about equal without adding one (the
    /// design's balanced wrapping, MainPage.Balance).
    fn wrapped(
        &self,
        text: &str,
        font: Font,
        style: TextSize,
        ink: u32,
        max: f32,
        scale: f32,
    ) -> Result<Drawn> {
        let px = |epx: f32| (epx * scale).round();
        let at = |width: f32| Text {
            text,
            font,
            size: style.size * scale,
            line: px(style.line),
            color: ink,
            max_width: width.max(1.0),
            max_lines: 8,
            spacing: 0.0,
        };
        let height = self.gfx.text_height(&at(max))?;
        let mut width = max;
        if height > px(style.line) + 1.0 {
            let (mut low, mut high) = (max / 2.0, max);
            while high - low > 1.0 {
                let middle = (low + high) / 2.0;
                if self.gfx.text_height(&at(middle))? <= height {
                    high = middle;
                } else {
                    low = middle;
                }
            }
            width = high.ceil();
        }
        self.gfx.text(&at(width))
    }

    /// Draws the whole page again: it is small, and changes only on a key or a new state.
    fn draw(&mut self) -> Result<()> {
        self.root.Children()?.RemoveAll()?;
        self.marks.clear();
        let layout = Layout::new(XBOX);
        let scale = scale_for(self.window, &XBOX);
        let px = |epx: f32| (epx * scale).round();
        let u = layout.platform.height / 270.0;
        let root = self.root.Children()?;
        let mut drawn = Vec::new();
        let slots = |n: f32| (n - 1.0) * layout.poster.pitch + layout.poster.width;
        let column_w = slots(4.0);
        let gap = |g: Gap| match g {
            Gap::None => 0.0,
            Gap::S => layout.gap_s,
            Gap::M => layout.gap_m,
            Gap::L => layout.gap_l,
        };
        let focus = if self.active && self.choice.is_none() && !self.content.loading {
            self.focused()
        } else {
            None
        };
        let reach = px(layout.focus_reach);
        let height = px(layout.button_height);

        // The column, built top down at 0, then moved to its centred place (or to the host's title top).
        let mut title_y: Option<f32> = None;
        let block = self.gfx.compositor.CreateContainerVisual()?;
        let in_block = block.Children()?;
        let mut y = 0.0_f32;
        let mut fields = Vec::new();
        let mut marks = Vec::new();
        for (k, placed) in self.content.items.iter().enumerate() {
            y += px(gap(placed.gap));
            match &placed.item {
                Item::Title(text) => {
                    let title = self.wrapped(
                        text,
                        Font::Bold,
                        layout.page_title,
                        color::PRIMARY,
                        px(column_w),
                        scale,
                    )?;
                    title.place(0.0, y)?;
                    title_y.get_or_insert(y);
                    in_block.InsertAtTop(&title.visual)?;
                    let r = title.rect()?;
                    marks.push((format!("item{k}"), "text", "page title".to_owned(), r));
                    y += r[3].max(px(layout.page_title.line));
                    drawn.push(title);
                }
                Item::Text { text, ink } => {
                    let ink = match ink {
                        Ink::Secondary => color::SECONDARY,
                        Ink::Tertiary => TERTIARY,
                        Ink::Quaternary => color::QUATERNARY,
                        Ink::Destructive => DESTRUCTIVE_ON_DARK,
                    };
                    let line =
                        self.wrapped(text, Font::Regular, layout.body, ink, px(column_w), scale)?;
                    line.place(0.0, y)?;
                    in_block.InsertAtTop(&line.visual)?;
                    let r = line.rect()?;
                    marks.push((format!("item{k}"), "text", "text".to_owned(), r));
                    y += r[3].max(px(layout.body.line));
                    drawn.push(line);
                }
                Item::Notice { text, alert } => {
                    let icon_side = px(layout.field_icon);
                    let line_h = px(layout.body.line);
                    let icon = self.gfx.icon(Icon::Info, icon_side, color::SECONDARY)?;
                    icon.place(0.0, y + ((line_h - icon_side) / 2.0).round())?;
                    in_block.InsertAtTop(&icon.visual)?;
                    let x = icon_side + px(layout.gap_s);
                    let max = px(column_w) - x;
                    let body = self.wrapped(
                        text,
                        Font::Regular,
                        layout.body,
                        color::SECONDARY,
                        max,
                        scale,
                    )?;
                    body.place(x, y)?;
                    in_block.InsertAtTop(&body.visual)?;
                    let r = body.rect()?;
                    marks.push((format!("item{k}"), "text", "notice".to_owned(), r));
                    let mut h = r[3].max(line_h);
                    if !alert.is_empty() {
                        let part = self.gfx.text(&Text {
                            text: alert,
                            font: Font::Regular,
                            size: layout.body.size * scale,
                            line: line_h,
                            color: DESTRUCTIVE_ON_DARK,
                            max_width: max,
                            max_lines: 1,
                            spacing: 0.0,
                        })?;
                        // After the text on its line, an em apart (the XAML run's em space), else on a line of its own.
                        let em = (layout.body.size * scale).round();
                        let w = part.rect()?[2];
                        if h <= line_h && r[2] + em + w <= max {
                            part.place(x + r[2] + em, y)?;
                        } else {
                            part.place(x, y + h)?;
                            h += line_h;
                        }
                        in_block.InsertAtTop(&part.visual)?;
                        drawn.push(part);
                    }
                    y += h;
                    drawn.extend([icon, body]);
                }
                Item::Field {
                    name,
                    width,
                    button,
                } => {
                    let w = match width {
                        Width::Column => column_w,
                        Width::Password => column_w - layout.gap_s - layout.button_height,
                        Width::Port => slots(2.0),
                    };
                    // The host's text box draws the pill and its ring here.
                    fields.push((k, [0.0, y, px(w), height]));
                    marks.push((
                        format!("item{k}"),
                        "field",
                        name.clone(),
                        [0.0, y, px(w), height],
                    ));
                    if let Some(round) = button {
                        // PillButton.Round: a circle the button's height, its icon in the middle.
                        let focused = focus == Some((k, 1));
                        let x = px(w) + px(layout.gap_s);
                        let circle = self.gfx.compositor.CreateContainerVisual()?;
                        circle.SetOffset(point(x, y))?;
                        let fill = if focused {
                            color::FILL_FOCUSED
                        } else {
                            color::with_alpha(color::PRIMARY, BUTTON_FILL)
                        };
                        let plate = self.gfx.fill(fill, height, height)?;
                        plate.SetClip(&self.gfx.rounded_clip(height, height, height / 2.0)?)?;
                        circle.Children()?.InsertAtTop(&plate)?;
                        if focused {
                            let outline = self.gfx.outline(
                                height + 2.0 * reach,
                                height + 2.0 * reach,
                                height / 2.0 + reach,
                                px(layout.focus_line),
                            )?;
                            outline.SetOffset(point(-reach, -reach))?;
                            circle.Children()?.InsertAtTop(&outline)?;
                        }
                        let side = px(layout.field_icon);
                        let ink = if focused {
                            color::FILL_FOCUSED_TEXT
                        } else {
                            color::PRIMARY
                        };
                        let glyph = self.gfx.icon(round.icon, side, ink)?;
                        let at = ((height - side) / 2.0).round();
                        glyph.place(at, at)?;
                        circle.Children()?.InsertAtTop(&glyph.visual)?;
                        in_block.InsertAtTop(&circle)?;
                        marks.push((
                            format!("item{k}-button"),
                            "button",
                            round.name.clone(),
                            [x, y, height, height],
                        ));
                        drawn.push(glyph);
                    }
                    y += height;
                }
                Item::Buttons(buttons) => {
                    let pad = px(layout.gap_m);
                    let mut x = 0.0;
                    for (j, button) in buttons.iter().enumerate() {
                        let focused = focus == Some((k, j));
                        let ink = match (focused, button.destructive) {
                            (true, true) => DESTRUCTIVE_ON_LIGHT,
                            (true, false) => color::FILL_FOCUSED_TEXT,
                            (false, true) => DESTRUCTIVE_ON_DARK,
                            (false, false) => color::PRIMARY,
                        };
                        let label = self.gfx.text(&Text {
                            text: &button.label,
                            font: Font::Semibold,
                            size: layout.body.size * scale,
                            line: px(layout.body.line),
                            color: ink,
                            max_width: px(column_w),
                            max_lines: 1,
                            spacing: 0.0,
                        })?;
                        let w = pad + label.rect()?[2] + pad;
                        // A button that doesn't fit wraps to a line of its own (FlowRow).
                        if x > 0.0 && x + w > px(column_w) {
                            x = 0.0;
                            y += height + px(layout.gap_m);
                        }
                        let pill = self.gfx.compositor.CreateContainerVisual()?;
                        pill.SetOffset(point(x, y))?;
                        pill.SetSize(Vector2 { X: w, Y: height })?;
                        if !button.ready {
                            pill.SetOpacity(NOT_READY)?;
                        }
                        let fill = if focused {
                            color::FILL_FOCUSED
                        } else {
                            color::with_alpha(color::PRIMARY, BUTTON_FILL)
                        };
                        let plate = self.gfx.fill(fill, w, height)?;
                        plate.SetClip(&self.gfx.rounded_clip(w, height, height / 2.0)?)?;
                        pill.Children()?.InsertAtTop(&plate)?;
                        if focused {
                            let outline = self.gfx.outline(
                                w + 2.0 * reach,
                                height + 2.0 * reach,
                                height / 2.0 + reach,
                                px(layout.focus_line),
                            )?;
                            outline.SetOffset(point(-reach, -reach))?;
                            pill.Children()?.InsertAtTop(&outline)?;
                        }
                        let ly =
                            ((height - px(layout.body.line)) / 2.0).round() - px(layout.label_lift);
                        label.place(pad, ly)?;
                        pill.Children()?.InsertAtTop(&label.visual)?;
                        in_block.InsertAtTop(&pill)?;
                        marks.push((
                            format!("item{k}-{j}"),
                            "button",
                            button.label.clone(),
                            [x, y, w, height],
                        ));
                        drawn.push(label);
                        x += w + px(layout.gap_m);
                    }
                    y += height;
                }
                Item::Pills(pills) => {
                    // LayoutV2Pill (B.4 selector pills): 14u high, M in, S apart; white 10 %, 20 % when on, the label
                    // regular, bright when on or focused, else at 60 %; the cursor line inside on focus.
                    let pill_h =
                        px((14.0 * u / layout.platform.step + 0.001).floor()
                            * layout.platform.step);
                    let radius = (pill_h / 2.0).round();
                    let pad = px(layout.gap_m);
                    let mut x = 0.0;
                    for (j, pill) in pills.iter().enumerate() {
                        let focused = focus == Some((k, j));
                        let ink = if pill.checked || focused {
                            color::PRIMARY
                        } else {
                            color::with_alpha(color::PRIMARY, PILL_LABEL_REST)
                        };
                        let label = self.gfx.text(&Text {
                            text: &pill.label,
                            font: Font::Regular,
                            size: layout.body.size * scale,
                            line: px(layout.body.line),
                            color: ink,
                            max_width: px(column_w),
                            max_lines: 1,
                            spacing: 0.0,
                        })?;
                        let w = pad + label.rect()?[2] + pad;
                        let visual = self.gfx.compositor.CreateContainerVisual()?;
                        visual.SetOffset(point(x, y))?;
                        visual.SetSize(Vector2 { X: w, Y: pill_h })?;
                        let fill = self.gfx.fill(
                            color::with_alpha(
                                color::PRIMARY,
                                if pill.checked {
                                    PILL_SELECTED
                                } else {
                                    BUTTON_FILL
                                },
                            ),
                            w,
                            pill_h,
                        )?;
                        fill.SetClip(&self.gfx.rounded_clip(w, pill_h, radius)?)?;
                        visual.Children()?.InsertAtTop(&fill)?;
                        let ly =
                            ((pill_h - px(layout.body.line)) / 2.0).round() - px(layout.label_lift);
                        label.place(pad, ly)?;
                        visual.Children()?.InsertAtTop(&label.visual)?;
                        if focused {
                            visual.Children()?.InsertAtTop(&self.gfx.outline_in(
                                color::PRIMARY,
                                w,
                                pill_h,
                                radius,
                                px(layout.focus_line),
                            )?)?;
                        }
                        in_block.InsertAtTop(&visual)?;
                        marks.push((
                            format!("item{k}-{j}"),
                            "button",
                            pill.label.clone(),
                            [x, y, w, pill_h],
                        ));
                        drawn.push(label);
                        x += w + px(layout.gap_s);
                    }
                    y += pill_h;
                }
                Item::Header(text) => {
                    let caption = self.gfx.text(&Text {
                        text,
                        font: Font::Regular,
                        size: layout.caption.size * scale,
                        line: px(layout.caption.line),
                        color: TERTIARY,
                        max_width: px(column_w),
                        max_lines: 1,
                        spacing: 0.08 * layout.caption.size * scale,
                    })?;
                    caption.place(0.0, y)?;
                    in_block.InsertAtTop(&caption.visual)?;
                    marks.push((
                        format!("item{k}"),
                        "text",
                        "caption".to_owned(),
                        caption.rect()?,
                    ));
                    y += px(layout.caption.line);
                    drawn.push(caption);
                }
                Item::Row {
                    name,
                    value,
                    chevron,
                } => {
                    let focused = focus == Some((k, 0));
                    let w = px(column_w);
                    let pad = px(layout.gap_m);
                    let row = self.gfx.compositor.CreateContainerVisual()?;
                    row.SetOffset(point(0.0, y))?;
                    let fill = if focused {
                        color::FILL_FOCUSED
                    } else {
                        color::with_alpha(color::PRIMARY, ROW_FILL)
                    };
                    let plate = self.gfx.fill(fill, w, height)?;
                    plate.SetClip(&self.gfx.rounded_clip(w, height, height / 2.0)?)?;
                    row.Children()?.InsertAtTop(&plate)?;
                    if focused {
                        let outline = self.gfx.outline(
                            w + 2.0 * reach,
                            height + 2.0 * reach,
                            height / 2.0 + reach,
                            px(layout.focus_line),
                        )?;
                        outline.SetOffset(point(-reach, -reach))?;
                        row.Children()?.InsertAtTop(&outline)?;
                    }
                    let quiet = if focused {
                        FOCUSED_VALUE
                    } else {
                        color::QUATERNARY
                    };
                    let text = |text: &str, font: Font, ink: u32, max: f32| {
                        self.gfx.text(&Text {
                            text,
                            font,
                            size: layout.body.size * scale,
                            line: px(layout.body.line),
                            color: ink,
                            max_width: max.max(1.0),
                            max_lines: 1,
                            spacing: 0.0,
                        })
                    };
                    let ty =
                        ((height - px(layout.body.line)) / 2.0).round() - px(layout.label_lift);
                    // As a Settings row (settings.rs surface): the trailing texts end on the row's end, M in;
                    // without a chevron the value itself does.
                    let mark = if *chevron {
                        Some(text("›", Font::Regular, quiet, w)?)
                    } else {
                        None
                    };
                    let mut right = w - pad;
                    if let Some(mark) = &mark {
                        right -= mark.rect()?[2];
                        mark.place(right, ty)?;
                        right -= px(layout.gap_s);
                    }
                    let value = text(value, Font::Regular, quiet, w / 2.0)?;
                    right -= value.rect()?[2];
                    value.place(right, ty)?;
                    let (font, ink) = if focused {
                        (Font::Semibold, color::FILL_FOCUSED_TEXT)
                    } else {
                        (Font::Medium, color::PRIMARY)
                    };
                    let label = text(name, font, ink, right - px(layout.gap_s) - pad)?;
                    label.place(pad, ty)?;
                    for t in mark.iter().chain([&value, &label]) {
                        row.Children()?.InsertAtTop(&t.visual)?;
                    }
                    in_block.InsertAtTop(&row)?;
                    marks.push((
                        format!("item{k}"),
                        "button",
                        name.clone(),
                        [0.0, y, w, height],
                    ));
                    drawn.extend(mark);
                    drawn.extend([value, label]);
                    y += height;
                }
            }
        }
        let top_bar_bottom = layout.bar_top + layout.bar_height;
        let middle = (px(top_bar_bottom) + px(layout.safe_bottom) - y) / 2.0;
        let centred = middle.max(px(top_bar_bottom)).round();
        // The focused control's place in the column, for the keyboard's scroll.
        let focused_place = self.focused().and_then(|(k, j)| {
            let ids = [
                format!("item{k}-{j}"),
                if j == 1 {
                    format!("item{k}-button")
                } else {
                    format!("item{k}")
                },
            ];
            marks
                .iter()
                .find(|(id, ..)| ids.contains(id))
                .map(|(.., r)| (r[1], r[3]))
        });
        let top = match self.content.top {
            Some(t) => px(t) - title_y.unwrap_or(0.0),
            None => {
                let (top, offset) = column_top(
                    (px(top_bar_bottom), px(layout.safe_bottom)),
                    px(self.keyboard),
                    reach,
                    y,
                    focused_place,
                    self.offset,
                );
                self.offset = offset;
                top
            }
        };
        self.tops = (centred / scale, top / scale);
        let left = px(layout.content_left);
        block.SetOffset(point(left, top))?;
        root.InsertAtTop(&block)?;
        for (id, kind, name, r) in marks {
            self.marks
                .push((id, kind, name, [r[0] + left, r[1] + top, r[2], r[3]]));
        }
        let fields: Vec<(usize, [f32; 4])> = fields
            .into_iter()
            .map(|(k, r)| {
                (
                    k,
                    [
                        (r[0] + left) / scale,
                        (r[1] + top) / scale,
                        r[2] / scale,
                        r[3] / scale,
                    ],
                )
            })
            .collect();
        if fields != self.fields {
            for &(k, r) in &fields {
                self.send(Event::Field(k, r));
            }
            self.fields = fields;
        }

        if let Some(card) = &self.content.card {
            // SignInLayout: the last three poster slots, 174u high, centred between the top bar and the safe bottom.
            let w = px(slots(3.0));
            let h = px(174.0 * u);
            let x = px(layout.content_right) - w;
            let cy = ((px(top_bar_bottom) + px(layout.safe_bottom) - h) / 2.0).round();
            let panel = self.gfx.compositor.CreateContainerVisual()?;
            panel.SetOffset(point(x, cy))?;
            let plate = self.gfx.fill(color::PANEL, w, h)?;
            plate.SetClip(&self.gfx.rounded_clip(w, h, px(layout.dialog_radius))?)?;
            panel.Children()?.InsertAtTop(&plate)?;
            let pad = px(layout.gap_l);
            let inner = w - 2.0 * pad;
            let icon_side = px(20.0 * u);
            let icon = self.gfx.icon(Icon::Smartphone, icon_side, color::PRIMARY)?;
            let title = self.gfx.text(&Text {
                text: &card.title,
                font: Font::Semibold,
                size: layout.heading.size * scale,
                line: px(layout.heading.line),
                color: color::PRIMARY,
                max_width: inner,
                max_lines: 2,
                spacing: 0.0,
            })?;
            // Centred lines, balanced: the fewest lines at the full width, then as narrow as keeps that many.
            let (size, height) = (layout.body.size * scale, px(layout.body.line));
            fn style(width: f32, line: &str, size: f32, height: f32) -> Text<'_> {
                Text {
                    text: line,
                    font: Font::Regular,
                    size,
                    line: height,
                    color: TERTIARY,
                    max_width: width.max(1.0),
                    max_lines: 1,
                    spacing: 0.0,
                }
            }
            let lines = |width: f32| -> Result<Vec<String>> {
                let mut out: Vec<String> = Vec::new();
                for word in card.text.split(' ') {
                    let joined = match out.last() {
                        Some(last) => format!("{last} {word}"),
                        None => word.to_owned(),
                    };
                    let fits = !out.is_empty()
                        && self
                            .gfx
                            .text_width(&style(f32::MAX, &joined, size, height))?
                            <= width;
                    if let (true, Some(last)) = (fits, out.last_mut()) {
                        *last = joined;
                    } else {
                        out.push(word.to_owned());
                    }
                }
                Ok(out)
            };
            let count = lines(inner)?.len();
            let (mut low, mut high) = (inner / 2.0, inner);
            while high - low > 1.0 {
                let middle = (low + high) / 2.0;
                if lines(middle)?.len() <= count {
                    high = middle;
                } else {
                    low = middle;
                }
            }
            let mut texts = Vec::new();
            for line in lines(high.ceil())? {
                texts.push(self.gfx.text(&style(inner, &line, size, height))?);
            }
            let tr = title.rect()?;
            let text_h = texts.len() as f32 * px(layout.body.line);
            let total = icon_side + px(layout.gap_m) + tr[3] + px(layout.gap_s) + text_h;
            let mut at = ((h - total) / 2.0).max(pad).round();
            icon.place(((w - icon_side) / 2.0).round(), at)?;
            at += icon_side + px(layout.gap_m);
            title.place(((w - tr[2]) / 2.0).round(), at)?;
            at += tr[3] + px(layout.gap_s);
            for t in &texts {
                t.place(((w - t.rect()?[2]) / 2.0).round(), at)?;
                at += px(layout.body.line);
            }
            for d in [&icon, &title].into_iter().chain(&texts) {
                panel.Children()?.InsertAtTop(&d.visual)?;
            }
            root.InsertAtTop(&panel)?;
            self.marks
                .push(("card".into(), "panel", "phone card".into(), [x, cy, w, h]));
            drawn.extend([icon, title]);
            drawn.extend(texts);
        }
        if let Some(code) = self.content.code.clone() {
            // MainPage's card box, as the phone card's; inside it, centred (MainPage.LayoutV2 "Code card").
            let w = px(slots(3.0));
            let h = px(174.0 * u);
            let x = px(layout.content_right) - w;
            let cy = ((px(top_bar_bottom) + px(layout.safe_bottom) - h) / 2.0).round();
            let panel = self.gfx.compositor.CreateContainerVisual()?;
            panel.SetOffset(point(x, cy))?;
            let plate = self.gfx.fill(color::PANEL, w, h)?;
            plate.SetClip(&self.gfx.rounded_clip(w, h, px(layout.dialog_radius))?)?;
            panel.Children()?.InsertAtTop(&plate)?;
            let pad = px(layout.gap_l);
            let inner = w - 2.0 * pad;
            let (body_size, body_line) = (layout.body.size * scale, px(layout.body.line));
            fn body(text: &str, ink: u32, max: f32, (size, line): (f32, f32)) -> Text<'_> {
                Text {
                    text,
                    font: Font::Regular,
                    size,
                    line,
                    color: ink,
                    max_width: max.max(1.0),
                    max_lines: 6,
                    spacing: 0.0,
                }
            }
            let metrics = (body_size, body_line);
            // Each part: its visual, width, height and the gap above it; stacked and centred below.
            let mut parts: Vec<(windows::UI::Composition::Visual, f32, f32, f32)> = Vec::new();
            let mut qr_at = None;
            if let Some(icon) = code.icon {
                let side = px(20.0 * u);
                let glyph = self.gfx.icon(icon, side, color::PRIMARY)?;
                parts.push((glyph.visual.cast()?, side, side, 0.0));
                drawn.push(glyph);
            } else {
                // The QR's white frame: SignInLayout.QrSize inside QrPadding, QrRadius corners.
                let side = px(78.0 * u);
                let frame_pad = px(7.0 * u);
                let frame = side + 2.0 * frame_pad;
                let box_ = self.gfx.compositor.CreateContainerVisual()?;
                box_.SetSize(Vector2 { X: frame, Y: frame })?;
                let white = self.gfx.fill(color::PRIMARY, frame, frame)?;
                white.SetClip(&self.gfx.rounded_clip(frame, frame, px(6.0 * u))?)?;
                box_.Children()?.InsertAtTop(&white)?;
                if let Some(svg) = &code.qr {
                    let image = self.gfx.svg(svg.as_bytes(), side as u32)?;
                    image.place(frame_pad, frame_pad)?;
                    box_.Children()?.InsertAtTop(&image.visual)?;
                    drawn.push(image);
                }
                if code.waiting {
                    // The zone mark (20u, a unit's outline) in the QR's dark ink.
                    let size = px(20.0 * u);
                    let mark = super::mark::draw(
                        &self.gfx,
                        size,
                        px(u).max(1.0),
                        u * scale,
                        color::FILL_FOCUSED_TEXT,
                        true,
                    )?;
                    let at = ((frame - size) / 2.0).round();
                    mark.SetOffset(point(at, at))?;
                    box_.Children()?.InsertAtTop(&mark)?;
                }
                if let Some(fallback) = &code.fallback {
                    let line = self.gfx.text_centered(&body(
                        fallback,
                        color::FILL_FOCUSED_TEXT,
                        side,
                        metrics,
                    ))?;
                    let r = line.rect()?;
                    line.place(
                        ((frame - r[2]) / 2.0).round(),
                        ((frame - r[3]) / 2.0).round(),
                    )?;
                    box_.Children()?.InsertAtTop(&line.visual)?;
                    drawn.push(line);
                }
                qr_at = Some(parts.len());
                parts.push((box_.cast()?, frame, frame, 0.0));
                // The code: the page title in bold, tracked, on one line; a code too wide shrinks to fit (Viewbox
                // DownOnly). An empty code still keeps its line.
                let title_line = px(layout.page_title.line);
                let digits = self.gfx.text(&Text {
                    text: &code.code,
                    font: Font::Bold,
                    size: layout.page_title.size * scale,
                    line: title_line,
                    color: color::PRIMARY,
                    max_width: 1.0e6,
                    max_lines: 1,
                    spacing: px(1.5 * u),
                })?;
                let dw = digits.rect()?[2];
                let shrink = if dw > inner { inner / dw } else { 1.0 };
                let holder = self.gfx.compositor.CreateContainerVisual()?;
                holder.SetScale(windows_numerics::Vector3 {
                    X: shrink,
                    Y: shrink,
                    Z: 1.0,
                })?;
                digits.place(0.0, 0.0)?;
                holder.Children()?.InsertAtTop(&digits.visual)?;
                parts.push((
                    holder.cast()?,
                    (dw * shrink).round(),
                    (title_line * shrink).round(),
                    px(layout.gap_m),
                ));
                drawn.push(digits);
                // Where to enter it: tertiary, centred, wrapping; a unit under the code.
                let activate =
                    self.gfx
                        .text_centered(&body(&code.activate, TERTIARY, inner, metrics))?;
                let r = activate.rect()?;
                let ah = if code.activate.is_empty() {
                    px(layout.body.line)
                } else {
                    r[3]
                };
                parts.push((activate.visual.cast()?, r[2], ah, px(u)));
                drawn.push(activate);
            }
            // The pairing line, M under the rest: the small mark S before quaternary text, centred together.
            let row = self.gfx.compositor.CreateContainerVisual()?;
            let mark_side = px(8.0 * u);
            let lead = if code.busy {
                mark_side + px(layout.gap_s)
            } else {
                0.0
            };
            let status = self.gfx.text_centered(&body(
                &code.status,
                color::QUATERNARY,
                inner - lead,
                metrics,
            ))?;
            let sr = status.rect()?;
            let sh = sr[3].max(px(layout.body.line));
            let row_h = sh.max(if code.busy { mark_side } else { 0.0 });
            if code.busy {
                let line = (mark_side / 20.0).max(px(u / 2.0)).round().max(1.0);
                let mark =
                    super::mark::draw(&self.gfx, mark_side, line, u * scale, code.mark, false)?;
                mark.SetOffset(point(0.0, ((row_h - mark_side) / 2.0).round()))?;
                row.Children()?.InsertAtTop(&mark)?;
            }
            status.place(lead, ((row_h - sh) / 2.0).round())?;
            row.Children()?.InsertAtTop(&status.visual)?;
            drawn.push(status);
            parts.push((row.cast()?, lead + sr[2], row_h, px(layout.gap_m)));

            let total: f32 = parts.iter().map(|p| p.3 + p.2).sum();
            let mut at = ((h - total) / 2.0).max(pad).round();
            for (k, (visual, pw, ph, gap)) in parts.iter().enumerate() {
                at += gap;
                let px_ = ((w - pw) / 2.0).round();
                visual.SetOffset(point(px_, at))?;
                panel.Children()?.InsertAtTop(visual)?;
                if qr_at == Some(k) {
                    self.marks.push((
                        "qr".into(),
                        "image",
                        code.qr_name.clone(),
                        [x + px_, cy + at, *pw, *ph],
                    ));
                }
                at += ph;
            }
            root.InsertAtTop(&panel)?;
            self.marks
                .push(("card".into(), "panel", "code card".into(), [x, cy, w, h]));
        }
        if let Some(side) = self.content.side.clone() {
            // ProfileEditorPage: the card over the last three slots; the picture, the name M under it,
            // "Change picture" L under that, centred in the card.
            let w = px(slots(3.0));
            let h = px(174.0 * u);
            let x = px(layout.content_right) - w;
            let cy = ((px(top_bar_bottom) + px(layout.safe_bottom) - h) / 2.0).round();
            let panel = self.gfx.compositor.CreateContainerVisual()?;
            panel.SetOffset(point(x, cy))?;
            let plate = self.gfx.fill(color::PANEL, w, h)?;
            plate.SetClip(&self.gfx.rounded_clip(w, h, px(layout.dialog_radius))?)?;
            panel.Children()?.InsertAtTop(&plate)?;
            let inner = w - 2.0 * px(layout.gap_l);
            let picture = px(70.0 * u);
            let name = self.gfx.text(&Text {
                text: &side.name,
                font: Font::Semibold,
                size: layout.heading.size * scale,
                line: px(layout.heading.line),
                color: if side.placeholder {
                    color::QUATERNARY
                } else {
                    color::PRIMARY
                },
                max_width: inner,
                max_lines: 1,
                spacing: 0.0,
            })?;
            let focused = focus == Some((self.content.items.len(), 0));
            let ink = if focused {
                color::FILL_FOCUSED_TEXT
            } else {
                color::PRIMARY
            };
            let label = self.gfx.text(&Text {
                text: &side.button,
                font: Font::Semibold,
                size: layout.body.size * scale,
                line: px(layout.body.line),
                color: ink,
                max_width: inner,
                max_lines: 1,
                spacing: 0.0,
            })?;
            let name_h = if side.name.is_empty() {
                0.0
            } else {
                px(layout.gap_m) + px(layout.heading.line)
            };
            let total = picture + name_h + px(layout.gap_l) + height;
            let mut at = ((h - total) / 2.0).round();
            let picture_x = ((w - picture) / 2.0).round();
            let place = [
                (x + picture_x) / scale,
                (cy + at) / scale,
                picture / scale,
                picture / scale,
            ];
            if self.picture != Some(place) {
                self.picture = Some(place);
                self.send(Event::Picture(place));
            }
            self.pictures.profile(
                &self.gfx,
                &panel,
                &side.avatar,
                [picture_x, at, picture, picture],
                &mut drawn,
            )?;
            at += picture;
            if !side.name.is_empty() {
                at += px(layout.gap_m);
                name.place(((w - name.rect()?[2]) / 2.0).round(), at)?;
                panel.Children()?.InsertAtTop(&name.visual)?;
                at += px(layout.heading.line);
            }
            at += px(layout.gap_l);
            let pad = px(layout.gap_m);
            let bw = pad + label.rect()?[2] + pad;
            let pill = self.gfx.compositor.CreateContainerVisual()?;
            let bx = ((w - bw) / 2.0).round();
            pill.SetOffset(point(bx, at))?;
            let fill = if focused {
                color::FILL_FOCUSED
            } else {
                color::with_alpha(color::PRIMARY, BUTTON_FILL)
            };
            let pill_plate = self.gfx.fill(fill, bw, height)?;
            pill_plate.SetClip(&self.gfx.rounded_clip(bw, height, height / 2.0)?)?;
            pill.Children()?.InsertAtTop(&pill_plate)?;
            if focused {
                let outline = self.gfx.outline(
                    bw + 2.0 * reach,
                    height + 2.0 * reach,
                    height / 2.0 + reach,
                    px(layout.focus_line),
                )?;
                outline.SetOffset(point(-reach, -reach))?;
                pill.Children()?.InsertAtTop(&outline)?;
            }
            let ly = ((height - px(layout.body.line)) / 2.0).round() - px(layout.label_lift);
            label.place(pad, ly)?;
            pill.Children()?.InsertAtTop(&label.visual)?;
            panel.Children()?.InsertAtTop(&pill)?;
            root.InsertAtTop(&panel)?;
            self.marks
                .push(("card".into(), "panel", "picture card".into(), [x, cy, w, h]));
            self.marks.push((
                "card-button".into(),
                "button",
                side.button,
                [x + bx, cy + at, bw, height],
            ));
            drawn.extend([name, label]);
        }
        if let Some((text, error)) = &self.content.description {
            // On the safe bottom, the column plus 30u wide, two lines at most (ProfileEditorPage.Description).
            let description = self.gfx.text(&Text {
                text,
                font: Font::Regular,
                size: layout.caption.size * scale,
                line: px(layout.caption.line),
                color: if *error {
                    DESTRUCTIVE_ON_DARK
                } else {
                    color::SECONDARY
                },
                max_width: px(column_w + 30.0 * u),
                max_lines: 2,
                spacing: 0.0,
            })?;
            let r = description.rect()?;
            let lines = (r[3] / px(layout.caption.line)).round().max(1.0);
            let dy = px(layout.safe_bottom) - lines * px(layout.caption.line);
            description.place(px(layout.content_left), dy)?;
            root.InsertAtTop(&description.visual)?;
            self.marks.push((
                "description".into(),
                "text",
                "description".into(),
                [px(layout.content_left), dy, r[2], r[3]],
            ));
            drawn.push(description);
        }
        self._sweep = None;
        if self.content.loading {
            self.draw_skeleton()?;
        }
        self._drawn = drawn;
        if let Some(choice) = &mut self.choice {
            let mut scene = draw_choice(&self.gfx, self.window, &choice.data)?;
            scene.redraw(
                &self.gfx,
                &self.motion,
                self.window,
                &choice.data,
                choice.focus,
                ChoiceRows::All,
            )?;
            let children = choice.overlay.Children()?;
            children.RemoveAll()?;
            scene.layer.SetScale(self.root.Scale()?)?;
            children.InsertAtTop(&scene.layer)?;
            choice.scene = Some(scene);
        }
        Ok(())
    }

    /// While the page loads: the page's own drawing goes, and a placeholder takes the place and shape of each field and
    /// row, the first button of each button row, the side picture (round) and the side button, all under one light
    /// (the grid's skeleton, ui-components Loading).
    fn draw_skeleton(&mut self) -> Result<()> {
        let scale = scale_for(self.window, &XBOX);
        let shapes = crate::signin::skeleton_shapes(
            self.marks
                .iter()
                .map(|(id, kind, _, r)| (id.as_str(), *kind, *r)),
            self.picture
                .map(|p| [p[0] * scale, p[1] * scale, p[2] * scale, p[3] * scale]),
        );
        let root = self.root.Children()?;
        root.RemoveAll()?;
        let sweep = super::grid::Sweep::new(&self.gfx, self.window.0)?;
        for (r, radius) in shapes {
            root.InsertAtTop(&sweep.tile(&self.gfx, (r[0], r[1]), (r[2], r[3]), radius)?)?;
        }
        self._sweep = Some(sweep);
        Ok(())
    }

    /// The page at rest as a Trueline screen, in epx.
    pub fn trueline(&self) -> Option<String> {
        let layout = Layout::new(XBOX);
        let scale = scale_for(self.window, &XBOX);
        let size = (self.window.0 / scale, self.window.1 / scale);
        let mut screen = Screen::new("Rust sign-in", &layout, size, false);
        for (id, kind, name, px) in &self.marks {
            screen.push(Part::new(
                id.as_str(),
                kind,
                name.as_str(),
                Rect::from_px(*px, scale, (0.0, 0.0)),
            ));
        }
        Some(screen.to_json())
    }
}
