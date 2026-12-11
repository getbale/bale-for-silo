//! The grid page (ui-pages.md B.2 item 2): a page title under the host's bar and cards in rows of the rail's slots,
//! scrolling by whole pitches under one fixed mask. It draws what [`Grid`] says, keeps visuals only for the rows near
//! focus and asks its host for the pictures of the rows near them; the host downloads them and says where they are.
//!
//! The host owns the content: it sets the items, the state (loading, empty, error), the next page's state and the
//! header (a count, a caption over the title, and controls on the title line that open the host's own panels), and
//! gets [`Event`]s back on the UI thread, always after the call that caused them has returned. A library's
//! Collections list puts its cards in shelves: each starts a new row, the focused one's name shows in the controls
//! slot and the others are dimmed.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use windows::UI::Composition::{CompositionScopedBatch, Compositor, ContainerVisual, Visual};
use windows::UI::ViewManagement::UISettings;
use windows_core::{Interface, Result, h};
use windows_numerics::Vector2;

use super::card::{CardView, Rings};
use super::gfx::{Drawn, EdgeFade, Fade, Graphics, point};
use super::motion::Motion;
use super::pictures::{Loader, UploadBudget};
use super::system::{GpuMemory, Memory, UiThread};
use super::text::{Font, Text};
use crate::card::{BadgeStyle, Face};
use crate::grid::{Body, Grid, GridLines, Move};
use crate::icon::Glyph;
use crate::input::Action;
use crate::layout::{Layout, XBOX, color, scale_for, timing};
use crate::log;

super::slot::page_slot!(GridView);

/// Rows of pictures asked for beyond the rows that hold visuals, each way.
const PREFETCH_ROWS: usize = 1;
/// Rows left under focus when the next page is wanted (Bale.Core `GridPrefetch.MinimumRows`).
const PAGING_ROWS: usize = 4;
/// The skeleton's sweep: one pass (TM-15) and its light's peak (ui-components Loading).
const SWEEP_MS: u64 = 1600;
const SWEEP_ALPHA: f32 = 0.07;
/// A focused pill's ink.
const PILL_INK: u32 = 0xFF11_1111;
/// A pill at rest: white 10 %, its label white 60 % (ui-tokens `fill.pill`, `pill.label_alpha`); a selected one white
/// 20 % with a bright label.
const PILL_REST: f32 = 0.10;
const PILL_SELECTED: f32 = 0.20;
const PILL_LABEL_REST: f32 = 0.60;
/// A Filter pill's count badge (the XAML toolbar's): black 25 %.
const PILL_BADGE: u32 = 0x4000_0000;
/// The other shelves while focus is on a card (ui-tokens `grid section dim`).
const SECTION_DIM: f32 = 0.35;
/// The eyebrow style's letter spacing, in ems (ui-tokens, the XAML `SkylineEyebrowStyle`).
const EYEBROW_SPACING: f32 = 0.26;
/// The shelf name's widest, as a share of the content width (ui-pages.md B.2 item 2).
const SHELF_SHARE: f32 = 0.4;

/// One card of the grid.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    /// The host's id, given back when the card is activated.
    pub id: String,
    pub face: Face,
    /// The host's key for the card's picture, if it has one.
    pub picture: Option<String>,
    /// What a screen reader says for the card.
    pub name: String,
    /// The card's shelf, an index into the page's sections (0 when it has none).
    pub section: usize,
}

/// A control on the title line (ui-pages.md B.2 item 1): a B.4 selector pill.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Control {
    pub label: String,
    /// A second, quieter part of the label (a sort's direction).
    pub detail: Option<String>,
    pub glyph: Option<Glyph>,
    /// A count in a dark badge after the label (active filters).
    pub badge: Option<String>,
    /// Selected (a chosen media kind, active filters): the brighter fill and label.
    pub active: bool,
    /// What a screen reader says.
    pub name: String,
}

/// What the page shows around its title.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Header {
    /// After the title ("24 items").
    pub count: Option<String>,
    /// A note in the gap over the title line (a saved list shown in place of recommendations).
    pub caption: Option<String>,
    pub controls: Vec<Control>,
}

/// What the page shows besides cards.
#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// The first page is on its way: the skeleton.
    Loading,
    /// The items.
    Content,
    /// No items: a heading and its hint centred on the screen.
    Empty { heading: String, hint: String },
    /// The items could not be loaded: the message, and Retry.
    Error { message: String },
}

/// The next page's state, under the last row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum More {
    #[default]
    Idle,
    Loading,
    /// It failed: "Couldn't load more" and Retry under the last row.
    Failed,
}

/// What the page tells its host.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// A card was activated.
    Activate { index: usize, id: String },
    /// The pictures wanted now, nearest first; any other the host holds for this page can go.
    WantPictures(Vec<String>),
    /// Focus moved: a card (`index`), or a Retry button (`None`); `last_visible` is the last card on screen at rest.
    Focus {
        index: Option<usize>,
        last_visible: Option<usize>,
        name: String,
    },
    /// Focus is near the last loaded row: time for the next page.
    NearEnd {
        index: usize,
        last_visible: Option<usize>,
    },
    /// Retry the first page.
    Retry,
    /// Retry the next page.
    RetryMore,
    /// A header control was activated.
    Control { index: usize },
    /// Focus moved to a header control.
    ControlFocus { index: usize, name: String },
}

/// Where focus and the scroll target are, and what is held.
#[derive(Clone, Debug)]
pub struct Where {
    pub state: String,
    pub focus: usize,
    pub on_footer: bool,
    /// The header control with focus, if focus is there.
    pub control: Option<usize>,
    pub top_row: usize,
    pub count: usize,
    /// The scroll target, in epx.
    pub offset: f32,
    pub realised_cards: usize,
    pub pictures_shown: usize,
    pub pending: usize,
    pub files: usize,
    pub wanted: usize,
}

/// The visuals of a page, dropped and rebuilt as one (a resize, a lost device).
struct Scene {
    layout: Layout,
    lines: GridLines,
    scale: f32,
    scroll: ContainerVisual,
    cards: BTreeMap<usize, CardView>,
    rings: Rings,
    _edges: Vec<EdgeFade>,
    title: ContainerVisual,
    _title: Vec<Drawn>,
    /// The focused card's shelf, named in the controls slot.
    shelf: ContainerVisual,
    _shelf: Option<Drawn>,
    /// The skeleton, or the empty or error message, over the page.
    overlay: ContainerVisual,
    _overlay: Vec<Drawn>,
    footer: Option<(ContainerVisual, Vec<Drawn>)>,
    /// The skeleton's light: its position, shared by every placeholder.
    sweep: Option<windows::UI::Composition::CompositionPropertySet>,
}

pub struct GridView {
    gfx: Graphics,
    motion: Motion,
    loader: Loader,
    ui: UiThread,
    events: Arc<dyn Fn(Event) + Send + Sync>,
    title: String,
    header: Header,
    /// Shelf names by section (`None`: the unnamed one); empty when the page has no shelves.
    sections: Vec<Option<String>>,
    items: Vec<Item>,
    badges: Option<BadgeStyle>,
    state: State,
    more: More,
    grid: Grid,
    /// The host's focus is on the page: the ring and the bright caption show.
    active: bool,
    root: ContainerVisual,
    window: (f32, f32),
    scene: Option<Scene>,
    /// Picture files by the host's key: a path, or `None` when it could not get the picture.
    files: HashMap<String, Option<PathBuf>>,
    /// Decodes on their way, by card.
    requests: HashMap<u64, usize>,
    wanted: Vec<String>,
    told: Option<Told>,
    /// What the header and the error's Retry were last drawn with: the focused control, and Retry's focus.
    drawn_focus: Option<(Option<usize>, bool)>,
    /// The shelf last named.
    shelf_shown: Option<usize>,
    move_batch: Option<CompositionScopedBatch>,
    generation: u64,
    rebuilding: bool,
}

impl Drop for GridView {
    fn drop(&mut self) {
        if let Err(error) = self.clear() {
            log::write(&format!("closing the grid: {error}"));
        }
    }
}

impl GridView {
    /// `window`: its size in physical pixels. `fonts`: the folder of the packaged fonts. `events` runs on the UI
    /// thread, never inside a call to the view.
    pub fn new(
        compositor: &Compositor,
        root: &ContainerVisual,
        window: (f32, f32),
        fonts: &std::path::Path,
        ui: UiThread,
        title: String,
        events: Arc<dyn Fn(Event) + Send + Sync>,
    ) -> Result<Self> {
        let notify = ui.clone();
        let loader = Loader::new(move || {
            notify.post_idle(|| {
                with("pictures", GridView::show_pictures);
            });
        })
        .map_err(|error| {
            windows_core::Error::new(windows::Win32::Foundation::E_FAIL, error.to_string())
        })?;
        let columns = Layout::new(XBOX).poster.count;
        let mut view = Self {
            gfx: Graphics::new(compositor, fonts)?,
            motion: Motion::new(compositor)?,
            loader,
            ui,
            events,
            title,
            header: Header::default(),
            sections: Vec::new(),
            items: Vec::new(),
            badges: None,
            state: State::Loading,
            more: More::Idle,
            grid: Grid::new(columns, 0),
            active: true,
            root: root.clone(),
            window,
            scene: None,
            files: HashMap::new(),
            requests: HashMap::new(),
            wanted: Vec::new(),
            told: None,
            drawn_focus: None,
            shelf_shown: None,
            move_batch: None,
            generation: 0,
            rebuilding: false,
        };
        view.grid.set_body(Body::Nothing);
        view.build()?;
        Ok(view)
    }

    /// Handles a key: what it did.
    pub fn input(&mut self, action: Action) -> Result<Move> {
        let moved = self.grid.apply(action);
        match moved {
            Move::Moved => self.after_move(true)?,
            Move::Selected if self.grid.in_header() => self.send(Event::Control {
                index: self.grid.control(),
            }),
            Move::Selected if matches!(self.state, State::Error { .. }) => self.send(Event::Retry),
            Move::Selected if self.grid.on_footer() => self.send(Event::RetryMore),
            Move::Selected => self.activate()?,
            _ => {}
        }
        Ok(moved)
    }

    /// What can take focus under the header in the current state.
    fn body(&self) -> Body {
        match self.state {
            State::Content => Body::Cards,
            State::Error { .. } => Body::Button,
            State::Loading | State::Empty { .. } => Body::Nothing,
        }
    }

    fn activate(&mut self) -> Result<()> {
        let index = self.grid.focus();
        let Some(item) = self.items.get(index) else {
            return Ok(());
        };
        let id = item.id.clone();
        if let Some(scene) = &self.scene
            && let Some(card) = scene.cards.get(&index)
        {
            card.pulse(&self.motion, &scene.layout.poster, scene.scale)?;
        }
        self.send(Event::Activate { index, id });
        Ok(())
    }

    /// Replaces the items (`append`: adds a next page's). A replacement puts focus on the first card.
    /// Replaces the items (`append`: adds a next page's). A replacement puts focus on the first card. `sections`: the
    /// shelves' names, which the items' `section` index; empty for a page without shelves.
    pub fn set_items(
        &mut self,
        items: Vec<Item>,
        badges: Option<BadgeStyle>,
        sections: Vec<Option<String>>,
        append: bool,
    ) -> Result<()> {
        if badges != self.badges {
            self.badges = badges;
            self.drop_cards()?;
        }
        if append {
            self.items.extend(items);
            self.grid.grow(self.items.len());
        } else {
            self.items = items;
            self.grid.reset(self.items.len());
            self.told = None;
            self.shelf_shown = None;
            self.drop_cards()?;
        }
        if !append || !sections.is_empty() {
            self.sections = sections;
        }
        if !self.sections.is_empty() {
            let mut sizes = vec![0; self.sections.len()];
            for item in &self.items {
                if let Some(size) = sizes.get_mut(item.section) {
                    *size += 1;
                }
            }
            self.grid.set_sections(&sizes);
        }
        self.grid.set_body(self.body());
        self.grid.set_footer(self.more == More::Failed);
        self.refresh(false)
    }

    /// The count, caption and controls around the title. Focus on a control stays on the same place.
    pub fn set_header(&mut self, header: Header) -> Result<()> {
        if header == self.header {
            return Ok(());
        }
        self.grid.set_controls(header.controls.len());
        self.header = header;
        self.drawn_focus = None;
        self.show_title()?;
        self.refresh(false)
    }

    /// Puts focus on header control `index`, as a closed panel returns it to the pill that opened it.
    pub fn focus_control(&mut self, index: usize) -> Result<()> {
        if self.grid.focus_control(index) {
            self.after_move(false)?;
        }
        Ok(())
    }

    pub fn set_state(&mut self, state: State) -> Result<()> {
        if state == self.state {
            return Ok(());
        }
        self.state = state;
        self.told = None;
        self.grid.set_body(self.body());
        self.build()
    }

    pub fn set_more(&mut self, more: More) -> Result<()> {
        if more == self.more {
            return Ok(());
        }
        self.more = more;
        self.grid.set_footer(more == More::Failed);
        self.show_footer()?;
        self.refresh(false)
    }

    /// The host has the picture of `key` at `path`, or (`None`) could not get it.
    pub fn picture(&mut self, key: &str, path: Option<PathBuf>) -> Result<()> {
        if !self.wanted.iter().any(|wanted| wanted == key) {
            return Ok(());
        }
        self.files.insert(key.to_owned(), path);
        self.request_pictures();
        Ok(())
    }

    /// Puts focus on a card without a slide, as a return to the page does (RT-7).
    pub fn focus_item(&mut self, index: usize) -> Result<()> {
        if self.grid.focus_card(index) {
            self.after_move(false)?;
        }
        Ok(())
    }

    /// Shows or hides the ring and the bright caption, as the host's focus comes to the page or leaves it.
    pub fn set_active(&mut self, active: bool) -> Result<()> {
        if active == self.active {
            return Ok(());
        }
        self.active = active;
        self.move_to_targets(false)?;
        self.show_footer()?;
        self.sync_focus_visuals()
    }

    pub fn resize(&mut self, window: (f32, f32)) -> Result<()> {
        if window == self.window {
            return Ok(());
        }
        self.window = window;
        self.build()
    }

    /// Draws everything again on a new device.
    pub fn rebuild(&mut self) -> Result<()> {
        self.rebuilding = false;
        // Dropped first: its surfaces belong to the old device.
        self.clear()?;
        self.gfx.recreate_device()?;
        self.build()
    }

    /// After a suspension the device may be gone.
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

    pub fn place(&self) -> Where {
        let scene = self.scene.as_ref();
        let pitch = scene.map_or(0.0, |s| s.lines.pitch);
        Where {
            state: match self.state {
                State::Loading => "loading",
                State::Content => "content",
                State::Empty { .. } => "empty",
                State::Error { .. } => "error",
            }
            .to_owned(),
            focus: self.grid.focus(),
            on_footer: self.grid.on_footer(),
            control: self.grid.in_header().then(|| self.grid.control()),
            top_row: self.grid.top(),
            count: self.items.len(),
            offset: self.grid.offset(pitch),
            realised_cards: scene.map_or(0, |s| s.cards.len()),
            pictures_shown: scene
                .map_or(0, |s| s.cards.values().filter(|c| c.has_picture()).count()),
            pending: self.requests.len(),
            files: self.files.values().filter(|file| file.is_some()).count(),
            wanted: self.wanted.len(),
        }
    }

    fn recover(&mut self) {
        if !self.rebuilding && self.gfx.is_lost() {
            log::write("graphics device lost: rebuilding the grid");
            self.rebuilding = true;
            self.ui.post_idle(|| {
                with("rebuild", GridView::rebuild);
            });
        }
    }

    /// Sends `event` to the host once the current call has returned.
    fn send(&self, event: Event) {
        let events = self.events.clone();
        self.ui.post(move || events(event));
    }

    fn clear(&mut self) -> Result<()> {
        for id in std::mem::take(&mut self.requests).into_keys() {
            self.loader.cancel(id);
        }
        self.move_batch = None;
        self.generation += 1;
        self.root.Children()?.RemoveAll()?;
        self.scene = None;
        Ok(())
    }

    fn drop_cards(&mut self) -> Result<()> {
        for id in std::mem::take(&mut self.requests).into_keys() {
            self.loader.cancel(id);
        }
        if let Some(scene) = &mut self.scene {
            for card in std::mem::take(&mut scene.cards).into_values() {
                scene.scroll.Children()?.Remove(&card.visual)?;
            }
        }
        Ok(())
    }

    fn build(&mut self) -> Result<()> {
        self.clear()?;
        let layout = Layout::new(XBOX);
        let lines = GridLines::new(&layout);
        let scale = scale_for(self.window, &XBOX);
        let px = |epx: f32| (epx * scale).round();
        let compositor = self.gfx.compositor.clone();
        let (width, height) = self.window;
        // No backdrop: the host's page background (Bale's shell gradient) shows through, as under the XAML grid, and
        // the masks fade the cards themselves out.
        let root = self.root.Children()?;

        // §2.3 rule 4: the grid is drawn directly between the first row's art top and the bottom safe line; across
        // the L gap under the title and in the bottom margin a picture of the same visuals is drawn through the mask.
        let (top, bottom) = (px(lines.first_art), px(layout.safe_bottom));
        let clip = compositor.CreateContainerVisual()?;
        clip.SetSize(Vector2 {
            X: width,
            Y: height,
        })?;
        clip.SetClip(&compositor.CreateInsetClipWithInsets(0.0, top, 0.0, height - bottom)?)?;
        // The picture's source: no transform or clip of its own.
        let host = compositor.CreateContainerVisual()?;
        let scroll = compositor.CreateContainerVisual()?;
        host.Children()?.InsertAtTop(&scroll)?;
        clip.Children()?.InsertAtTop(&host)?;
        root.InsertAtTop(&clip)?;
        let mut edges = Vec::new();
        let header = px(lines.title_bottom);
        for (from, to, fade) in [(header, top, Fade::Down), (bottom, height, Fade::Up)] {
            let size = Vector2 {
                X: width,
                Y: to - from,
            };
            let edge = self
                .gfx
                .edge_fade(&host.cast()?, point(0.0, from), size, fade)?;
            root.InsertAtTop(&edge.visual)?;
            edges.push(edge);
        }
        let rings = Rings::new(&self.gfx, &scroll, &layout, scale, &layout.poster)?;
        let title = compositor.CreateContainerVisual()?;
        root.InsertAtTop(&title)?;
        let shelf = compositor.CreateContainerVisual()?;
        root.InsertAtTop(&shelf)?;
        let overlay = compositor.CreateContainerVisual()?;
        root.InsertAtTop(&overlay)?;
        self.scene = Some(Scene {
            layout,
            lines,
            scale,
            scroll,
            cards: BTreeMap::new(),
            rings,
            _edges: edges,
            title,
            _title: Vec::new(),
            shelf,
            _shelf: None,
            overlay,
            _overlay: Vec::new(),
            footer: None,
            sweep: None,
        });
        self.drawn_focus = None;
        self.shelf_shown = None;
        self.show_title()?;
        self.show_overlay()?;
        self.show_footer()?;
        self.refresh(false)
    }

    /// The title line (title, count, controls) and the caption over it; nothing while the page loads (its skeleton
    /// has the title's placeholder).
    fn show_title(&mut self) -> Result<()> {
        let focused = (self.active && self.grid.in_header()).then(|| self.grid.control());
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        let (layout, lines, scale) = (scene.layout, scene.lines, scene.scale);
        let px = |epx: f32| (epx * scale).round();
        let gfx = &self.gfx;
        let children = scene.title.Children()?;
        children.RemoveAll()?;
        scene._title.clear();
        if self.state == State::Loading {
            return Ok(());
        }
        let (left, right) = (px(layout.content_left), px(layout.content_right));
        let (top, line) = (px(lines.title_top), px(lines.title_line));
        // The controls first, from the right: the title gets what they leave.
        let gap = px(layout.gap_s);
        let mut x = right;
        let mut pills = Vec::new();
        for (index, control) in self.header.controls.iter().enumerate().rev() {
            let (pill, parts) =
                selector_pill(gfx, &layout, scale, control, focused == Some(index))?;
            let size = pill.Size()?;
            x -= size.X;
            pill.SetOffset(point(x, top + ((line - size.Y) / 2.0).round()))?;
            x -= gap;
            pills.push((pill, parts));
        }
        let room = (x - left - px(layout.gap_m)).max(0.0);
        let title = gfx.text(&Text {
            text: &self.title,
            font: Font::Semibold,
            size: lines.title_size * scale,
            line,
            color: color::PRIMARY,
            max_width: room,
            max_lines: 1,
            spacing: 0.0,
        })?;
        title.place(left, top)?;
        let title_ink = title.visual.Size()?.X - 2.0 * title.inset as f32;
        children.InsertAtTop(&title.visual)?;
        scene._title.push(title);
        if let Some(count) = &self.header.count {
            let after = left + title_ink + px(layout.gap_m);
            let count = gfx.text(&Text {
                text: count,
                font: Font::Regular,
                size: layout.body.size * scale,
                line: px(layout.body.line),
                color: color::QUATERNARY,
                max_width: (x - after).max(1.0),
                max_lines: 1,
                spacing: 0.0,
            })?;
            count.place(after, top + ((line - px(layout.body.line)) / 2.0).round())?;
            children.InsertAtTop(&count.visual)?;
            scene._title.push(count);
        }
        if let Some(caption) = &self.header.caption {
            let caption = gfx.text(&Text {
                text: caption,
                font: Font::Regular,
                size: layout.caption.size * scale,
                line: px(layout.caption.line),
                color: color::QUATERNARY,
                max_width: right - left,
                max_lines: 1,
                spacing: 0.0,
            })?;
            caption.place(left, top - gap - px(layout.caption.line))?;
            children.InsertAtTop(&caption.visual)?;
            scene._title.push(caption);
        }
        for (pill, parts) in pills {
            children.InsertAtTop(&pill)?;
            scene._title.extend(parts);
        }
        Ok(())
    }

    /// The focused card's shelf name, right-aligned in the controls slot in the eyebrow style; none outside the cards
    /// or on the unnamed shelf.
    fn show_shelf(&mut self, section: Option<usize>) -> Result<()> {
        if self.shelf_shown == section && section.is_some() {
            return Ok(());
        }
        self.shelf_shown = section;
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        scene.shelf.Children()?.RemoveAll()?;
        scene._shelf = None;
        let Some(name) = section
            .and_then(|s| self.sections.get(s))
            .and_then(Option::as_ref)
        else {
            return Ok(());
        };
        let (layout, lines, scale) = (scene.layout, scene.lines, scene.scale);
        let px = |epx: f32| (epx * scale).round();
        let content = layout.content_right - layout.content_left;
        let widest = (content * SHELF_SHARE / layout.platform.step).floor() * layout.platform.step;
        let size = layout.caption.size * scale;
        let upper = name.to_uppercase();
        let label = self.gfx.text(&Text {
            text: &upper,
            font: Font::Regular,
            size,
            line: px(layout.caption.line),
            color: color::QUATERNARY,
            max_width: px(widest),
            max_lines: 1,
            spacing: EYEBROW_SPACING * size,
        })?;
        let ink = label.visual.Size()?.X - 2.0 * label.inset as f32;
        label.place(
            px(layout.content_right) - ink,
            px(lines.title_top) + ((px(lines.title_line) - px(layout.caption.line)) / 2.0).round(),
        )?;
        scene.shelf.Children()?.InsertAtTop(&label.visual)?;
        scene._shelf = Some(label);
        Ok(())
    }

    /// Draws the pills and the error's Retry again when what has focus among them changed.
    fn sync_focus_visuals(&mut self) -> Result<()> {
        let control = (self.active && self.grid.in_header()).then(|| self.grid.control());
        let retry = self.active && !self.grid.in_header();
        let now = (control, retry);
        if self.drawn_focus == Some(now) {
            return Ok(());
        }
        let before = self.drawn_focus.replace(now);
        if before.map(|(c, _)| c) != Some(control) {
            self.show_title()?;
        }
        if matches!(self.state, State::Error { .. }) && before.map(|(_, r)| r) != Some(retry) {
            self.show_overlay()?;
        }
        Ok(())
    }

    /// The skeleton, or the empty or error message.
    fn show_overlay(&mut self) -> Result<()> {
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        let (layout, lines, scale) = (scene.layout, scene.lines, scene.scale);
        let px = |epx: f32| (epx * scale).round();
        let (width, height) = self.window;
        let gfx = &self.gfx;
        let children = scene.overlay.Children()?;
        children.RemoveAll()?;
        scene._overlay.clear();
        scene.sweep = None;
        match &self.state {
            State::Content => {}
            State::Loading => {
                // The title line and the first screen of cards, in their final shapes and places.
                let sweep = Sweep::new(gfx, width)?;
                let line = layout.body.size.min(lines.title_line);
                let title_y = lines.title_top + (lines.title_line - line) / 2.0;
                let unit = layout.platform.height / 270.0;
                let mut shapes =
                    vec![(layout.content_left, title_y, 60.0 * unit, line, line / 2.0)];
                let slots = layout.poster;
                let mut y = lines.first_art;
                while y < layout.safe_bottom {
                    for column in 0..slots.count {
                        let x = slots.left + column as f32 * slots.pitch;
                        shapes.push((x, y, slots.width, slots.height, slots.radius));
                    }
                    y += lines.pitch;
                }
                for (x, y, w, h, radius) in shapes {
                    let tile = sweep.tile(gfx, (px(x), px(y)), (px(w), px(h)), px(radius))?;
                    children.InsertAtTop(&tile)?;
                }
                scene.sweep = Some(sweep.clock);
            }
            State::Empty { heading, hint } => {
                let heading = message_line(gfx, &layout, scale, heading, true)?;
                let hint = message_line(gfx, &layout, scale, hint, false)?;
                // The text block centred on the screen (B.2 item 4).
                let block = px(layout.heading.line + layout.gap_s + layout.caption.line);
                let y = ((height - block) / 2.0).round();
                centre(&heading, width, y)?;
                centre(&hint, width, y + px(layout.heading.line + layout.gap_s))?;
                for drawn in [heading, hint] {
                    children.InsertAtTop(&drawn.visual)?;
                    scene._overlay.push(drawn);
                }
            }
            State::Error { message } => {
                let heading = message_line(gfx, &layout, scale, message, true)?;
                let y = ((height - px(layout.heading.line)) / 2.0).round();
                centre(&heading, width, y)?;
                children.InsertAtTop(&heading.visual)?;
                scene._overlay.push(heading);
                let focused = self.active && !self.grid.in_header();
                let (pill, label) = pill(gfx, &layout, scale, "Retry", focused)?;
                let pill_width = pill.Size()?.X;
                pill.SetOffset(point(
                    ((width - pill_width) / 2.0).round(),
                    y + px(layout.heading.line + layout.gap_m),
                ))?;
                children.InsertAtTop(&pill)?;
                scene._overlay.push(label);
            }
        }
        Ok(())
    }

    /// "Couldn't load more" and Retry under the last row, while the next page has failed.
    fn show_footer(&mut self) -> Result<()> {
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        if let Some((visual, _)) = scene.footer.take() {
            scene.scroll.Children()?.Remove(&visual)?;
        }
        if self.more != More::Failed || self.state != State::Content {
            return Ok(());
        }
        let (layout, lines, scale) = (scene.layout, scene.lines, scene.scale);
        let px = |epx: f32| (epx * scale).round();
        let width = self.window.0;
        let footer = self.gfx.compositor.CreateContainerVisual()?;
        let y = px(lines.first_art + self.grid.rows() as f32 * lines.pitch);
        let message = self.gfx.text(&Text {
            text: "Couldn't load more",
            font: Font::Regular,
            size: layout.body.size * scale,
            line: px(layout.body.line),
            color: color::SECONDARY,
            max_width: px(layout.content_right - layout.content_left),
            max_lines: 1,
            spacing: 0.0,
        })?;
        centre(&message, width, y)?;
        footer.Children()?.InsertAtTop(&message.visual)?;
        let focused = self.active && self.grid.on_footer();
        let (pill, label) = pill(&self.gfx, &layout, scale, "Retry", focused)?;
        let pill_width = pill.Size()?.X;
        pill.SetOffset(point(
            ((width - pill_width) / 2.0).round(),
            y + px(layout.body.line + layout.gap_s),
        ))?;
        footer.Children()?.InsertAtTop(&pill)?;
        scene.scroll.Children()?.InsertAtTop(&footer)?;
        scene.footer = Some((footer, vec![message, label]));
        Ok(())
    }

    /// After the items or the next page's state changed: cards, scroll, pictures and the host's events.
    fn refresh(&mut self, animate: bool) -> Result<()> {
        self.realise()?;
        self.move_to_targets(animate)?;
        self.sync_focus_visuals()?;
        if !animate {
            self.trim_cards()?;
        }
        self.tell_host();
        Ok(())
    }

    fn after_move(&mut self, animate: bool) -> Result<()> {
        if self.more == More::Failed {
            self.show_footer()?;
        }
        self.refresh(animate)
    }

    /// The events a change of focus, items or state gives the host: focus, the pictures wanted, the next page.
    fn tell_host(&mut self) {
        let content = self.state == State::Content && !self.items.is_empty();
        let wanted: Vec<String> = if content {
            let focus_row = self.grid.row();
            let columns = self.grid.columns();
            let mut cards: Vec<usize> = self.grid.wanted(PREFETCH_ROWS).collect();
            cards.sort_by_key(|&i| (self.grid.slot(i) / columns).abs_diff(focus_row));
            let mut seen = BTreeSet::new();
            cards
                .into_iter()
                .filter_map(|i| self.items[i].picture.clone())
                .filter(|key| seen.insert(key.clone()))
                .collect()
        } else {
            Vec::new()
        };
        if wanted != self.wanted {
            self.files.retain(|key, _| wanted.contains(key));
            self.wanted = wanted.clone();
            self.send(Event::WantPictures(wanted));
        }
        if self.grid.in_header() {
            let index = self.grid.control();
            let told = Told::Control(index);
            if self.told != Some(told) {
                self.told = Some(told);
                if let Some(control) = self.header.controls.get(index) {
                    self.send(Event::ControlFocus {
                        index,
                        name: control.name.clone(),
                    });
                }
            }
            return;
        }
        let focus = match &self.state {
            State::Content if self.grid.on_footer() => Some((None, "Retry".to_owned())),
            State::Content => self
                .items
                .get(self.grid.focus())
                .map(|item| (Some(self.grid.focus()), item.name.clone())),
            State::Error { .. } => Some((None, "Retry".to_owned())),
            _ => None,
        };
        if let Some((index, name)) = focus {
            let told = Told::Body(index, self.grid.on_footer());
            if self.told != Some(told) {
                self.told = Some(told);
                let last_visible = self.grid.last_visible();
                self.send(Event::Focus {
                    index,
                    last_visible,
                    name,
                });
                if content && self.more == More::Idle && self.grid.near_end(PAGING_ROWS) {
                    self.send(Event::NearEnd {
                        index: self.grid.focus(),
                        last_visible,
                    });
                }
            }
        } else {
            self.told = None;
        }
    }

    /// Scroll, ring and captions to where the model is.
    fn move_to_targets(&mut self, animate: bool) -> Result<()> {
        self.generation += 1;
        let generation = self.generation;
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        let (grid, motion, gfx) = (&self.grid, &self.motion, &self.gfx);
        let (layout, lines, scale) = (scene.layout, scene.lines, scene.scale);
        let px = |epx: f32| (epx * scale).round();
        let y = -px(grid.offset(lines.pitch));
        let content = self.state == State::Content;
        let focused =
            (self.active && content && !grid.on_footer() && !grid.in_header() && grid.count() > 0)
                .then(|| grid.focus());
        let slots = layout.poster;
        // Shelves: the focused card's stands out, the others are dimmed; outside the cards nothing is.
        let items = &self.items;
        let shelf = focused
            .filter(|_| !self.sections.is_empty())
            .and_then(|index| items.get(index))
            .map(|item| item.section);
        let at = focused.map(|index| {
            let slot = grid.slot(index);
            let (row, column) = (slot / grid.columns(), slot % grid.columns());
            (
                px(slots.left + column as f32 * slots.pitch),
                px(lines.first_art + row as f32 * lines.pitch),
            )
        });
        let mut start = || -> Result<()> {
            if animate {
                motion.slide_y(&scene.scroll.cast::<Visual>()?, y, timing::SCROLL)?;
            } else {
                scene.scroll.SetOffset(point(0.0, y))?;
            }
            scene.rings.show(motion, at)?;
            for (&index, card) in &scene.cards {
                card.set_focused(gfx, motion, Some(index) == focused)?;
                let dim = shelf.is_some_and(|shelf| items[index].section != shelf);
                card.visual
                    .SetOpacity(if dim { SECTION_DIM } else { 1.0 })?;
            }
            Ok(())
        };
        if !animate {
            start()?;
            return self.show_shelf(shelf);
        }
        self.move_batch = Some(motion.batch(start, move || {
            with("trim", |view| {
                if view.generation == generation {
                    view.trim_cards()?;
                }
                Ok(())
            });
        })?);
        self.show_shelf(shelf)
    }

    /// Adds the cards of the rows the target shows or may show next. The card focus goes to exists before anything
    /// moves; those left behind stay until the slide has ended.
    fn realise(&mut self) -> Result<()> {
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        if self.state != State::Content {
            return Ok(());
        }
        let (layout, lines, scale) = (scene.layout, scene.lines, scene.scale);
        let px = |epx: f32| (epx * scale).round();
        let slots = layout.poster;
        let columns = self.grid.columns();
        for index in self.grid.cards(self.grid.realised_rows()) {
            if scene.cards.contains_key(&index) {
                continue;
            }
            let item = &self.items[index];
            let card = CardView::new(
                &self.gfx,
                &layout,
                scale,
                &slots,
                &Face {
                    keyline: true,
                    ..item.face.clone()
                },
                self.badges.as_ref(),
            )?;
            let slot = self.grid.slot(index);
            let (row, column) = (slot / columns, slot % columns);
            card.visual.SetOffset(point(
                px(slots.left + column as f32 * slots.pitch),
                px(lines.first_art + row as f32 * lines.pitch),
            ))?;
            scene.scroll.Children()?.InsertAtTop(&card.visual)?;
            scene.cards.insert(index, card);
        }
        scene.rings.raise(&scene.scroll)?;
        self.request_pictures();
        Ok(())
    }

    /// Asks for the decode of every realised card whose file is here.
    fn request_pictures(&mut self) {
        let Some(scene) = &mut self.scene else {
            return;
        };
        let (layout, scale) = (scene.layout, scene.scale);
        let px = |epx: f32| (epx * scale).round();
        let size = (
            px(layout.poster.width) as u32,
            px(layout.poster.height) as u32,
        );
        let (focus_row, on_screen) = (self.grid.row(), self.grid.cards(self.grid.on_screen_rows()));
        for (&index, card) in &mut scene.cards {
            if card.has_picture() || card.request.is_some() {
                continue;
            }
            let path = self.items[index]
                .picture
                .as_ref()
                .and_then(|key| self.files.get(key))
                .and_then(Option::as_ref);
            if let Some(path) = path {
                let distance =
                    (self.grid.slot(index) / self.grid.columns()).abs_diff(focus_row) as u32;
                let priority = 2 * distance + u32::from(!on_screen.contains(&index)) + 1;
                let id = self.loader.request(path, size, false, priority);
                self.requests.insert(id, index);
                card.request = Some(id);
            }
        }
    }

    /// Drops the cards that are no longer near the target.
    fn trim_cards(&mut self) -> Result<()> {
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        let keep = self.grid.cards(self.grid.realised_rows());
        let gone: Vec<_> = scene
            .cards
            .keys()
            .copied()
            .filter(|index| !keep.contains(index) || self.state != State::Content)
            .collect();
        for index in gone {
            if let Some(card) = scene.cards.remove(&index) {
                scene.scroll.Children()?.Remove(&card.visual)?;
                if let Some(id) = card.request {
                    self.loader.cancel(id);
                    self.requests.remove(&id);
                }
            }
        }
        Ok(())
    }

    /// Uploads decoded pictures, a few milliseconds at a time.
    fn show_pictures(&mut self) -> Result<()> {
        let budget = UploadBudget::start();
        while let Some((id, picture)) = self.loader.take_finished() {
            let Some(index) = self.requests.remove(&id) else {
                continue;
            };
            let pixels = match picture {
                Ok(pixels) => pixels,
                Err(error) => {
                    log::write(&format!("picture of card {index}: {error}"));
                    continue;
                }
            };
            let card = self
                .scene
                .as_mut()
                .and_then(|scene| scene.cards.get_mut(&index))
                .filter(|card| card.request == Some(id));
            if let Some(card) = card {
                card.request = None;
                card.show_picture(&self.motion, self.gfx.picture(&pixels)?)?;
            }
            if budget.spent() {
                self.ui.post_idle(|| {
                    with("pictures", GridView::show_pictures);
                });
                break;
            }
        }
        Ok(())
    }
}

/// A heading (semibold, primary) or hint (caption, quaternary) line of a centred message.
fn message_line(
    gfx: &Graphics,
    layout: &Layout,
    scale: f32,
    text: &str,
    heading: bool,
) -> Result<Drawn> {
    let px = |epx: f32| (epx * scale).round();
    let (size, font, ink) = if heading {
        (layout.heading, Font::Semibold, color::PRIMARY)
    } else {
        (layout.caption, Font::Regular, color::QUATERNARY)
    };
    gfx.text(&Text {
        text,
        font,
        size: size.size * scale,
        line: px(size.line),
        color: ink,
        max_width: px(layout.content_right - layout.content_left),
        max_lines: 1,
        spacing: 0.0,
    })
}

/// Places `drawn` centred across a `width` pixels wide window, its top at `y`.
fn centre(drawn: &Drawn, width: f32, y: f32) -> Result<()> {
    let ink = drawn.visual.Size()?.X - 2.0 * drawn.inset as f32;
    drawn.place(((width - ink) / 2.0).round(), y)
}

/// A text pill (ui-components B.4 Pills): white with dark ink when focused, white 10 % with a 60 % label at rest.
fn pill(
    gfx: &Graphics,
    layout: &Layout,
    scale: f32,
    label: &str,
    focused: bool,
) -> Result<(ContainerVisual, Drawn)> {
    let px = |epx: f32| (epx * scale).round();
    let unit = layout.platform.height / 270.0;
    let height = px(14.0 * unit);
    let ink = if focused {
        PILL_INK
    } else {
        color::with_alpha(color::PRIMARY, PILL_LABEL_REST)
    };
    let text = gfx.text(&Text {
        text: label,
        font: Font::Regular,
        size: layout.body.size * scale,
        line: height,
        color: ink,
        max_width: px(layout.content_right - layout.content_left),
        max_lines: 1,
        spacing: 0.0,
    })?;
    let ink_width = text.visual.Size()?.X - 2.0 * text.inset as f32;
    let width = ink_width + 2.0 * px(layout.gap_m);
    let fill = if focused {
        color::PRIMARY
    } else {
        color::with_alpha(color::PRIMARY, PILL_REST)
    };
    let visual = gfx.compositor.CreateContainerVisual()?;
    visual.SetSize(Vector2 {
        X: width,
        Y: height,
    })?;
    let shape = gfx.fill(fill, width, height)?;
    shape.SetClip(&gfx.rounded_clip(width, height, height / 2.0)?)?;
    visual.Children()?.InsertAtTop(&shape)?;
    text.place(px(layout.gap_m), 0.0)?;
    visual.Children()?.InsertAtTop(&text.visual)?;
    Ok((visual, text))
}

/// What focus the host was last told about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Told {
    /// A card (or `None`: a Retry), and whether it is the footer's.
    Body(Option<usize>, bool),
    Control(usize),
}

/// A header control as a B.4 selector pill (the XAML `LayoutV2Pill`): white 10 % (20 % when active) at pill height,
/// glyph, label, a quieter detail and a count badge inside M padding, S apart; focus draws the cursor line inside it.
/// The label is bright when the pill is active or focused, white 60 % otherwise.
fn selector_pill(
    gfx: &Graphics,
    layout: &Layout,
    scale: f32,
    control: &Control,
    focused: bool,
) -> Result<(ContainerVisual, Vec<Drawn>)> {
    let px = |epx: f32| (epx * scale).round();
    let unit = layout.platform.height / 270.0;
    let snap = |x: f32| (x / layout.platform.step + 0.001).floor() * layout.platform.step;
    let height = px(snap(14.0 * unit));
    let radius = px(snap(7.0 * unit));
    let bright = control.active || focused;
    let ink = if bright {
        color::PRIMARY
    } else {
        color::with_alpha(color::PRIMARY, PILL_LABEL_REST)
    };
    let (gap, pad) = (px(layout.gap_s), px(layout.gap_m));
    let mut parts = Vec::new();
    let mut placed: Vec<(Visual, f32, f32)> = Vec::new();
    let mut x = pad;
    let text = |label: &str, font: Font, color: u32, x: &mut f32| -> Result<Drawn> {
        let drawn = gfx.text(&Text {
            text: label,
            font,
            size: layout.body.size * scale,
            line: height,
            color,
            max_width: px(layout.content_right - layout.content_left),
            max_lines: 1,
            spacing: 0.0,
        })?;
        drawn.place(*x, 0.0)?;
        *x += drawn.visual.Size()?.X - 2.0 * drawn.inset as f32;
        Ok(drawn)
    };
    if let Some(glyph) = control.glyph {
        let side = px(layout.body.size);
        let drawn = gfx.glyph(glyph, side, color::PRIMARY)?;
        placed.push((drawn.visual.cast()?, x, ((height - side) / 2.0).round()));
        x += side + gap;
        parts.push(drawn);
    }
    parts.push(text(&control.label, Font::Regular, ink, &mut x)?);
    if let Some(detail) = &control.detail {
        x += gap;
        parts.push(text(detail, Font::Regular, ink, &mut x)?);
    }
    let mut badge_box = None;
    if let Some(badge) = &control.badge {
        x += gap;
        let (badge_height, badge_pad) = (px(snap(9.0 * unit)), px(snap(3.0 * unit)));
        let start = x;
        x += badge_pad;
        let label = text(badge, Font::Bold, color::PRIMARY, &mut x)?;
        x += badge_pad;
        badge_box = Some((start, x - start, badge_height));
        parts.push(label);
    }
    let width = x + pad;
    let visual = gfx.compositor.CreateContainerVisual()?;
    visual.SetSize(Vector2 {
        X: width,
        Y: height,
    })?;
    let children = visual.Children()?;
    let fill = gfx.fill(
        color::with_alpha(
            color::PRIMARY,
            if control.active {
                PILL_SELECTED
            } else {
                PILL_REST
            },
        ),
        width,
        height,
    )?;
    fill.SetClip(&gfx.rounded_clip(width, height, radius)?)?;
    children.InsertAtTop(&fill)?;
    if let Some((left, wide, tall)) = badge_box {
        let badge = gfx.fill(PILL_BADGE, wide, tall)?;
        badge.SetClip(&gfx.rounded_clip(wide, tall, tall / 2.0)?)?;
        badge.SetOffset(point(left, ((height - tall) / 2.0).round()))?;
        children.InsertAtTop(&badge)?;
    }
    for (part, x, y) in placed {
        part.SetOffset(point(x, y))?;
        children.InsertAtTop(&part)?;
    }
    for part in &parts {
        if part.visual.Parent().is_err() {
            children.InsertAtTop(&part.visual)?;
        }
    }
    if focused {
        children.InsertAtTop(&gfx.outline_in(
            color::PRIMARY,
            width,
            height,
            radius,
            px(layout.focus_line),
        )?)?;
    }
    Ok((visual, parts))
}

/// The skeleton's one light, aligned to the screen and seen through every placeholder (ui-components Loading).
struct Sweep {
    clock: windows::UI::Composition::CompositionPropertySet,
    brush: windows::UI::Composition::CompositionLinearGradientBrush,
    width: f32,
}

impl Sweep {
    fn new(gfx: &Graphics, window: f32) -> Result<Self> {
        let compositor = &gfx.compositor;
        let clock = compositor.CreatePropertySet()?;
        let width = (window / 2.0).round();
        clock.InsertScalar(h!("Left"), 0.0)?;
        let animated = UISettings::new()
            .and_then(|settings| settings.AnimationsEnabled())
            .unwrap_or(true);
        clock.InsertScalar(h!("Enabled"), if animated { 1.0 } else { 0.0 })?;
        if animated {
            let sweep = compositor.CreateScalarKeyFrameAnimation()?;
            let linear = compositor.CreateLinearEasingFunction()?;
            sweep.InsertKeyFrameWithEasingFunction(0.0, window, &linear)?;
            sweep.InsertKeyFrameWithEasingFunction(1.0, -width, &linear)?;
            sweep.SetDuration(Duration::from_millis(SWEEP_MS).into())?;
            sweep.SetIterationBehavior(
                windows::UI::Composition::AnimationIterationBehavior::Forever,
            )?;
            clock.StartAnimation(h!("Left"), &sweep)?;
        }
        let brush = compositor.CreateLinearGradientBrush()?;
        brush.SetStartPoint(Vector2 { X: 0.0, Y: 0.0 })?;
        brush.SetEndPoint(Vector2 { X: 1.0, Y: 0.0 })?;
        let clear = color::with_alpha(color::PRIMARY, 0.0);
        for (offset, colour) in [
            (0.0, clear),
            (0.5, color::with_alpha(color::PRIMARY, SWEEP_ALPHA)),
            (1.0, clear),
        ] {
            let stop = compositor
                .CreateColorGradientStopWithOffsetAndColor(offset, super::gfx::argb(colour))?;
            brush.ColorStops()?.Append(&stop)?;
        }
        Ok(Self {
            clock,
            brush,
            width,
        })
    }

    /// One placeholder: the card rest fill at its corners, with the light passing through it.
    fn tile(
        &self,
        gfx: &Graphics,
        (x, y): (f32, f32),
        (width, height): (f32, f32),
        radius: f32,
    ) -> Result<ContainerVisual> {
        let compositor = &gfx.compositor;
        let tile = compositor.CreateContainerVisual()?;
        tile.SetOffset(point(x, y))?;
        tile.SetSize(Vector2 {
            X: width,
            Y: height,
        })?;
        tile.SetClip(&gfx.rounded_clip(width, height, radius)?)?;
        tile.Children()?
            .InsertAtTop(&gfx.fill(color::PANEL, width, height)?)?;
        let light = compositor.CreateSpriteVisual()?;
        light.SetBrush(&self.brush)?;
        light.SetSize(Vector2 {
            X: self.width,
            Y: height,
        })?;
        let offset = compositor
            .CreateExpressionAnimationWithExpression(h!("Vector3(clock.Left - tileLeft, 0, 0)"))?;
        offset.SetReferenceParameter(h!("clock"), &self.clock)?;
        offset.SetScalarParameter(h!("tileLeft"), x)?;
        light.StartAnimation(h!("Offset"), &offset)?;
        let opacity = compositor.CreateExpressionAnimationWithExpression(h!("clock.Enabled"))?;
        opacity.SetReferenceParameter(h!("clock"), &self.clock)?;
        light.StartAnimation(h!("Opacity"), &opacity)?;
        tile.Children()?.InsertAtTop(&light)?;
        Ok(tile)
    }
}
