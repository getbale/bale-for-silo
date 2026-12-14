//! Who's watching and Manage profiles (ui-pages.md B.2 item 10; ProfilesPage.LayoutV2.cs), drawn for a host that
//! keeps every decision: the title, the account line, rows of round pictures (at most six, centred) with their names,
//! an inline error, and the buttons on the safe bottom. The host sends the page as JSON; pictures come as files by
//! key (a PNG/JPEG through WIC, an SVG through Direct2D). Events: a tile or button chosen, the pictures wanted, focus.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use windows::UI::Composition::{Compositor, ContainerVisual};
use windows_core::Result;
use windows_numerics::Vector2;

use super::gfx::{Drawn, Graphics, point};
use super::round::{self, Pictures};
use super::system::{GpuMemory, Memory, UiThread};
use super::text::{Font, Text};
use crate::icon::Icon;
use crate::input::Action;
use crate::layout::{Layout, XBOX, color, scale_for};
use crate::log;
use crate::profiles::{At, COLUMNS, Move, Picker};
use crate::trueline::{Item as Part, Rect, Screen};

super::slot::page_slot!(ProfilesView);

const TERTIARY: u32 = 0xFFC8_CCD2;
const DESTRUCTIVE_ON_DARK: u32 = 0xFFFF_6B78;
/// The Add circle's rest fill and the buttons' (ui-tokens rest and pill fills).
const ADD_FILL: f32 = 0.06;
const BUTTON_FILL: f32 = 0.10;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tile {
    pub name: String,
    pub initial: String,
    /// The tint picture's key (shown until the avatar is in), and the avatar's.
    pub fill: Option<String>,
    pub picture: Option<String>,
    pub locked: bool,
    pub add: bool,
    /// Manage profiles' pencil badge.
    pub badge: bool,
    /// What Narrator says on focus (the name, "PIN protected", "Kids profile", "Edit"); the name when empty.
    pub spoken: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Button {
    pub label: String,
    pub icon: Option<Icon>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Content {
    pub title: String,
    pub subtitle: String,
    /// Manage profiles' line is secondary; Who's watching's quaternary.
    pub subtitle_secondary: bool,
    pub error: String,
    pub tiles: Vec<Tile>,
    pub buttons: Vec<Button>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// A tile or a button was chosen.
    Chosen(At),
    /// The keys of the pictures the page wants (JSON array).
    Want(String),
    /// Focus moved; its name for Narrator.
    Focus(At, String),
}

/// The keys as a JSON array of strings.
fn json_keys(keys: &[String]) -> String {
    let mut out = String::from("[");
    for (k, key) in keys.iter().enumerate() {
        if k > 0 {
            out.push(',');
        }
        out.push('"');
        for c in key.chars() {
            match c {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
                c => out.push(c),
            }
        }
        out.push('"');
    }
    out.push(']');
    out
}

/// A drawn part for Trueline: id, kind, name, pixels, and the part it sits in.
type Mark = (String, &'static str, String, [f32; 4], Option<String>);

pub struct ProfilesView {
    gfx: Graphics,
    ui: UiThread,
    events: Arc<dyn Fn(Event) + Send + Sync>,
    root: ContainerVisual,
    window: (f32, f32),
    content: Content,
    model: Picker,
    active: bool,
    rebuilding: bool,
    /// The files of the pictures by key (None: none to be had).
    files: HashMap<String, Option<PathBuf>>,
    asked: HashSet<String>,
    pictures: Pictures,
    layers: Vec<(At, bool, ContainerVisual)>,
    _drawn: Vec<Drawn>,
    /// Trueline: what was drawn where, in pixels.
    marks: Vec<Mark>,
    /// How far the block is scrolled, in epx.
    scroll: f32,
    block: Option<(ContainerVisual, f32)>,
}

impl ProfilesView {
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
            model: Picker::default(),
            active: true,
            rebuilding: false,
            files: HashMap::new(),
            asked: HashSet::new(),
            pictures: Pictures::default(),
            layers: Vec::new(),
            _drawn: Vec::new(),
            marks: Vec::new(),
            scroll: 0.0,
            block: None,
        })
    }

    fn send(&self, event: Event) {
        let events = self.events.clone();
        self.ui.post(move || events(event));
    }

    /// The page as it is now; focus keeps its place as far as it still exists.
    pub fn set(&mut self, content: Content) -> Result<()> {
        if content == self.content {
            return Ok(());
        }
        self.content = content;
        self.model
            .set(self.content.tiles.len(), self.content.buttons.len());
        let wanted: Vec<String> = self
            .content
            .tiles
            .iter()
            .flat_map(|t| [t.fill.clone(), t.picture.clone()])
            .flatten()
            .filter(|key| !self.files.contains_key(key) && self.asked.insert(key.clone()))
            .collect();
        if !wanted.is_empty() {
            self.send(Event::Want(json_keys(&wanted)));
        }
        self.draw()?;
        self.tell();
        Ok(())
    }

    /// The file of a wanted picture (None: it can't be had).
    pub fn picture(&mut self, key: &str, path: Option<PathBuf>) -> Result<()> {
        self.asked.remove(key);
        self.pictures.delivered(&self.gfx, key, path.as_deref())?;
        self.files.insert(key.to_owned(), path);
        Ok(())
    }

    pub fn focus(&mut self, at: At) -> Result<()> {
        if self.model.focus(at) {
            self.show_focus()?;
            self.tell();
        }
        Ok(())
    }

    pub fn input(&mut self, action: Action) -> Result<Move> {
        let moved = self.model.apply(action);
        match moved {
            Move::Moved => {
                self.show_focus()?;
                self.tell();
            }
            Move::Chosen(at) => self.send(Event::Chosen(at)),
            _ => {}
        }
        Ok(moved)
    }

    fn tell(&self) {
        let at = self.model.at();
        let name = match at {
            At::Tile(i) => self.content.tiles.get(i).map(|t| {
                if t.spoken.is_empty() {
                    t.name.clone()
                } else {
                    t.spoken.clone()
                }
            }),
            At::Button(j) => self.content.buttons.get(j).map(|b| b.label.clone()),
        };
        if let Some(name) = name {
            self.send(Event::Focus(at, name));
        }
    }

    pub fn set_active(&mut self, active: bool) -> Result<()> {
        if active != self.active {
            self.active = active;
            self.show_focus()?;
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

    pub fn memory(&self) -> Memory {
        self.gfx.memory()
    }

    pub fn gpu_memory(&self) -> Result<GpuMemory> {
        self.gfx.gpu_memory()
    }

    pub fn at(&self) -> At {
        self.model.at()
    }

    pub fn tiles(&self) -> usize {
        self.content.tiles.len()
    }

    /// The tiles' names, then what focus is on (a tile's name or a button's label).
    pub fn names(&self) -> (Vec<String>, String) {
        let names = self.content.tiles.iter().map(|t| t.name.clone()).collect();
        let focus = match self.model.at() {
            At::Tile(i) => self.content.tiles.get(i).map(|t| t.name.clone()),
            At::Button(j) => self.content.buttons.get(j).map(|b| b.label.clone()),
        };
        (names, focus.unwrap_or_default())
    }

    /// Focus on a button, with `tile` as the picture Up returns to.
    pub fn focus_button(&mut self, button: usize, tile: usize) -> Result<()> {
        self.model.remember_tile(tile);
        self.focus(At::Button(button))
    }

    pub fn rebuild(&mut self) -> Result<()> {
        self.rebuilding = false;
        self.root.Children()?.RemoveAll()?;
        self.pictures = Pictures::default();
        self.gfx.recreate_device()?;
        self.draw()
    }

    fn recover(&mut self) {
        if !self.rebuilding && self.gfx.is_lost() {
            log::write("graphics device lost: rebuilding profiles");
            self.rebuilding = true;
            self.ui.post_idle(|| {
                with("rebuild", ProfilesView::rebuild);
            });
        }
    }

    fn show_focus(&mut self) -> Result<()> {
        round::show(&self.layers, self.active.then(|| self.model.at()))?;
        let Some((block, room)) = &self.block else {
            return Ok(());
        };
        let layout = Layout::new(XBOX);
        let scale = scale_for(self.window, &XBOX);
        let viewport = layout.safe_bottom
            - layout.button_height
            - layout.gap_m
            - layout.bar_top
            - layout.bar_height;
        let picture = 56.0 * layout.platform.height / 270.0;
        let tiles_top =
            layout.page_title.line + layout.gap_s + layout.body.line + 2.0 * layout.gap_l;
        let tile_h = picture + layout.gap_m + layout.body.line;
        if let Some(At::Tile(i)) = self.active.then(|| self.model.at()) {
            let row = (i / COLUMNS) as f32;
            if row == 0.0 {
                self.scroll = 0.0;
            } else {
                let reach = layout.focus_reach;
                let y0 = tiles_top + row * (tile_h + layout.gap_l) - reach;
                let y1 = y0 + picture + 2.0 * reach + layout.gap_m + layout.body.line;
                if y1 - self.scroll > viewport {
                    self.scroll = y1 - viewport;
                }
                if y0 < self.scroll {
                    self.scroll = y0;
                }
            }
        }
        self.scroll = self.scroll.clamp(0.0, *room);
        block.SetOffset(point(0.0, -(self.scroll * scale).round()))
    }

    fn draw(&mut self) -> Result<()> {
        self.root.Children()?.RemoveAll()?;
        self.pictures.begin();
        self.layers.clear();
        self.marks.clear();
        let layout = Layout::new(XBOX);
        let scale = scale_for(self.window, &XBOX);
        let px = |epx: f32| (epx * scale).round();
        let u = layout.platform.height / 270.0;
        let root = self.root.Children()?;
        let mut drawn = Vec::new();
        let width = self.window.0;
        let centre_x = |w: f32| ((width - w) / 2.0).round();

        // The block: title, S, account line, 2 L, rows L apart, the error M under; centred between the top bar and the
        // space above the buttons (ProfilesLayout.PickerTop).
        let picture = 56.0 * u;
        let tile_w = picture + layout.gap_l;
        let tile_h = picture + layout.gap_m + layout.body.line;
        let rows = self.content.tiles.len().div_ceil(COLUMNS).max(1);
        let error_h = if self.content.error.is_empty() {
            0.0
        } else {
            layout.gap_m + 2.0 * layout.body.line
        };
        let tiles_top =
            layout.page_title.line + layout.gap_s + layout.body.line + 2.0 * layout.gap_l;
        let block_h = tiles_top
            + rows as f32 * tile_h
            + (rows as f32 - 1.0) * layout.gap_l
            + error_h
            + layout.caption.line;
        let top_bar_bottom = layout.bar_top + layout.bar_height;
        let picker_bottom = layout.safe_bottom - layout.button_height - layout.gap_m;
        let top = ((top_bar_bottom + picker_bottom - block_h) / 2.0).max(top_bar_bottom);
        // The block scrolls inside the space between the top bar and the buttons when it is taller (ProfilesPage.Reveal:
        // the first row shows the heading too; a lower row is brought just into view).
        let viewport = picker_bottom - top_bar_bottom;
        let room = (block_h - viewport).max(0.0);
        let pane = self.gfx.compositor.CreateContainerVisual()?;
        pane.SetSize(Vector2 {
            X: width,
            Y: self.window.1,
        })?;
        let clip = self.gfx.compositor.CreateInsetClip()?;
        clip.SetTopInset(px(top_bar_bottom))?;
        clip.SetBottomInset((self.window.1 - px(picker_bottom)).max(0.0))?;
        pane.SetClip(&clip)?;
        let block = self.gfx.compositor.CreateContainerVisual()?;
        self.block = Some((block.clone(), room));
        pane.Children()?.InsertAtTop(&block)?;
        root.InsertAtTop(&pane)?;
        let in_block = block.Children()?;

        let line = |gfx: &Graphics,
                    text: &str,
                    font: Font,
                    style: crate::layout::TextSize,
                    ink: u32,
                    max: f32| {
            gfx.text(&Text {
                text,
                font,
                size: style.size * scale,
                line: px(style.line),
                color: ink,
                max_width: max.max(1.0),
                max_lines: 1,
                spacing: 0.0,
            })
        };
        let wide = px(layout.content_right - layout.content_left);
        let title = line(
            &self.gfx,
            &self.content.title,
            Font::Bold,
            layout.page_title,
            color::PRIMARY,
            wide,
        )?;
        let w = title.rect()?[2];
        title.place(centre_x(w), px(top))?;
        in_block.InsertAtTop(&title.visual)?;
        self.marks.push((
            "title".into(),
            "text",
            "page title".into(),
            title.rect()?,
            None,
        ));
        drawn.push(title);
        if !self.content.subtitle.is_empty() {
            let ink = if self.content.subtitle_secondary {
                color::SECONDARY
            } else {
                color::QUATERNARY
            };
            let sub = line(
                &self.gfx,
                &self.content.subtitle,
                Font::Regular,
                layout.body,
                ink,
                wide,
            )?;
            let w = sub.rect()?[2];
            sub.place(centre_x(w), px(top + layout.page_title.line + layout.gap_s))?;
            in_block.InsertAtTop(&sub.visual)?;
            self.marks.push((
                "subtitle".into(),
                "text",
                "account line".into(),
                sub.rect()?,
                None,
            ));
            drawn.push(sub);
        }

        let side = px(picture);
        let reach = px(layout.focus_reach);
        for (k, tile) in self.content.tiles.iter().enumerate() {
            let row = k / COLUMNS;
            let start = row * COLUMNS;
            let length = (self.content.tiles.len() - start).min(COLUMNS);
            let row_x = (width - px(tile_w) * length as f32) / 2.0;
            let x = (row_x + px(tile_w) * (k - start) as f32 + (px(tile_w) - side) / 2.0).round();
            let y = px(top + tiles_top + row as f32 * (tile_h + layout.gap_l));
            let cell = self.gfx.compositor.CreateContainerVisual()?;
            cell.SetOffset(point(x, y))?;
            let children = cell.Children()?;
            if tile.add {
                let fill =
                    self.gfx
                        .fill(color::with_alpha(color::PRIMARY, ADD_FILL), side, side)?;
                fill.SetClip(&self.gfx.rounded_clip(side, side, side / 2.0)?)?;
                children.InsertAtTop(&fill)?;
                let icon = px(16.0 * u);
                // ProfilesLayout.AddStroke.
                let plus = self
                    .gfx
                    .icon_stroked(Icon::Plus, icon, color::SECONDARY, 1.8)?;
                plus.place(((side - icon) / 2.0).round(), ((side - icon) / 2.0).round())?;
                children.InsertAtTop(&plus.visual)?;
                drawn.push(plus);
            } else {
                let fill = self.gfx.fill(color::PANEL, side, side)?;
                fill.SetClip(&self.gfx.rounded_clip(side, side, side / 2.0)?)?;
                children.InsertAtTop(&fill)?;
                self.pictures
                    .add(&self.gfx, &cell, tile.fill.as_deref(), side, Some(fill))?;
                // ProfilePicture: the initial, bold, a third of the picture, until the avatar is in.
                let letter = self.gfx.text(&Text {
                    text: &tile.initial,
                    font: Font::Bold,
                    size: side / 3.0,
                    line: (side / 3.0 * 1.25).round(),
                    color: color::PRIMARY,
                    max_width: side,
                    max_lines: 1,
                    spacing: 0.0,
                })?;
                let r = letter.rect()?;
                letter.place(((side - r[2]) / 2.0).round(), ((side - r[3]) / 2.0).round())?;
                children.InsertAtTop(&letter.visual)?;
                self.pictures.add(
                    &self.gfx,
                    &cell,
                    tile.picture.as_deref(),
                    side,
                    Some(letter.visual.clone()),
                )?;
                drawn.push(letter);
            }
            for focused in [false, true] {
                let layer = self.gfx.compositor.CreateContainerVisual()?;
                children.InsertAtTop(&layer)?;
                let children = layer.Children()?;
                self.layers.push((At::Tile(k), focused, layer));
                if tile.badge {
                    // The pencil badge on the picture's lower right: panel surface, white with a dark pencil on focus.
                    let badge = px(15.0 * u);
                    let fill = if focused {
                        color::PRIMARY
                    } else {
                        color::PANEL
                    };
                    let circle = self.gfx.fill(fill, badge, badge)?;
                    circle.SetClip(&self.gfx.rounded_clip(badge, badge, badge / 2.0)?)?;
                    circle.SetOffset(point(side - badge, side - badge))?;
                    children.InsertAtTop(&circle)?;
                    let icon = px(7.0 * u);
                    let ink = if focused {
                        color::FILL_FOCUSED_TEXT
                    } else {
                        color::PRIMARY
                    };
                    let pencil = self.gfx.icon(Icon::Pencil, icon, ink)?;
                    pencil.place(
                        side - badge + ((badge - icon) / 2.0).round(),
                        side - badge + ((badge - icon) / 2.0).round(),
                    )?;
                    children.InsertAtTop(&pencil.visual)?;
                    drawn.push(pencil);
                }
                if focused {
                    let outline = self.gfx.outline(
                        side + 2.0 * reach,
                        side + 2.0 * reach,
                        side / 2.0 + reach,
                        px(layout.focus_line),
                    )?;
                    outline.SetOffset(point(-reach, -reach))?;
                    children.InsertAtTop(&outline)?;
                }
                // The name M under the picture, one line, at most the tile wide; the lock S-ish before it.
                let lock = px(5.5 * u);
                let lock_gap = px(2.5 * u);
                let mut max = px(tile_w);
                if tile.locked {
                    max -= lock + lock_gap;
                }
                let (font, ink) = if focused {
                    (Font::Semibold, color::PRIMARY)
                } else {
                    (Font::Regular, TERTIARY)
                };
                let name = line(&self.gfx, &tile.name, font, layout.body, ink, max)?;
                let name_w = name.rect()?[2];
                let total = name_w + if tile.locked { lock + lock_gap } else { 0.0 };
                let mut name_x = ((side - total) / 2.0).round();
                let name_y = side + px(layout.gap_m);
                if tile.locked {
                    // ProfilesLayout.LockStroke.
                    let icon = self.gfx.icon_stroked(Icon::Lock, lock, ink, 2.4)?;
                    icon.place(
                        name_x,
                        name_y + ((px(layout.body.line) - lock) / 2.0).round(),
                    )?;
                    children.InsertAtTop(&icon.visual)?;
                    drawn.push(icon);
                    name_x += lock + lock_gap;
                }
                name.place(name_x, name_y)?;
                children.InsertAtTop(&name.visual)?;
                if !focused {
                    self.marks.push((
                        format!("tile{k}"),
                        "button",
                        tile.name.clone(),
                        [x, y, side, side],
                        None,
                    ));
                    let r = name.rect()?;
                    self.marks.push((
                        format!("tile{k}-name"),
                        "text",
                        "profile name".into(),
                        [x + r[0], y + r[1], r[2], r[3]],
                        Some(format!("tile{k}")),
                    ));
                }
                drawn.push(name);
            }
            in_block.InsertAtTop(&cell)?;
        }
        if !self.content.error.is_empty() {
            let error = self.gfx.text(&Text {
                text: &self.content.error,
                font: Font::Regular,
                size: layout.body.size * scale,
                line: px(layout.body.line),
                color: DESTRUCTIVE_ON_DARK,
                max_width: wide,
                max_lines: 2,
                spacing: 0.0,
            })?;
            let w = error.rect()?[2];
            let y = top
                + tiles_top
                + rows as f32 * tile_h
                + (rows as f32 - 1.0) * layout.gap_l
                + layout.gap_m;
            error.place(centre_x(w), px(y))?;
            in_block.InsertAtTop(&error.visual)?;
            drawn.push(error);
        }

        // The buttons on the safe bottom, centred, M apart: icon and label inside a pill.
        let height = px(layout.button_height);
        // PillButton.Labelled: M padding, the 7u icon S before a Semibold label.
        let pad = px(layout.gap_m);
        let icon_side = px(layout.field_icon);
        let mut pills = Vec::new();
        for (j, button) in self.content.buttons.iter().enumerate() {
            let button_layer = self.gfx.compositor.CreateContainerVisual()?;
            for focused in [false, true] {
                let ink = if focused {
                    color::FILL_FOCUSED_TEXT
                } else {
                    color::PRIMARY
                };
                let label = line(
                    &self.gfx,
                    &button.label,
                    Font::Semibold,
                    layout.body,
                    ink,
                    wide,
                )?;
                let label_w = label.rect()?[2];
                let icon_w = if button.icon.is_some() {
                    icon_side + px(layout.gap_s)
                } else {
                    0.0
                };
                let w = pad + icon_w + label_w + pad;
                let visual = self.gfx.compositor.CreateContainerVisual()?;
                visual.SetSize(Vector2 { X: w, Y: height })?;
                let fill = if focused {
                    color::FILL_FOCUSED
                } else {
                    color::with_alpha(color::PRIMARY, BUTTON_FILL)
                };
                let plate = self.gfx.fill(fill, w, height)?;
                plate.SetClip(&self.gfx.rounded_clip(w, height, height / 2.0)?)?;
                visual.Children()?.InsertAtTop(&plate)?;
                if focused {
                    let outline = self.gfx.outline(
                        w + 2.0 * reach,
                        height + 2.0 * reach,
                        height / 2.0 + reach,
                        px(layout.focus_line),
                    )?;
                    outline.SetOffset(point(-reach, -reach))?;
                    visual.Children()?.InsertAtTop(&outline)?;
                }
                if let Some(icon) = button.icon {
                    let glyph = self.gfx.icon(icon, icon_side, ink)?;
                    glyph.place(pad, ((height - icon_side) / 2.0).round())?;
                    visual.Children()?.InsertAtTop(&glyph.visual)?;
                    drawn.push(glyph);
                }
                let y = ((height - px(layout.body.line)) / 2.0).round() - px(layout.label_lift);
                label.place(pad + icon_w, y)?;
                visual.Children()?.InsertAtTop(&label.visual)?;
                button_layer.Children()?.InsertAtTop(&visual)?;
                self.layers.push((At::Button(j), focused, visual));
                if focused {
                    drawn.push(label);
                } else {
                    pills.push((button_layer.clone(), w, label));
                }
            }
        }
        let gap = px(layout.gap_m);
        let total: f32 =
            pills.iter().map(|p| p.1).sum::<f32>() + gap * pills.len().saturating_sub(1) as f32;
        let mut x = centre_x(total);
        let y = px(layout.safe_bottom) - height;
        for (j, (visual, w, label)) in pills.into_iter().enumerate() {
            visual.SetOffset(point(x, y))?;
            root.InsertAtTop(&visual)?;
            let id = format!("button{j}");
            self.marks.push((
                id.clone(),
                "button",
                self.content.buttons[j].label.clone(),
                [x, y, w, height],
                None,
            ));
            let r = label.rect()?;
            self.marks.push((
                format!("{id}-label"),
                "text",
                "button label".into(),
                [x + r[0], y + r[1], r[2], r[3]],
                Some(id),
            ));
            drawn.push(label);
            x += w + gap;
        }
        self._drawn = drawn;
        self.pictures.finish(&self.gfx, &self.files)?;
        self.show_focus()
    }

    /// The page at rest as a Trueline screen, in epx.
    pub fn trueline(&self) -> Option<String> {
        let layout = Layout::new(XBOX);
        let scale = scale_for(self.window, &XBOX);
        let size = (self.window.0 / scale, self.window.1 / scale);
        let mut screen = Screen::new("Rust profiles", &layout, size, false);
        for (id, kind, name, px, inside) in &self.marks {
            let mut part = Part::new(
                id.as_str(),
                kind,
                name.as_str(),
                Rect::from_px(*px, scale, (0.0, 0.0)),
            );
            if let Some(inside) = inside {
                part = part.with("in", inside.as_str()).with("centre", "x");
            } else if *kind == "text" {
                part = part.with("centre", "x");
            }
            if *kind == "button" && id.starts_with("button") {
                part = part.with("spaced", "buttons");
            }
            if *kind == "button" && id.starts_with("tile") {
                part = part.with("spaced", "tiles");
            }
            screen.push(part);
        }
        Some(screen.to_json())
    }
}
