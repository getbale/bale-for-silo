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
use super::people::PeopleRow;
use super::pictures::{Fit, Loader, UploadBudget};
use super::request_rail::RequestRail;
use super::system::{GpuMemory, Memory, UiThread};
use super::text::{Font, Text};
use crate::card::BadgeStyle;
use crate::card_press::TimedCards;
use crate::grid::{Body, Grid, GridLines, LETTERS, Move, message_band, search_line_top};
pub use crate::grid_content::{
    Clear, Control, Event, Header, Item, Letters, More, Person, PersonItem, SearchField, State,
};
use crate::input::Action;
use crate::layout::{Layout, XBOX, color, scale_for, timing};
use crate::log;
use crate::trueline::{Item as Part, Rect, Screen, push_card};

super::slot::page_slot!(GridView);

/// Rows of pictures asked for beyond the rows that hold visuals, each way.
const PREFETCH_ROWS: usize = 1;
/// Rows left under focus when the next page is wanted.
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
/// Search's Clear button (TvSearchScreen.kt): black 48 % with a white 18 % hairline; with focus nearly white, a black 78 %
/// line of three, and 8 % larger.
const CLEAR_REST: u32 = 0x7A00_0000;
const CLEAR_REST_EDGE: u32 = 0x2EFF_FFFF;
const CLEAR_REST_INK: u32 = 0xDBFF_FFFF;
const CLEAR_FOCUSED: u32 = 0xFFED_EDED;
const CLEAR_FOCUSED_EDGE: u32 = 0xC700_0000;
const CLEAR_FOCUSED_INK: u32 = 0xFF00_0000;
const CLEAR_LIFT: f32 = 1.08;
/// Its icon, Material's "close", in epx.
const CLEAR_ICON: f32 = 24.0;
const CLOSE: &str = "M19,6.41 L17.59,5 L12,10.59 L6.41,5 L5,6.41 L10.59,12 L5,17.59 L6.41,19 L12,13.41 L17.59,19 L19,17.59 L13.41,12 Z";
/// A Filter pill's count badge: black 25 %.
const PILL_BADGE: u32 = 0x4000_0000;
/// The other shelves while focus is on a card (ui-tokens `grid section dim`).
const SECTION_DIM: f32 = 0.35;
/// The eyebrow style's letter spacing, in ems (ui-tokens).
const EYEBROW_SPACING: f32 = 0.26;
/// The shelf name's widest, as a share of the content width (ui-pages.md B.2 item 2).
const SHELF_SHARE: f32 = 0.4;
/// The A–Z column's scrim at its darkest (ui-pages.md B.2 item 3).
const LETTERS_SCRIM: u32 = 0xD900_0000;
/// The A–Z column's fade in and out, in ms.
const LETTERS_FADE: u64 = 150;
/// The A–Z entries' size easing as the highlight moves, in ms.
const LETTERS_EASE: u64 = 100;
/// The A–Z entries' names: All, #, A–Z.
const LETTER_NAMES: [&str; LETTERS] = [
    "All", "#", "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P",
    "Q", "R", "S", "T", "U", "V", "W", "X", "Y", "Z",
];

/// A title-line part for Trueline: kind, name, box in pixels, the screen edge it keeps to.
type TitleMark = (&'static str, String, [f32; 4], Option<&'static str>);

/// The photo's request in the decode queue, among the cards' indices.
const PHOTO: usize = usize::MAX;
/// The People rail's requests: person `i` is `PEOPLE + i`.
const PEOPLE: usize = usize::MAX / 2;
/// The requests of the rail of titles to request: title `i` is `TO_REQUEST + i`.
const TO_REQUEST: usize = usize::MAX / 4;
/// The bio highlight's corner (as Detail's synopsis).
const BIO_GLOW_RADIUS: f32 = 18.0;

/// Where focus and the scroll target are, and what is held.
#[derive(Clone, Debug)]
pub struct Where {
    pub state: String,
    pub focus: usize,
    pub on_footer: bool,
    /// The header control with focus, if focus is there.
    pub control: Option<usize>,
    /// The person of Search's People rail with focus, if focus is there.
    pub person: Option<usize>,
    /// The title of Search's rail of titles to request with focus, if focus is there.
    pub request: Option<usize>,
    pub alphabet: Option<(usize, &'static str)>,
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
    /// The title line's parent: on a person's page it holds the info box too and moves with the cards.
    lead: ContainerVisual,
    /// A person's round photo, over the slot `title` draws.
    portrait: ContainerVisual,
    _portrait: Option<Drawn>,
    /// The focused card's shelf, named in the controls slot.
    shelf: ContainerVisual,
    _shelf: Option<Drawn>,
    /// The A–Z column and its scrim, over the cards and under the title line.
    letters: ContainerVisual,
    /// The open column's chip and entries, kept while it is open so that sizes ease between highlights.
    column: Option<Column>,
    /// The skeleton, or the empty or error message, over the page.
    overlay: ContainerVisual,
    _overlay: Vec<Drawn>,
    footer: Option<(ContainerVisual, Vec<Drawn>)>,
    /// The title line's parts for Trueline: kind, name, box in pixels, the screen edge it keeps to.
    title_marks: Vec<TitleMark>,
    /// The skeleton's light: its position, shared by every placeholder.
    sweep: Option<windows::UI::Composition::CompositionPropertySet>,
    /// Search's People rail, in the leading row.
    people: Option<PeopleRow>,
    /// Search's rail of titles to request, under the last row while that is near.
    to_request: Option<RequestRail>,
}

pub struct GridView {
    gfx: Graphics,
    motion: Motion,
    loader: Loader,
    ui: UiThread,
    events: Arc<dyn Fn(Event) + Send + Sync>,
    title: String,
    header: Header,
    /// A person's page, once the host said so.
    person: Option<Person>,
    /// Search's People rail.
    people: Vec<PersonItem>,
    /// Search's rail of titles to request.
    to_request: Vec<Item>,
    photo_request: Option<u64>,
    /// Shelf names by section (`None`: the unnamed one); empty when the page has no shelves.
    sections: Vec<Option<String>>,
    items: Vec<Item>,
    badges: Option<BadgeStyle>,
    state: State,
    /// The button under an empty page's message, or under an error's Retry (Clear filters).
    action: Option<String>,
    more: More,
    grid: Grid,
    timed_cards: TimedCards,
    /// The host's focus is on the page: the ring and the bright caption show.
    active: bool,
    root: ContainerVisual,
    window: (f32, f32),
    scene: Option<Scene>,
    /// Picture files by the host's key: a path, or `None` when it could not get the picture.
    files: HashMap<String, Option<PathBuf>>,
    disk_hits: BTreeSet<String>,
    /// Decodes on their way, by card.
    requests: HashMap<u64, usize>,
    wanted: Vec<String>,
    told: Option<Told>,
    /// What the header and the message's buttons were last drawn with: the focused control and button.
    drawn_focus: Option<(Option<usize>, Option<usize>, bool)>,
    /// The A–Z highlight last drawn (`Some(None)`: drawn closed).
    letters_drawn: Option<Option<usize>>,
    /// The shelf last named.
    shelf_shown: Option<usize>,
    move_batch: Option<CompositionScopedBatch>,
    generation: u64,
    rebuilding: bool,
}

// The host owns the root through the outgoing fade. Drop the loader and scene normally,
// leaving the compositor's references intact until the host detaches the root.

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
            person: None,
            people: Vec::new(),
            to_request: Vec::new(),
            photo_request: None,
            sections: Vec::new(),
            items: Vec::new(),
            badges: None,
            state: State::Loading,
            action: None,
            more: More::Idle,
            grid: Grid::new(columns, 0),
            timed_cards: TimedCards::default(),
            active: true,
            root: root.clone(),
            window,
            scene: None,
            files: HashMap::new(),
            disk_hits: BTreeSet::new(),
            requests: HashMap::new(),
            wanted: Vec::new(),
            told: None,
            drawn_focus: None,
            letters_drawn: None,
            shelf_shown: None,
            move_batch: None,
            generation: 0,
            rebuilding: false,
        };
        view.grid.set_body(Body::Nothing);
        view.build()?;
        Ok(view)
    }

    /// From now on Select and Menu on a card are told as they are pressed ([`Event::Press`]), and open nothing.
    pub fn time_cards(&mut self) {
        self.timed_cards.start();
    }

    /// Gives a key to the cards' own timing before the page has it. True: nothing else is to be done with it.
    pub fn card_key(&mut self, key: i32, is_down: bool, is_repeat: bool) -> bool {
        let is_on_card = self.grid.focused_card().is_some();
        let (is_taken, press) = self.timed_cards.key(key, is_down, is_repeat, is_on_card);
        if let Some(press) = press {
            self.send(Event::Press(press));
        }
        is_taken
    }

    /// Handles a key: what it did.
    pub fn input(&mut self, action: Action) -> Result<Move> {
        let moved = self.grid.apply(action);
        match moved {
            Move::Moved => self.after_move(true)?,
            Move::Selected if self.grid.on_above() => self.send(Event::Above),
            Move::Selected if self.grid.on_people() => self.send(Event::Person {
                index: self.grid.people().focus(),
            }),
            Move::Selected if self.grid.on_requests() => self.activate_request()?,
            Move::Selected if self.grid.in_header() => self.send(Event::Control {
                index: self.grid.control(),
            }),
            Move::Selected
                if matches!(self.state, State::Error { .. }) && self.grid.button() == 0 =>
            {
                self.send(Event::Retry)
            }
            Move::Selected if matches!(self.state, State::Error { .. } | State::Empty { .. }) => {
                self.send(Event::Action)
            }
            Move::Letter { entry, from_card } => {
                self.send(Event::Letter { entry, from_card });
                self.after_move(false)?;
            }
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
            State::Error { .. } => Body::Buttons(1 + usize::from(self.action.is_some())),
            State::Empty { .. } => Body::Buttons(usize::from(self.action.is_some())),
            State::Loading => Body::Nothing,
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
        log::write(&format!("grid selected {index}"));
        self.send(Event::Activate { index, id });
        Ok(())
    }

    fn activate_request(&mut self) -> Result<()> {
        let index = self.grid.requests().focus();
        let Some(item) = self.to_request.get(index) else {
            return Ok(());
        };
        let id = item.id.clone();
        if let Some(scene) = &self.scene
            && let Some(rail) = &scene.to_request
            && let Some(card) = rail.row.cards.get(&index)
        {
            card.pulse(&self.motion, &scene.layout.poster, scene.scale)?;
        }
        log::write(&format!("grid request selected {index}"));
        self.send(Event::Request { index, id });
        Ok(())
    }

    /// Replaces the items (or appends a next page), restoring focus before realising cards. `sections`: the
    /// shelves' names, which the items' `section` index; empty for a page without shelves.
    pub fn set_items(
        &mut self,
        items: Vec<Item>,
        badges: Option<BadgeStyle>,
        sections: Vec<Option<String>>,
        append: bool,
        restore: Option<(usize, usize)>,
    ) -> Result<()> {
        let mut pictures = Vec::new();
        if badges != self.badges || (!append && (items != self.items || sections != self.sections))
        {
            pictures = self.take_cards()?;
            self.badges = badges;
        }
        if append {
            self.items.extend(items);
            self.grid.grow(self.items.len());
        } else {
            self.items = items;
            self.grid.reset(self.items.len());
            self.told = None;
            self.shelf_shown = None;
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
        if let Some((index, line)) = restore {
            self.grid.restore_card(index, line);
            log::write(&format!("grid restore {index} line {line}"));
        }
        self.refresh_with(false, pictures)
    }

    /// Draws one item anew in its place: its menu changed it. Its picture, the focus and the scroll stay.
    pub fn set_card(&mut self, index: usize, item: Item) -> Result<()> {
        if self.items.get(index).is_none_or(|shown| *shown == item) {
            return Ok(());
        }
        let picture = self.take_card(index)?;
        self.items[index] = item;
        self.refresh_with(false, picture.into_iter().collect())
    }

    /// The count, caption and controls around the title. Focus on a control stays on the same place.
    pub fn set_header(&mut self, header: Header) -> Result<()> {
        if header == self.header {
            return Ok(());
        }
        self.grid.set_controls(header.controls.len());
        if self.person.is_some() {
            // A person's filters: Up from the cards enters on the selected one.
            self.grid
                .set_entry(header.controls.iter().position(|control| control.active));
        }
        let letters = header.letters.unwrap_or_default();
        self.grid
            .set_letters(header.letters.is_some(), letters.jump, letters.chosen);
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

    /// Makes this a person's page (B.2 item 7), or updates its info box. The first call moves the cards one row down,
    /// under the info box; the page stays a person's from then on.
    pub fn set_person(&mut self, person: Person) -> Result<()> {
        if self.person.as_ref() == Some(&person) {
            return Ok(());
        }
        let first = self.person.is_none();
        let photo_changed = self.person.as_ref().map(|p| &p.photo) != Some(&person.photo);
        self.grid.set_lead(true);
        self.grid.set_above(!person.bio.is_empty());
        self.grid.set_entry(
            self.header
                .controls
                .iter()
                .position(|control| control.active),
        );
        self.person = Some(person);
        self.drawn_focus = None;
        if photo_changed {
            if let Some(id) = self.photo_request.take() {
                self.loader.cancel(id);
                self.requests.remove(&id);
            }
            if let Some(scene) = &mut self.scene {
                scene.portrait.Children()?.RemoveAll()?;
                scene._portrait = None;
            }
        }
        if first {
            return self.build();
        }
        self.show_title()?;
        self.show_overlay()?;
        self.refresh(false)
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

    /// The button under an empty page's message or under an error's Retry (B.2 item 4), or none.
    pub fn set_action(&mut self, action: Option<String>) -> Result<()> {
        if action == self.action {
            return Ok(());
        }
        self.action = action;
        self.told = None;
        self.grid.set_body(self.body());
        self.drawn_focus = None;
        self.show_overlay()?;
        self.refresh(false)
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
    pub fn picture(&mut self, key: &str, path: Option<PathBuf>, cached: bool) -> Result<()> {
        if !self.wanted.iter().any(|wanted| wanted == key) {
            return Ok(());
        }
        // Repeated deliveries of a wanted key must not turn an in-flight download into a disk hit.
        if cached && !self.files.contains_key(key) {
            self.disk_hits.insert(key.to_owned());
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
        if !active {
            self.timed_cards.forget();
        }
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
    /// The viewer's accent: what uses it is drawn again when it changed.
    pub fn set_accent(&mut self, argb: u32) -> Result<()> {
        if self.gfx.accent.set(argb) {
            self.build()?;
        }
        Ok(())
    }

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
            person: self.grid.on_people().then(|| self.grid.people().focus()),
            request: (self.grid.on_requests()).then(|| self.grid.requests().focus()),
            alphabet: self
                .grid
                .alphabet()
                .map(|index| (index, LETTER_NAMES[index])),
            top_row: self.grid.top(),
            count: self.items.len(),
            offset: scene.map_or(0.0, |s| self.grid.scroll(&s.lines)),
            realised_cards: scene.map_or(0, |s| s.cards.len()),
            pictures_shown: scene
                .map_or(0, |s| s.cards.values().filter(|c| c.has_picture()).count()),
            pending: self.requests.len(),
            files: self.files.values().filter(|file| file.is_some()).count(),
            wanted: self.wanted.len(),
        }
    }

    /// The focused card's art rect at rest, in view epx from the page's top left; `None` when no card has focus.
    pub fn focused_art(&self) -> Option<[f32; 4]> {
        let scene = self.scene.as_ref()?;
        let (layout, lines) = (&scene.layout, &scene.lines);
        let slots = &layout.poster;
        if self.grid.on_requests() {
            let rail = self.grid.requests();
            let heading = self.grid.requests_top(lines) - self.grid.scroll(lines);
            return Some([
                slots.left + (rail.focus() - rail.first()) as f32 * slots.pitch,
                heading + layout.heading_to_art,
                slots.width,
                slots.height,
            ]);
        }
        let index = self.grid.focused_card()?;
        let columns = self.grid.columns().max(1);
        let slot = self.grid.slot(index);
        let (row, column) = (slot / columns, slot % columns);
        let scroll = self.grid.scroll(lines);
        Some([
            slots.left + column as f32 * slots.pitch,
            lines.first_art + row as f32 * lines.pitch - scroll,
            slots.width,
            slots.height,
        ])
    }

    /// Where Search's text field lies in epx: left, top, width and height. None: the page has no field.
    pub fn field_place(&self) -> Option<[f32; 4]> {
        let field = self.header.field?;
        let layout = Layout::new(XBOX);
        Some([
            layout.content_left,
            search_line_top(&layout),
            field.width,
            layout.button_height,
        ])
    }

    /// The page at rest as a Trueline screen (Trueline's README, "A screen"), in epx: the title line, the shelf
    /// name, and the cards between the first row's art top and the bottom safe line, where they are drawn directly.
    /// A row the bottom fade runs over (§2.3 rule 4) is marked `bleed`. Read it after the slide has ended.
    pub fn trueline(&self) -> Option<String> {
        let scene = self.scene.as_ref()?;
        let (layout, lines, scale) = (&scene.layout, &scene.lines, scene.scale);
        let size = (self.window.0 / scale, self.window.1 / scale);
        let page = if self.person.is_some() {
            "Rust person"
        } else if self.header.field.is_some() {
            "Rust search"
        } else {
            "Rust grid"
        };
        let mut screen = Screen::new(format!("{page}: {}", self.title), layout, size, false);
        // A person's info box and heading line move with the cards and are cut off at the logo slot's top.
        let lead = if self.person.is_some() {
            self.grid.offset(lines.pitch) * scale
        } else {
            0.0
        };
        let photo = scene
            ._portrait
            .as_ref()
            .and_then(|photo| photo.rect().ok())
            .map(|px| ("picture", "photo".to_owned(), px, Some("left")));
        let marks = scene.title_marks.iter().cloned().chain(photo);
        for (k, (kind, name, mut px, edge)) in marks.enumerate() {
            px[1] -= lead;
            if lead > 0.0 && px[1] < layout.logo.top * scale {
                continue;
            }
            let mut item = Part::new(
                format!("title{k}"),
                kind,
                name.as_str(),
                Rect::from_px(px, scale, (0.0, 0.0)),
            );
            if kind == "button" {
                item = item.with("spaced", "controls");
            } else {
                item = item.with("ink", true);
            }
            if let Some(edge) = edge {
                item = item.with("edge", edge);
            }
            screen.push(item);
        }
        let scroll = self.grid.scroll(lines);
        // The People rail, while it isn't scrolled away.
        let has_people = self.grid.top() == 0 && scroll < lines.pitch;
        if let Some(row) = scene.people.as_ref().filter(|_| has_people) {
            let focused =
                (self.active && self.grid.on_people()).then(|| self.grid.people().focus());
            row.trueline(
                &mut screen,
                layout,
                scale,
                (lines.first_art - scroll, self.grid.people().first()),
                focused,
            );
        }
        if let Some(Ok(px)) = scene._shelf.as_ref().map(Drawn::rect) {
            screen.push(
                Part::new(
                    "shelf",
                    "text",
                    "shelf name",
                    Rect::from_px(px, scale, (0.0, 0.0)),
                )
                .with("edge", "right")
                .with("ink", true),
            );
        }
        let slots = &layout.poster;
        let columns = self.grid.columns().max(1);
        let shown = (0.0, lines.first_art, size.0, layout.safe_bottom.min(size.1));
        let ring = scene.rings.at();
        let row_height = slots.height + layout.gap_s + layout.body.line;
        let mut rows = std::collections::BTreeSet::new();
        for (&index, card) in &scene.cards {
            let slot = self.grid.slot(index);
            let (row, column) = (slot / columns, slot % columns);
            let x = slots.left + column as f32 * slots.pitch;
            let y = lines.first_art + row as f32 * lines.pitch;
            let art = Rect::new(x, y - scroll, slots.width, slots.height);
            if !art.meets(shown) {
                continue;
            }
            let id = format!("row{row}");
            if rows.insert(row) {
                let row_box = Rect::new(0.0, art.y, size.0, row_height);
                screen.push(Part::new(&id, "row", format!("row {}", row + 1), row_box));
            }
            let focused = ring == Some(((x * scale).round(), (y * scale).round()));
            let Ok(mut parts) = card.trueline_parts(
                scale,
                (art.x, art.y),
                slots,
                focused.then_some(layout.focus_reach),
            ) else {
                continue;
            };
            parts.bleed = art.y + row_height > layout.safe_bottom;
            push_card(&mut screen, &format!("{id}-card{column}"), &id, &parts);
        }
        if let Some(rail) = &scene.to_request {
            let at = (
                self.grid.requests_top(lines) - scroll,
                self.grid.requests().first(),
            );
            rail.trueline(&mut screen, layout, scale, at, shown);
        }
        Some(screen.to_json())
    }

    fn recover(&mut self) {
        if !self.rebuilding && self.gfx.is_lost() {
            log::failure("graphics device lost: rebuilding the grid");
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

    pub fn artwork_pending(&self) -> bool {
        let visible = self.grid.cards(self.grid.on_screen_rows());
        let requests = (self.grid.is_near_requests(0)).then(|| self.grid.requests().on_screen());
        self.requests.values().any(|&i| {
            let item = match i.checked_sub(TO_REQUEST) {
                Some(request) => (requests.as_ref())
                    .filter(|shown| shown.contains(&request))
                    .and_then(|_| self.to_request.get(request)),
                None => self.items.get(i).filter(|_| visible.contains(&i)),
            };
            item.and_then(|item| item.picture.as_ref())
                .is_some_and(|key| self.disk_hits.contains(key))
        })
    }

    /// Where a return puts the focus: the card's row among the two resting ones, or the visible slot of a title to request.
    pub fn return_slot(&self) -> usize {
        if self.grid.on_requests() {
            let rail = self.grid.requests();
            return rail.focus() - rail.first();
        }
        self.grid.row().saturating_sub(self.grid.top())
    }

    /// Takes a card off the page, and gives its picture with its key to the one that comes in its place.
    fn take_card(&mut self, index: usize) -> Result<Option<(String, Drawn)>> {
        let Some(scene) = &mut self.scene else {
            return Ok(None);
        };
        let Some(mut card) = scene.cards.remove(&index) else {
            return Ok(None);
        };
        if let Some(id) = card.request.take() {
            self.loader.cancel(id);
            self.requests.remove(&id);
        }
        scene.scroll.Children()?.Remove(&card.visual)?;
        Ok(self.items[index].picture.clone().zip(card.take_picture()?))
    }

    fn take_cards(&mut self) -> Result<Vec<(String, Drawn)>> {
        // Only the result cards are replaced. The portrait and Search's People rail
        // still own their pending requests and must receive the completions.
        let shown: Vec<usize> = self
            .scene
            .iter()
            .flat_map(|scene| scene.cards.keys().copied())
            .collect();
        let mut pictures = Vec::new();
        for index in shown {
            pictures.extend(self.take_card(index)?);
        }
        log::write(&format!(
            "grid rows rebuilt pictures to move {}",
            pictures.len()
        ));
        Ok(pictures)
    }

    fn build(&mut self) -> Result<()> {
        log::write(&format!("grid scene built {:?}", self.window));
        self.clear()?;
        let layout = Layout::new(XBOX);
        let lines = GridLines::new(&layout);
        let scale = scale_for(self.window, &XBOX);
        let px = |epx: f32| (epx * scale).round();
        let compositor = self.gfx.compositor.clone();
        let (width, height) = self.window;
        // No backdrop: the host's page background (Bale's shell gradient) shows through, and the masks fade the
        // cards themselves out.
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
        let letters = compositor.CreateContainerVisual()?;
        letters.SetOpacity(0.0)?;
        root.InsertAtTop(&letters)?;
        // The title line in its frame: on a person's page the frame keeps it, the info box and the photo below the
        // logo slot's top as they scroll away with the cards.
        let frame = compositor.CreateContainerVisual()?;
        frame.SetSize(Vector2 {
            X: width,
            Y: height,
        })?;
        if self.person.is_some() {
            frame.SetClip(&compositor.CreateInsetClipWithInsets(
                0.0,
                px(layout.logo.top),
                0.0,
                0.0,
            )?)?;
        }
        root.InsertAtTop(&frame)?;
        let lead = compositor.CreateContainerVisual()?;
        frame.Children()?.InsertAtTop(&lead)?;
        let title = compositor.CreateContainerVisual()?;
        lead.Children()?.InsertAtTop(&title)?;
        let portrait = compositor.CreateContainerVisual()?;
        lead.Children()?.InsertAtTop(&portrait)?;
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
            lead,
            portrait,
            _portrait: None,
            shelf,
            _shelf: None,
            letters,
            column: None,
            overlay,
            _overlay: Vec::new(),
            footer: None,
            sweep: None,
            title_marks: Vec::new(),
            people: None,
            to_request: None,
        });
        self.drawn_focus = None;
        self.letters_drawn = None;
        self.shelf_shown = None;
        self.photo_request = None;
        self.show_people()?;
        self.show_title()?;
        self.show_overlay()?;
        self.show_footer()?;
        self.refresh(false)
    }

    /// Search's People rail (PM-Search-1): `people` in the leading row between the header and the results, or none.
    /// The results move down a row while there is a rail; focus on it starts on the first person.
    pub fn set_people(&mut self, people: Vec<PersonItem>) -> Result<()> {
        if people == self.people {
            return Ok(());
        }
        self.grid.set_people(people.len());
        self.people = people;
        self.told = None;
        self.show_people()?;
        // The cards' rows moved with the leading row.
        if let Some(scene) = &self.scene {
            let (layout, lines, scale) = (scene.layout, scene.lines, scene.scale);
            let px = |epx: f32| (epx * scale).round();
            let columns = self.grid.columns();
            for (&index, card) in &scene.cards {
                let slot = self.grid.slot(index);
                card.visual.SetOffset(point(
                    px(layout.poster.left + (slot % columns) as f32 * layout.poster.pitch),
                    px(lines.first_art + (slot / columns) as f32 * lines.pitch),
                ))?;
            }
        }
        self.show_overlay()?;
        self.show_footer()?;
        self.refresh(false)
    }

    /// Search's rail of titles to request (PM-Search-2), under what the page has, or none. Nothing above it moves.
    pub fn set_requests(&mut self, titles: Vec<Item>) -> Result<()> {
        if titles == self.to_request {
            return Ok(());
        }
        let ids = |titles: &[Item]| -> Vec<String> {
            titles.iter().map(|title| title.id.clone()).collect()
        };
        if ids(&titles) != ids(&self.to_request) {
            if self.grid.on_requests() {
                self.told = None;
            }
            self.grid.set_requests(titles.len());
        }
        self.to_request = titles;
        self.drop_request_rail()?;
        self.show_overlay()?;
        self.refresh(false)
    }

    /// Puts focus on title `index` of that rail without a slide, in its visible slot `slot` (RT-3, RT-7).
    pub fn focus_request(&mut self, index: usize, slot: usize) -> Result<()> {
        if self.grid.focus_request(index, slot) {
            self.after_move(false)?;
        }
        Ok(())
    }

    fn drop_request_rail(&mut self) -> Result<()> {
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        if let Some(rail) = scene.to_request.take() {
            scene.scroll.Children()?.Remove(&rail.visual)?;
            for id in rail.row.cards.values().filter_map(|card| card.request) {
                self.loader.cancel(id);
                self.requests.remove(&id);
            }
        }
        Ok(())
    }

    /// Puts focus under the header without a slide: the remembered card, or the first button under a message.
    pub fn focus_body(&mut self) -> Result<()> {
        if self.grid.focus_body() {
            self.after_move(false)?;
        }
        Ok(())
    }

    /// Puts focus on person `index` of the People rail without a slide (RT-5, back from that person's page).
    pub fn focus_person(&mut self, index: usize) -> Result<()> {
        if self.grid.focus_person(index) {
            self.after_move(false)?;
        }
        Ok(())
    }

    /// Draws the People rail again from `people`; its decodes start over.
    fn show_people(&mut self) -> Result<()> {
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        if let Some(row) = scene.people.take() {
            scene.scroll.Children()?.Remove(&row.visual)?;
            for id in row.cards.iter().filter_map(|card| card.request) {
                self.loader.cancel(id);
                self.requests.remove(&id);
            }
        }
        if self.people.is_empty() {
            return Ok(());
        }
        let row = PeopleRow::new(
            &self.gfx,
            &scene.layout,
            scene.scale,
            &self.people,
            (scene.lines.first_art, self.window.0),
            &scene.scroll,
        )?;
        scene.rings.raise(&scene.scroll)?;
        scene.people = Some(row);
        Ok(())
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
        scene.title_marks.clear();
        if let Some(person) = &self.person {
            let focus = (focused, self.active && self.grid.on_above());
            return person_header(
                gfx,
                &layout,
                scale,
                (&self.title, &self.header.controls, person),
                focus,
                &children,
                (&mut scene._title, &mut scene.title_marks),
            );
        }
        let field = self.header.field;
        if self.state == State::Loading && field.is_none() {
            return Ok(());
        }
        let (left, right) = (px(layout.content_left), px(layout.content_right));
        // Search's line: one L under the top bar, a button high (ui-tokens `pages.search.header_top`).
        let (top, line) = match field {
            Some(_) => (px(search_line_top(&layout)), px(layout.button_height)),
            None => (px(lines.title_top), px(lines.title_line)),
        };
        // The controls first, from the right: the title gets what they leave.
        let gap = px(layout.gap_s);
        let mut x = right;
        let mut pills = Vec::new();
        let jump_open = self
            .header
            .letters
            .and_then(|letters| letters.jump)
            .filter(|_| self.grid.alphabet().is_some());
        for (index, control) in self.header.controls.iter().enumerate().rev() {
            // "Jump to letter" shows active while its column is open (B.2 item 3).
            let shown;
            let control = if jump_open == Some(index) {
                shown = Control {
                    active: true,
                    ..control.clone()
                };
                &shown
            } else {
                control
            };
            let (pill, parts) =
                selector_pill(gfx, &layout, scale, control, focused == Some(index))?;
            let size = pill.Size()?;
            x -= size.X;
            let pill_top = top + ((line - size.Y) / 2.0).round();
            pill.SetOffset(point(x, pill_top))?;
            scene.title_marks.push((
                "button",
                format!("control {}", index + 1),
                [x, pill_top, size.X, size.Y],
                (index + 1 == self.header.controls.len()).then_some("right"),
            ));
            x -= gap;
            pills.push((pill, parts));
        }
        if let Some(field) = field {
            let mut end = left + px(field.width);
            if field.clear != Clear::Hidden {
                let (visual, icon, width) =
                    clear_button(gfx, &layout, scale, field.clear == Clear::Focused)?;
                end += px(layout.gap_s);
                let clear_top = top + ((line - width) / 2.0).round();
                visual.SetOffset(point(end, clear_top))?;
                scene.title_marks.push((
                    "button",
                    "clear search".to_owned(),
                    [end, clear_top, width, width],
                    None,
                ));
                children.InsertAtTop(&visual)?;
                scene._title.push(icon);
                end += width;
            }
            // The result count as caption text after the field, when it fits before the filters.
            if let Some(count) = &self.header.count {
                let after = end + px(layout.gap_s);
                let text = Text {
                    text: count,
                    font: Font::Regular,
                    size: layout.caption.size * scale,
                    line: px(layout.caption.line),
                    color: color::QUATERNARY,
                    max_width: (x - after).max(1.0),
                    max_lines: 1,
                    spacing: 0.0,
                };
                if after + gfx.advance(&text)? <= x {
                    let count = gfx.text(&text)?;
                    count.place(
                        after,
                        top + ((line - px(layout.caption.line)) / 2.0).round(),
                    )?;
                    scene
                        .title_marks
                        .push(("text", "count".to_owned(), count.rect()?, None));
                    children.InsertAtTop(&count.visual)?;
                    scene._title.push(count);
                }
            }
            for (pill, parts) in pills {
                children.InsertAtTop(&pill)?;
                scene._title.extend(parts);
            }
            return Ok(());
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
        scene
            .title_marks
            .push(("text", "page title".to_owned(), title.rect()?, Some("left")));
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
            scene
                .title_marks
                .push(("text", "count".to_owned(), count.rect()?, None));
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
            scene.title_marks.push((
                "text",
                "caption over the title".to_owned(),
                caption.rect()?,
                Some("left"),
            ));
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
        let control = (self.active && self.grid.in_header() && self.grid.alphabet().is_none())
            .then(|| self.grid.control());
        let button = (self.active && !self.grid.in_header()).then(|| self.grid.button());
        let above = self.active && self.grid.on_above();
        let now = (control, button, above);
        if self.drawn_focus != Some(now) {
            let before = self.drawn_focus.replace(now);
            if before.map(|(c, _, a)| (c, a)) != Some((control, above)) {
                self.show_title()?;
            }
            if matches!(self.state, State::Error { .. } | State::Empty { .. })
                && before.map(|(_, b, _)| b) != Some(button)
            {
                self.show_overlay()?;
            }
        }
        self.show_letters()
    }

    /// The A–Z column (ui-pages.md B.2 item 3): entries sized by distance from the highlight, the chosen one in the
    /// accent, All as the grid glyph, over a scrim from the second-last grid column; it fades in and out.
    fn show_letters(&mut self) -> Result<()> {
        let open = self.grid.alphabet();
        if self.letters_drawn == Some(open) {
            return Ok(());
        }
        let was_open = self.letters_drawn.flatten().is_some();
        self.letters_drawn = Some(open);
        if was_open != open.is_some() {
            // "Jump to letter" shows active while the column is open.
            self.show_title()?;
        }
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        let column: Visual = scene.letters.cast()?;
        let Some(highlight) = open else {
            if was_open {
                self.motion.fade(&column, 0.0, LETTERS_FADE)?;
            }
            return Ok(());
        };
        let (layout, lines, scale) = (scene.layout, scene.lines, scene.scale);
        let px = |epx: f32| (epx * scale).round();
        let gfx = &self.gfx;
        let children = scene.letters.Children()?;
        let unit = layout.platform.height / 270.0;
        let u = |n: f32| (n * unit / layout.platform.step + 0.001).floor() * layout.platform.step;
        let (width, height) = self.window;
        let right = layout.content_right;
        let left = right - u(20.0);
        let column_width = px(right - left);
        // Every entry is drawn at the highlight's size and scaled to its own; Scale and Offset ease between them.
        let (top_size, top_line) = (u(12.0), u(14.0));
        let fresh = !was_open || scene.column.is_none();
        if fresh {
            children.RemoveAll()?;
            // The scrim: clear at the second-last grid column's left edge, 85 % at the column's, 85 % to the right
            // edge.
            let slots = layout.poster;
            let from = px(slots.left + slots.count.saturating_sub(2) as f32 * slots.pitch);
            let to = px(left);
            let ramp = gfx.gradient(
                &[(0.0, 0), (1.0, LETTERS_SCRIM)],
                false,
                (to - from).max(1.0),
                height,
            )?;
            ramp.SetOffset(point(from, 0.0))?;
            children.InsertAtTop(&ramp)?;
            let solid = gfx.fill(LETTERS_SCRIM, (width - to).max(0.0), height)?;
            solid.SetOffset(point(to, 0.0))?;
            children.InsertAtTop(&solid)?;
            let chip = gfx.fill(color::PRIMARY, column_width, px(top_line))?;
            chip.SetClip(&gfx.rounded_clip(column_width, px(top_line), px(u(7.0)))?)?;
            children.InsertAtTop(&chip)?;
            let mut entries = Vec::with_capacity(LETTERS);
            for _ in 0..LETTERS {
                let visual = gfx.compositor.CreateContainerVisual()?;
                visual.SetSize(Vector2 {
                    X: column_width,
                    Y: px(top_line),
                })?;
                visual.SetCenterPoint(windows_numerics::Vector3 {
                    X: column_width / 2.0,
                    Y: 0.0,
                    Z: 0.0,
                })?;
                visual.SetOffset(point(px(left), 0.0))?;
                children.InsertAtTop(&visual)?;
                entries.push(Entry {
                    visual,
                    style: None,
                    _drawn: None,
                });
            }
            scene.column = Some(Column { chip, entries });
        }
        let accent = self.gfx.accent.get();
        let Some(drawn_column) = &mut scene.column else {
            return Ok(());
        };
        // Sizes by distance from the highlight: text and line, in units, and the ink.
        let step = |entry: usize| match entry.abs_diff(highlight) {
            0 => (12.0, 14.0, PILL_INK),
            1 => (8.0, 10.0, color::PRIMARY),
            2 => (6.0, 8.0, color::SECONDARY),
            _ => (5.0, 5.0, color::QUATERNARY),
        };
        let total: f32 = (0..LETTERS).map(|entry| u(step(entry).1)).sum();
        // Centred in the grid band, row 1's art top to the bottom safe line.
        let mut y = (lines.first_art + layout.safe_bottom - total) / 2.0;
        let chosen = self.grid.chosen();
        let motion = &self.motion;
        for (entry, name) in LETTER_NAMES.iter().enumerate() {
            let (size, line, mut ink) = step(entry);
            let (size, line) = (u(size), u(line));
            if entry != highlight && entry == chosen {
                ink = accent;
            }
            let bold = entry == highlight || entry == chosen;
            let slot = &mut drawn_column.entries[entry];
            if slot.style != Some((ink, bold)) {
                slot.style = Some((ink, bold));
                let parts = slot.visual.Children()?;
                parts.RemoveAll()?;
                slot._drawn = None;
                if entry == 0 {
                    // All: the library menu's Browse mark, four squares (3–11, 13–21 of 24) in a box 0.72 × the text
                    // size.
                    let boxed = top_size * 0.72;
                    let (bx, by) = ((right - left - boxed) / 2.0, (top_line - boxed) / 2.0);
                    let side = px(boxed * 8.0 / 24.0).max(1.0);
                    for (sx, sy) in [(3.0, 3.0), (13.0, 3.0), (3.0, 13.0), (13.0, 13.0)] {
                        let square = gfx.fill(ink, side, side)?;
                        square.SetOffset(point(
                            px(bx + boxed * sx / 24.0),
                            px(by + boxed * sy / 24.0),
                        ))?;
                        parts.InsertAtTop(&square)?;
                    }
                } else {
                    let text = gfx.text(&Text {
                        text: name,
                        font: if bold { Font::Bold } else { Font::Regular },
                        size: top_size * scale,
                        line: px(top_line),
                        color: ink,
                        max_width: column_width,
                        max_lines: 1,
                        spacing: 0.0,
                    })?;
                    let ink_width = text.visual.Size()?.X - 2.0 * text.inset as f32;
                    text.place(((column_width - ink_width) / 2.0).round(), 0.0)?;
                    parts.InsertAtTop(&text.visual)?;
                    slot._drawn = Some(text);
                }
            }
            // Scaled about the top centre, the scaled line centred in the entry's own line.
            let factor = size / top_size;
            let top = px(y) + ((px(line) - px(top_line) * factor) / 2.0).round();
            let visual: Visual = slot.visual.cast()?;
            if fresh {
                slot.visual.SetScale(windows_numerics::Vector3 {
                    X: factor,
                    Y: factor,
                    Z: 1.0,
                })?;
                slot.visual.SetOffset(point(px(left), top))?;
            } else {
                motion.scale_to(&visual, factor, LETTERS_EASE)?;
                motion.slide_y(&visual, top, LETTERS_EASE)?;
            }
            if entry == highlight {
                if fresh {
                    drawn_column.chip.SetOffset(point(px(left), px(y)))?;
                } else {
                    motion.slide_y(&drawn_column.chip.cast()?, px(y), LETTERS_EASE)?;
                }
            }
            y += line;
        }
        if !was_open {
            self.motion.fade(&column, 1.0, LETTERS_FADE)?;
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
        // A message is centred on the screen; under what stays (a person's heading line, the people a search found) in
        // the band below that.
        let stays = match &self.person {
            Some(person) => !person.name.is_empty(),
            None => !self.people.is_empty(),
        };
        let band = match stays {
            true => (px(lines.second_art), px(layout.safe_bottom)),
            // Over the titles to request.
            false if !self.to_request.is_empty() => {
                let (top, bottom) = message_band(&layout);
                (px(top), px(bottom))
            }
            false => (0.0, height),
        };
        let centred = |block: f32| band.0 + ((band.1 - band.0 - block) / 2.0).round();
        match &self.state {
            State::Content => {}
            State::Loading => {
                // The title line and the first screen of cards, in their final shapes and places.
                let sweep = Sweep::new(gfx, width)?;
                let line = layout.body.size.min(lines.title_line);
                let title_y = lines.title_top + (lines.title_line - line) / 2.0;
                let unit = layout.platform.height / 270.0;
                let mut shapes = Vec::new();
                let slots = layout.poster;
                let mut y = lines.first_art;
                match &self.person {
                    // A person's: the round slot and the name while the profile loads, the
                    // cards from the second line.
                    Some(person) => {
                        if person.name.is_empty() {
                            let side = layout.logo.height();
                            shapes.push((
                                layout.content_left,
                                layout.logo.top,
                                side,
                                side,
                                side / 2.0,
                            ));
                            let name = layout.page_title.line;
                            shapes.push((
                                layout.content_left + side + layout.gap_m,
                                layout.logo.bottom - name,
                                60.0 * unit,
                                name,
                                line / 2.0,
                            ));
                        }
                        y = lines.second_art;
                    }
                    // Search keeps its line (the host's field, the filters) and, with people, the rail above.
                    None if self.header.field.is_some() => {
                        if !self.people.is_empty() {
                            y = lines.second_art;
                        }
                    }
                    None => {
                        shapes.push((layout.content_left, title_y, 60.0 * unit, line, line / 2.0))
                    }
                }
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
                let y = centred(block);
                centre(&heading, width, y)?;
                centre(&hint, width, y + px(layout.heading.line + layout.gap_s))?;
                for drawn in [heading, hint] {
                    children.InsertAtTop(&drawn.visual)?;
                    scene._overlay.push(drawn);
                }
                // The one action one M under the text block, which stays centred.
                if let Some(action) = &self.action {
                    let focused = self.active && !self.grid.in_header();
                    let (pill, label) = pill(gfx, &layout, scale, action, focused)?;
                    let pill_width = pill.Size()?.X;
                    pill.SetOffset(point(
                        ((width - pill_width) / 2.0).round(),
                        y + block + px(layout.gap_m),
                    ))?;
                    children.InsertAtTop(&pill)?;
                    scene._overlay.push(label);
                }
            }
            State::Error { message } => {
                let button = (self.active && !self.grid.in_header()).then(|| self.grid.button());
                scene._overlay = draw_error(
                    gfx,
                    &children,
                    (width, centred(px(layout.heading.line))),
                    (&layout, scale),
                    message,
                    button,
                    std::iter::once("Retry").chain(self.action.as_deref()),
                )?;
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
        self.refresh_with(animate, Vec::new())
    }

    fn refresh_with(&mut self, animate: bool, mut pictures: Vec<(String, Drawn)>) -> Result<()> {
        self.realise(&mut pictures)?;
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
        let photo = self.person.as_ref().and_then(|person| person.photo.clone());
        // The People rail's photos near its visible slots, while it is on screen.
        let people: Vec<String> = if self.grid.top() == 0 {
            let realised = self.grid.people().realised();
            self.people[realised]
                .iter()
                .filter_map(|person| person.picture.clone())
                .collect()
        } else {
            Vec::new()
        };
        // The posters of the titles to request, as the cards' rows; first of all with focus there.
        let requests: Vec<String> = if self.grid.is_near_requests(1 + PREFETCH_ROWS) {
            self.to_request[self.grid.requests().realised()]
                .iter()
                .filter_map(|title| title.picture.clone())
                .collect()
        } else {
            Vec::new()
        };
        let (first, last) = if self.grid.on_requests() {
            (requests, Vec::new())
        } else {
            (Vec::new(), requests)
        };
        let wanted: Vec<String> = photo
            .into_iter()
            .chain(first)
            .chain(people)
            .chain(wanted)
            .chain(last)
            .fold(Vec::new(), |mut keys, key| {
                if !keys.contains(&key) {
                    keys.push(key);
                }
                keys
            });
        if wanted != self.wanted {
            self.files.retain(|key, _| wanted.contains(key));
            self.disk_hits.retain(|key| self.files.contains_key(key));
            self.wanted = wanted.clone();
            self.send(Event::WantPictures(wanted));
        }
        if let Some(entry) = self.grid.alphabet() {
            let told = Told::Letter(entry);
            if self.told != Some(told) {
                self.told = Some(told);
                self.send(Event::Focus {
                    index: None,
                    last_visible: self.grid.last_visible(),
                    name: LETTER_NAMES[entry].to_owned(),
                });
            }
            return;
        }
        if self.grid.on_people() {
            let index = self.grid.people().focus();
            if self.told != Some(Told::Person(index)) {
                self.told = Some(Told::Person(index));
                if let Some(person) = self.people.get(index) {
                    self.send(Event::PersonFocus {
                        index,
                        name: person.name.clone(),
                    });
                }
            }
            return;
        }
        if self.grid.on_requests() {
            let index = self.grid.requests().focus();
            if self.told != Some(Told::Request(index)) {
                self.told = Some(Told::Request(index));
                if let Some(title) = self.to_request.get(index) {
                    self.send(Event::RequestFocus {
                        index,
                        name: title.name.clone(),
                    });
                }
            }
            return;
        }
        if self.grid.on_above() {
            if self.told != Some(Told::Above) {
                self.told = Some(Told::Above);
                self.send(Event::AboveFocus {
                    name: "Biography".to_owned(),
                });
            }
            return;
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
            State::Error { .. } if self.grid.button() > 0 => {
                self.action.clone().map(|action| (None, action))
            }
            State::Error { .. } => Some((None, "Retry".to_owned())),
            State::Empty { .. } => self.action.clone().map(|action| (None, action)),
            _ => None,
        };
        if let Some((index, name)) = focus {
            let told = Told::Body(index, self.grid.on_footer() || self.grid.button() > 0);
            let is_new = self.told != Some(told);
            let last_visible = self.grid.last_visible();
            if is_new {
                self.told = Some(told);
                self.send(Event::Focus {
                    index,
                    last_visible,
                    name,
                });
            }
            let can_ask = content && self.more == More::Idle;
            if can_ask && self.grid.asks_for_more(PAGING_ROWS, is_new) {
                self.send(Event::NearEnd {
                    index: self.grid.focus(),
                    last_visible,
                });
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
        let y = -px(grid.scroll(&lines));
        let person = self.person.is_some();
        let active = self.active;
        let content = self.state == State::Content;
        let focused = grid.focused_card().filter(|_| self.active && content);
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
            let lead = person.then_some(&scene.lead);
            for visual in std::iter::once(&scene.scroll).chain(lead) {
                if animate {
                    motion.slide_y(&visual.cast::<Visual>()?, y, timing::SCROLL)?;
                } else {
                    visual.SetOffset(point(0.0, y))?;
                }
            }
            scene.rings.show(motion, at)?;
            if let Some(row) = &mut scene.people {
                let person = (active && grid.on_people()).then(|| grid.people().focus());
                row.place(motion, &layout, scale, grid.people(), person, animate)?;
            }
            if let Some(rail) = &mut scene.to_request {
                let title = (active && grid.on_requests()).then(|| grid.requests().focus());
                let top = grid.requests_top(&lines);
                let (with, on) = ((gfx, motion), (&layout, scale));
                rail.place(with, on, top, grid.requests(), title, animate)?;
            }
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
    fn realise(&mut self, pictures: &mut Vec<(String, Drawn)>) -> Result<()> {
        self.realise_requests()?;
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        if self.state != State::Content {
            if scene.to_request.is_some() {
                self.request_pictures();
            }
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
            let mut card = CardView::new(
                &self.gfx,
                &layout,
                scale,
                &slots,
                &item.face,
                self.badges.as_ref(),
            )?;
            if let Some(key) = &item.picture
                && let Some(at) = pictures.iter().position(|(k, _)| k == key)
            {
                card.attach_picture(None, pictures.swap_remove(at).1)?;
                log::write(&format!("grid card {index} shown retained"));
            }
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

    /// The rail of titles to request once it is a row away from the screen, as the cards' rows.
    fn realise_requests(&mut self) -> Result<()> {
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        if !self.grid.is_near_requests(1) {
            return Ok(());
        }
        let (gfx, layout, scale) = (&self.gfx, &scene.layout, scene.scale);
        let rail = match &mut scene.to_request {
            Some(rail) => rail,
            none => none.insert(RequestRail::new(
                gfx,
                layout,
                scale,
                self.window.0,
                &scene.scroll,
            )?),
        };
        rail.realise(gfx, layout, scale, self.grid.requests(), &self.to_request)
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
        if self.photo_request.is_none()
            && scene._portrait.is_none()
            && let Some(path) = self
                .person
                .as_ref()
                .and_then(|person| person.photo.as_ref())
                .and_then(|key| self.files.get(key))
                .and_then(Option::as_ref)
        {
            let side = px(layout.logo.height()) as u32;
            let id = self.loader.request(path, (side, side), Fit::Centre, 0);
            self.requests.insert(id, PHOTO);
            self.photo_request = Some(id);
        }
        if let Some(row) = &mut scene.people {
            let side = px(layout.cast.width) as u32;
            let on_screen = self.grid.people().on_screen();
            for (index, card) in row.cards.iter_mut().enumerate() {
                if card.picture.is_some() || card.request.is_some() {
                    continue;
                }
                let path = self.people[index]
                    .picture
                    .as_ref()
                    .and_then(|key| self.files.get(key))
                    .and_then(Option::as_ref);
                if let Some(path) = path {
                    let priority = u32::from(!on_screen.contains(&index));
                    let id = self
                        .loader
                        .request(path, (side, side), Fit::Centre, priority);
                    self.requests.insert(id, PEOPLE + index);
                    card.request = Some(id);
                }
            }
        }
        let (focus_row, on_screen) = (self.grid.row(), self.grid.cards(self.grid.on_screen_rows()));
        if let Some(rail) = &mut scene.to_request {
            let distance = match self.grid.on_requests() {
                true => 0,
                false => self.grid.rows().abs_diff(focus_row) as u32,
            };
            let on_screen = self.grid.requests().on_screen();
            for (&index, card) in &mut rail.row.cards {
                if card.has_picture() || card.request.is_some() {
                    continue;
                }
                let key = self.to_request[index].picture.as_ref();
                let path = key.and_then(|key| self.files.get(key));
                if let Some(path) = path.and_then(Option::as_ref) {
                    let priority = 2 * distance + u32::from(!on_screen.contains(&index)) + 1;
                    let id = self.loader.request(path, size, Fit::Centre, priority);
                    self.requests.insert(id, TO_REQUEST + index);
                    card.request = Some(id);
                }
            }
        }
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
                let id = self.loader.request(path, size, Fit::Centre, priority);
                self.requests.insert(id, index);
                card.request = Some(id);
            }
        }
    }

    /// Drops the cards that are no longer near the target.
    fn trim_cards(&mut self) -> Result<()> {
        if !self.grid.is_near_requests(1) {
            self.drop_request_rail()?;
        }
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        if let Some(rail) = &mut scene.to_request {
            for id in rail.trim(self.grid.requests().realised())? {
                self.loader.cancel(id);
                self.requests.remove(&id);
            }
        }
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
            if index == PHOTO {
                if self.photo_request == Some(id) {
                    self.photo_request = None;
                    self.show_photo(&pixels)?;
                }
                continue;
            }
            if index >= PEOPLE {
                let person = index - PEOPLE;
                if let Some(row) = self.scene.as_mut().and_then(|scene| scene.people.as_mut())
                    && let Some(card) = row.cards.get_mut(person)
                    && card.request == Some(id)
                {
                    card.request = None;
                    let drawn = self.gfx.picture(&pixels)?;
                    row.show_picture(&self.motion, person, drawn)?;
                }
                continue;
            }
            let scene = self.scene.as_mut();
            let (card, item) = match index.checked_sub(TO_REQUEST) {
                Some(request) => {
                    let rail = scene.and_then(|scene| scene.to_request.as_mut());
                    let card = rail.and_then(|rail| rail.row.cards.get_mut(&request));
                    (card, self.to_request.get(request))
                }
                None => {
                    let card = scene.and_then(|scene| scene.cards.get_mut(&index));
                    (card, self.items.get(index))
                }
            };
            if let Some(card) = card.filter(|card| card.request == Some(id)) {
                card.request = None;
                let cached = item
                    .and_then(|item| item.picture.as_ref())
                    .is_some_and(|key| self.disk_hits.contains(key));
                card.attach_picture(
                    (!cached).then_some(&self.motion),
                    self.gfx.picture(&pixels)?,
                )?;
                log::write(&format!(
                    "grid card {index} shown {}",
                    if cached { "cached" } else { "loaded" }
                ));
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

impl GridView {
    /// A person's photo, round in the logo slot's square.
    fn show_photo(&mut self, pixels: &super::pictures::Pixels) -> Result<()> {
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        let px = |epx: f32| (epx * scene.scale).round();
        let photo = self.gfx.picture(pixels)?;
        let side = px(scene.layout.logo.height());
        photo
            .visual
            .SetClip(&self.gfx.rounded_clip(side, side, side / 2.0)?)?;
        photo.place(px(scene.layout.content_left), px(scene.layout.logo.top))?;
        let children = scene.portrait.Children()?;
        children.RemoveAll()?;
        children.InsertAtTop(&photo.visual)?;
        scene._portrait = Some(photo);
        Ok(())
    }
}

/// A person's info box (ui-pages.md B.2 item 7): the round slot (its fill and initials; the
/// photo goes over it), the name beside it on the logo slot's bottom, the birth line, two lines of bio, the details
/// line, and on the first-row line the heading with the filter pills after it. `focus`: the focused pill, and whether
/// the bio has focus.
fn person_header(
    gfx: &Graphics,
    layout: &Layout,
    scale: f32,
    (heading, controls, person): (&str, &[Control], &Person),
    (focused, bio_focused): (Option<usize>, bool),
    children: &windows::UI::Composition::VisualCollection,
    (drawn, marks): (&mut Vec<Drawn>, &mut Vec<TitleMark>),
) -> Result<()> {
    if person.name.is_empty() {
        return Ok(());
    }
    let px = |epx: f32| (epx * scale).round();
    let unit = layout.platform.height / 270.0;
    let u = |n: f32| (n * unit / layout.platform.step + 0.001).floor() * layout.platform.step;
    let left = px(layout.content_left);
    let side = px(layout.logo.height());
    let top = px(layout.logo.top);
    let mut add =
        |item: Drawn, kind: &'static str, name: &str, edge: Option<&'static str>| -> Result<()> {
            marks.push((kind, name.to_owned(), item.rect()?, edge));
            children.InsertAtTop(&item.visual)?;
            drawn.push(item);
            Ok(())
        };
    // The round slot: the panel fill, and the initials centred in the dialog title's text.
    let circle = gfx.fill(color::PANEL, side, side)?;
    circle.SetClip(&gfx.rounded_clip(side, side, side / 2.0)?)?;
    circle.SetOffset(point(left, top))?;
    children.InsertAtTop(&circle)?;
    if person.photo.is_none() && !person.initials.is_empty() {
        let initials = gfx.text(&Text {
            text: &person.initials,
            font: Font::Semibold,
            size: u(10.0) * scale,
            line: px(u(12.0)),
            color: color::SECONDARY,
            max_width: side,
            max_lines: 1,
            spacing: 0.0,
        })?;
        let ink = initials.visual.Size()?.X - 2.0 * initials.inset as f32;
        initials.place(
            left + ((side - ink) / 2.0).round(),
            top + ((side - px(u(12.0))) / 2.0).round(),
        )?;
        add(initials, "text", "initials", None)?;
    }
    let beside = left + side + px(layout.gap_m);
    let name = gfx.text(&Text {
        text: &person.name,
        font: Font::Bold,
        size: layout.page_title.size * scale,
        line: px(layout.page_title.line),
        color: color::PRIMARY,
        max_width: (px(layout.content_right) - beside).max(1.0),
        max_lines: 1,
        spacing: 0.0,
    })?;
    name.place(beside, px(layout.logo.bottom - layout.page_title.line))?;
    add(name, "text", "name", None)?;
    fn body<'a>(
        layout: &Layout,
        scale: f32,
        text: &'a str,
        ink: u32,
        lines: u32,
        width: f32,
    ) -> Text<'a> {
        Text {
            text,
            font: Font::Regular,
            size: layout.body.size * scale,
            line: (layout.body.line * scale).round(),
            color: ink,
            max_width: width,
            max_lines: lines,
            spacing: 0.0,
        }
    }
    let full = px(layout.content_right) - left;
    if !person.birth.is_empty() {
        let birth = gfx.text(&body(
            layout,
            scale,
            &person.birth,
            color::SECONDARY,
            1,
            full,
        ))?;
        birth.place(left, px(layout.metadata.top))?;
        add(birth, "text", "birth line", Some("left"))?;
    }
    if !person.bio.is_empty() {
        let bio = gfx.text(&body(
            layout,
            scale,
            &person.bio,
            color::PRIMARY,
            2,
            px(layout.synopsis_width),
        ))?;
        bio.place(left, px(layout.synopsis.top))?;
        if bio_focused {
            // Detail's synopsis highlight: white 6 % padded S, the facts' corner.
            let rect = bio.rect()?;
            let pad = px(layout.gap_s);
            let (w, h) = (rect[2] + 2.0 * pad, rect[3] + 2.0 * pad);
            let glow = gfx.fill(color::FILL_REST, w, h)?;
            glow.SetClip(&gfx.rounded_clip(w, h, px(BIO_GLOW_RADIUS))?)?;
            glow.SetOffset(point(rect[0] - pad, rect[1] - pad))?;
            children.InsertAtTop(&glow)?;
        }
        add(bio, "text", "bio", Some("left"))?;
    }
    if !person.details.is_empty() {
        let details = gfx.text(&body(
            layout,
            scale,
            &person.details,
            color::QUATERNARY,
            1,
            full,
        ))?;
        details.place(left, px(layout.details.top))?;
        add(details, "text", "details line", Some("left"))?;
    }
    // The heading line on the first-row line: "In Your Library", then the pills (the heading's M margin
    // and the pills' S spacing after it, S between pills), each centred on the heading's line.
    let line_top = px(layout.first_row_line);
    let line = px(layout.heading.line);
    let title = gfx.text(&Text {
        text: heading,
        font: Font::Semibold,
        size: layout.heading.size * scale,
        line,
        color: color::PRIMARY,
        max_width: full,
        max_lines: 1,
        spacing: 0.0,
    })?;
    title.place(left, line_top)?;
    let mut x = left + title.visual.Size()?.X - 2.0 * title.inset as f32;
    add(title, "text", "heading", Some("left"))?;
    x += px(layout.gap_m) + px(layout.gap_s);
    for (index, control) in controls.iter().enumerate() {
        let (pill, parts) = selector_pill(gfx, layout, scale, control, focused == Some(index))?;
        let size = pill.Size()?;
        let pill_top = line_top + ((line - size.Y) / 2.0).round();
        pill.SetOffset(point(x, pill_top))?;
        marks.push((
            "button",
            format!("control {}", index + 1),
            [x, pill_top, size.X, size.Y],
            None,
        ));
        children.InsertAtTop(&pill)?;
        drawn.extend(parts);
        x += size.X + px(layout.gap_s);
    }
    Ok(())
}

/// The B.2 error state: the heading centred independently of the actions below it.
pub(super) fn draw_error<'a>(
    gfx: &Graphics,
    children: &windows::UI::Composition::VisualCollection,
    (width, y): (f32, f32),
    (layout, scale): (&Layout, f32),
    message: &str,
    focused: Option<usize>,
    labels: impl IntoIterator<Item = &'a str>,
) -> Result<Vec<Drawn>> {
    let px = |epx: f32| (epx * scale).round();
    let heading = message_line(gfx, layout, scale, message, true)?;
    centre(&heading, width, y)?;
    children.InsertAtTop(&heading.visual)?;
    let mut drawn = vec![heading];
    let mut top = y + px(layout.heading.line + layout.gap_m);
    for (index, text) in labels.into_iter().enumerate() {
        let (button, label) = pill(gfx, layout, scale, text, focused == Some(index))?;
        let size = button.Size()?;
        button.SetOffset(point(((width - size.X) / 2.0).round(), top))?;
        top += size.Y + px(layout.gap_s);
        children.InsertAtTop(&button)?;
        drawn.push(label);
    }
    Ok(drawn)
}

/// A heading (semibold, primary) or hint (caption, quaternary) line of a centred message.
pub(super) fn message_line(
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
pub(super) fn centre(drawn: &Drawn, width: f32, y: f32) -> Result<()> {
    let ink = drawn.visual.Size()?.X - 2.0 * drawn.inset as f32;
    drawn.place(((width - ink) / 2.0).round(), y)
}

/// A text pill (ui-components B.4 Pills): white with dark ink when focused, white 10 % with a 60 % label at rest.
pub(super) fn pill(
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

/// The open A–Z column's visuals.
struct Column {
    chip: windows::UI::Composition::SpriteVisual,
    entries: Vec<Entry>,
}

/// One A–Z entry: drawn at the highlight's size, scaled to its own; redrawn only when its ink or weight changes.
struct Entry {
    visual: ContainerVisual,
    style: Option<(u32, bool)>,
    _drawn: Option<Drawn>,
}

/// What focus the host was last told about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Told {
    /// A card (or `None`: a Retry), and whether it is the footer's.
    Body(Option<usize>, bool),
    Control(usize),
    Letter(usize),
    Above,
    Person(usize),
    Request(usize),
}

/// A header control as a B.4 selector pill: white 10 % (20 % when active) at pill height,
/// glyph, label, a quieter detail and a count badge inside M padding, S apart; focus draws the cursor line inside it.
/// The label is bright when the pill is active or focused, white 60 % otherwise.
/// A pill's height and corner radius in epx (ui-tokens `pill_height`, `tab_radius`).
fn pill_size(layout: &Layout) -> (f32, f32) {
    let unit = layout.platform.height / 270.0;
    let snap = |x: f32| (x / layout.platform.step + 0.001).floor() * layout.platform.step;
    (snap(14.0 * unit), snap(7.0 * unit))
}

/// The button that empties Search's field, as wide as it is high: its visual, its icon and its width in pixels at rest.
/// With focus it is a little larger, around the same centre.
fn clear_button(
    gfx: &Graphics,
    layout: &Layout,
    scale: f32,
    focused: bool,
) -> Result<(ContainerVisual, Drawn, f32)> {
    let (height, radius) = pill_size(layout);
    let width = (height * scale).round();
    let lift = if focused { CLEAR_LIFT } else { 1.0 };
    let (side, radius) = (width * lift, (radius * scale).round() * lift);
    let inset = (width - side) / 2.0;
    let button = gfx.compositor.CreateContainerVisual()?;
    let children = button.Children()?;
    // The focused look lies over the one at rest, each a fill inside its line.
    let looks = [
        (CLEAR_REST, CLEAR_REST_EDGE, 1.0),
        (CLEAR_FOCUSED, CLEAR_FOCUSED_EDGE, 3.0),
    ];
    for (fill, edge, line) in looks.into_iter().take(1 + usize::from(focused)) {
        let line = (line * scale).round().max(1.0) * lift;
        let inner = side - 2.0 * line;
        let fill = gfx.fill(fill, inner, inner)?;
        fill.SetClip(&gfx.rounded_clip(inner, inner, radius - line)?)?;
        fill.SetOffset(point(inset + line, inset + line))?;
        children.InsertAtTop(&fill)?;
        let edge = gfx.outline_in(edge, side, side, radius, line)?;
        edge.SetOffset(point(inset, inset))?;
        children.InsertAtTop(&edge)?;
    }
    let ink = if focused {
        CLEAR_FOCUSED_INK
    } else {
        CLEAR_REST_INK
    };
    let size = CLEAR_ICON * scale * lift;
    let icon = gfx.path_fill(CLOSE, size, ink)?;
    icon.place((width - size) / 2.0, (width - size) / 2.0)?;
    children.InsertAtTop(&icon.visual)?;
    Ok((button, icon, width))
}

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
    let (height, radius) = pill_size(layout);
    let (height, radius) = (px(height), px(radius));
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
pub(super) struct Sweep {
    pub(super) clock: windows::UI::Composition::CompositionPropertySet,
    brush: windows::UI::Composition::CompositionLinearGradientBrush,
    width: f32,
}

impl Sweep {
    pub(super) fn new(gfx: &Graphics, window: f32) -> Result<Self> {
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
    pub(super) fn tile(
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
