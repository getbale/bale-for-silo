//! The Detail page (ui-pages.md B.1, behavior-spec.md "Detail (movie)"), first stage: the landing's hero for the title
//! (backdrop, logo slot, metadata line, synopsis, details line), the action row, and the sections as rails of cards
//! (Cast as circles with name and role, the others as posters or wide cards). The page slides as [`Detail`] says
//! (PM-Detail-Scroll); the backdrop stays. The host keeps the server calls, the artwork cache, the reader, the
//! player and Back.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

use windows::UI::Composition::{
    CompositionScopedBatch, Compositor, ContainerVisual, InsetClip, Visual,
};
use windows_core::{Interface, Result};
use windows_numerics::Vector2;

use super::card::{CardView, Rings};
use super::gfx::{Drawn, EdgeFade, Fade, Graphics, point};
use super::grid::{Sweep, draw_error};
use super::landing::{Hero, Mark, Part, backdrop_layers, hero_items, hero_text, title};
use super::motion::Motion;
use super::pictures::{Fit, Loader, Pixels, UploadBudget};
use super::rows::Fading;
use super::system::{GpuMemory, Memory, UiThread};
use super::text::{Font, Text};
use crate::art::TitleArtLook;
use crate::card::BadgeStyle;
use crate::detail::{Detail, Move, Section as ModelSection, Zone};
use crate::detail_page::LogoDecode;
pub use crate::detail_page::{SeasonTab, Section, SectionCard, SectionShape, TitleArtKeys};
use crate::icon::Icon;
use crate::input::Action;
use crate::layout::{Layout, Slots, XBOX, color, scale_for, timing};
use crate::log;
use crate::trueline::{CardParts, Item, Rect, Screen, push_card};

/// What an action does; the host names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionKind {
    Play,
    Restart,
    Trailer,
    /// Watchlist, its state shown by the icon (plus, or check when on the list).
    Watchlist {
        on: bool,
    },
    More,
    /// Request Detail (ui-pages B.2 item 11): Request, white and labelled.
    Request,
    /// Request while it sends: the same white button, "Requesting…"; it takes no input.
    Requesting,
    /// Request after an ended request.
    RequestAgain,
    /// Open in Library: the title's Detail page.
    OpenInLibrary,
    /// A request in progress: the status pill, icon and long label in the rest fill. Information: it takes no focus.
    Status {
        icon: Icon,
    },
    /// Cancel request: rest fill, always labelled.
    Cancel,
    /// Notify me when available / Stop notifying me (`on`): rest fill, always labelled.
    Follow {
        on: bool,
    },
    /// "Audiobooks coming soon" in Play's place (ui-pages B.1, decisions #41): white and labelled, no icon, no
    /// progress tint or time left; it takes focus, and Select does nothing.
    ComingSoon,
}

impl ActionKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Play => "play",
            Self::Restart => "restart",
            Self::Trailer => "trailer",
            Self::Watchlist { .. } => "watchlist",
            Self::More => "more",
            Self::Request => "request",
            Self::Requesting => "requesting",
            Self::RequestAgain => "request-again",
            Self::OpenInLibrary => "open",
            Self::Status { .. } => "status",
            Self::Cancel => "cancel",
            Self::Follow { .. } => "follow",
            Self::ComingSoon => "coming-soon",
        }
    }

    /// The button's icon; none for the coming-soon pill.
    fn icon(self) -> Option<Icon> {
        Some(match self {
            Self::Play => Icon::Play,
            Self::Restart | Self::RequestAgain => Icon::RotateCcw,
            Self::Trailer => Icon::SquarePlay,
            Self::Watchlist { on: false } | Self::Request | Self::Requesting => Icon::Plus,
            Self::Watchlist { on: true } => Icon::Check,
            Self::More => Icon::Ellipsis,
            Self::OpenInLibrary => Icon::Film,
            Self::Status { icon } => icon,
            Self::Cancel => Icon::X,
            Self::Follow { on: false } => Icon::Bell,
            Self::Follow { on: true } => Icon::BellOff,
            Self::ComingSoon => return None,
        })
    }

    /// The white, labelled first place (Play, and Request Detail's actions).
    pub fn white(self) -> bool {
        matches!(
            self,
            Self::Play
                | Self::Request
                | Self::Requesting
                | Self::RequestAgain
                | Self::OpenInLibrary
                | Self::ComingSoon
        )
    }

    /// Labelled at rest, not a circle (ui-pages B.2 item 11: Request Detail's actions always read).
    pub fn labelled(self) -> bool {
        self.white()
            || matches!(
                self,
                Self::Status { .. } | Self::Cancel | Self::Follow { .. }
            )
    }

    /// Takes focus (the status pill does not).
    pub fn focusable(self) -> bool {
        !matches!(self, Self::Status { .. })
    }
}

/// How many actions at the row's start take no focus (the status pill): the model's action `i` is the row's `i + lead`.
pub fn lead(actions: &[ActionItem]) -> usize {
    actions.iter().take_while(|a| !a.kind.focusable()).count()
}

/// One button of the action row (B.1 "Action row").
#[derive(Clone, Debug, PartialEq)]
pub struct ActionItem {
    pub kind: ActionKind,
    /// Play's label (Play, Resume, Play S1:E2), or the label a secondary action shows while it has focus; also its
    /// accessible name.
    pub label: String,
    /// Resume's time left, in secondary ink after the label.
    pub detail: Option<String>,
    /// Resume's watched share (0 to 1): the tint inside the white button.
    pub progress: Option<f32>,
}

/// Everything the page shows of a title.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub hero: Hero,
    pub actions: Vec<ActionItem>,
    pub sections: Vec<Section>,
    pub badges: Option<BadgeStyle>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Loading,
    Content,
    Error { message: String, button: String },
}

/// What the page tells its host.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// An action was chosen (its index and kind).
    Action { index: usize, kind: &'static str },
    /// A card was chosen.
    Card {
        section: usize,
        column: usize,
        id: String,
    },
    /// Select on the synopsis: the host opens its reader (PM-Movie-2).
    Synopsis,
    /// The pictures wanted now, nearest first.
    WantPictures(Vec<String>),
    /// Focus moved: `first` -2 the synopsis, -1 action `second`, -3 the state's button, -4 season tab `second`, -5
    /// nothing on the page takes focus (the host's back bar does), else card (first, second).
    Focus {
        first: i32,
        second: i32,
        name: String,
    },
    /// The error's button.
    Button,
}

#[derive(Clone, Debug, PartialEq)]
enum Target {
    Card(usize, usize),
    Backdrop(String),
    Logo(String),
}

/// Where focus is, and what is held.
#[derive(Clone, Debug)]
pub struct Where {
    pub state: String,
    pub zone: String,
    pub action: usize,
    pub section: usize,
    pub column: usize,
    pub sections: usize,
    pub realised_cards: usize,
    pub pictures_shown: usize,
    pub pending: usize,
    pub files: usize,
    pub wanted: usize,
}

/// A cast card: the circle with its photo, the name and the role centred under it in the slot's width.
struct CastCard {
    visual: ContainerVisual,
    art: ContainerVisual,
    picture: Option<Drawn>,
    name: Drawn,
    role: Option<Drawn>,
    request: Option<u64>,
}

enum CardKind {
    Media(CardView),
    Cast(CastCard),
}

impl CardKind {
    fn visual(&self) -> &ContainerVisual {
        match self {
            Self::Media(card) => &card.visual,
            Self::Cast(card) => &card.visual,
        }
    }

    fn has_picture(&self) -> bool {
        match self {
            Self::Media(card) => card.has_picture(),
            Self::Cast(card) => card.picture.is_some(),
        }
    }

    fn request(&self) -> Option<u64> {
        match self {
            Self::Media(card) => card.request,
            Self::Cast(card) => card.request,
        }
    }

    fn set_request(&mut self, id: Option<u64>) {
        match self {
            Self::Media(card) => card.request = id,
            Self::Cast(card) => card.request = id,
        }
    }
}

struct SectionView {
    visual: ContainerVisual,
    strip: ContainerVisual,
    rings: Rings,
    heading: Drawn,
    count: Option<Drawn>,
    cards: BTreeMap<usize, CardKind>,
    focused: Option<usize>,
    /// The facts block's focus highlight (one stop), and its rows' drawings.
    glow: Option<Sprite>,
    _facts: Vec<Drawn>,
    /// The episodes' season tabs, in place of the heading.
    tabs: Option<TabRow>,
    /// The skeleton cards' light (PM-Series-6), while there are any.
    _sweep: Option<windows::UI::Composition::CompositionPropertySet>,
}

/// The season tab row (ui-components B.4 Season tabs): the pills from the content edge, scrolled only to keep the
/// focused (else the selected) one whole inside the content edges.
struct TabRow {
    row: ContainerVisual,
    /// Each pill's left and width in pixels, unscrolled.
    boxes: Vec<(f32, f32)>,
    /// What the pills show: (focused, selected); None before the first draw.
    state: Option<(Option<usize>, usize)>,
    scroll: f32,
    _drawn: Vec<Drawn>,
}

/// One drawn button of the action row, its box in pixels in the page.
struct ActionView {
    rect: [f32; 4],
    icon: Option<[f32; 4]>,
    label: Option<[f32; 4]>,
    /// The label's first capital and first plain small letter (Trueline's `capital` and `low`).
    letters: Option<([f32; 4], [f32; 4])>,
    _drawn: Vec<Drawn>,
}

struct Scene {
    layout: Layout,
    scale: f32,
    backdrop: Fading,
    backdrop_shown: Option<String>,
    /// Everything that slides: the hero's text, the actions and the sections.
    page: ContainerVisual,
    logo: ContainerVisual,
    logo_drawn: Vec<Drawn>,
    logo_shown: Option<Option<String>>,
    text: ContainerVisual,
    text_drawn: Vec<Drawn>,
    glow: ContainerVisual,
    actions: ContainerVisual,
    action_views: Vec<ActionView>,
    action_ring: Option<[f32; 4]>,
    sections: ContainerVisual,
    views: BTreeMap<usize, SectionView>,
    _clip: InsetClip,
    _edges: Vec<EdgeFade>,
    overlay: ContainerVisual,
    _overlay: Vec<Drawn>,
    sweep: Option<windows::UI::Composition::CompositionPropertySet>,
    hero_marks: Vec<Mark>,
    logo_marks: Vec<Mark>,
    logo_request: LogoDecode,
    backdrop_request: Option<(u64, String)>,
}

pub struct DetailView {
    gfx: Graphics,
    motion: Motion,
    loader: Loader,
    ui: UiThread,
    events: Arc<dyn Fn(Event) + Send + Sync>,
    page: Page,
    state: State,
    model: Detail,
    active: bool,
    root: ContainerVisual,
    window: (f32, f32),
    scene: Option<Scene>,
    files: HashMap<String, Option<PathBuf>>,
    disk_hits: BTreeSet<String>,
    requests: HashMap<u64, Target>,
    wanted: Vec<String>,
    told: Option<(i32, i32)>,
    // The token lives exactly as long as the current slide, even across page replacement.
    move_batch: Option<(CompositionScopedBatch, Arc<()>)>,
    rebuilding: bool,
}

super::slot::page_slot!(DetailView);

// The host owns the root through the outgoing fade. Drop the loader and scene normally,
// leaving the compositor's references intact until the host detaches the root.

fn slots(layout: &Layout, shape: SectionShape) -> &Slots {
    match shape {
        SectionShape::Poster | SectionShape::Facts => &layout.poster,
        SectionShape::Wide => &layout.wide,
        SectionShape::Cast => &layout.cast,
    }
}

/// A section's height from its heading to the end of its captions (cast: the role line too), or of its last fact.
fn section_height(gfx: &Graphics, layout: &Layout, section: &Section) -> f32 {
    match section.shape {
        SectionShape::Facts => {
            let rows: f32 = section
                .facts
                .iter()
                .map(|(label, value)| fact_row(gfx, layout, label, value))
                .sum();
            layout.heading.line + layout.gap_m + rows
        }
        SectionShape::Cast => layout.row_height(&layout.cast) + layout.caption.line,
        shape => {
            layout.row_height(slots(layout, shape)) - layout.heading_to_art
                + art_top(layout, section)
        }
    }
}

/// From a section's top to its cards: the heading and the gap M, or the season tabs and the gap M (tokens
/// `rows.episodes`).
fn art_top(layout: &Layout, section: &Section) -> f32 {
    if section.tabs.is_empty() {
        layout.heading_to_art
    } else {
        tab_height(layout) + layout.gap_m
    }
}

/// Tokens `tab_height`: 14u.
fn tab_height(layout: &Layout) -> f32 {
    let unit = layout.platform.height / 270.0;
    (14.0 * unit / layout.platform.step + 0.001).floor() * layout.platform.step
}

/// The Details facts (DetailPage.xaml's Details list, Skyline SkylineDetailFact*): each row a label column (caption,
/// bold, upper case, spaced, white 70 %) and the value (body, primary), both wrapping, the gap S above and below,
/// a hairline between rows; the list half the content wide.
const FACT_LABEL_WIDTH: f32 = 140.0;
const FACT_LABEL_SPACING: f32 = 0.071;
const FACT_LABEL_INK: f32 = 0.7;
type Sprite = windows::UI::Composition::SpriteVisual;

const FACT_LINES: u32 = 4;

fn fact_value_width(layout: &Layout) -> f32 {
    layout.synopsis_width - FACT_LABEL_WIDTH - layout.gap_m
}

fn fact_texts<'a>(
    layout: &Layout,
    scale: f32,
    label: &'a str,
    value: &'a str,
) -> (Text<'a>, Text<'a>) {
    let label_text = Text {
        text: label,
        font: Font::Bold,
        size: layout.caption.size * scale,
        line: (layout.caption.line * scale).round(),
        color: color::with_alpha(color::PRIMARY, FACT_LABEL_INK),
        max_width: (FACT_LABEL_WIDTH * scale).round(),
        max_lines: FACT_LINES,
        spacing: layout.caption.size * scale * FACT_LABEL_SPACING,
    };
    let value_text = Text {
        text: value,
        font: Font::Regular,
        size: layout.body.size * scale,
        line: (layout.body.line * scale).round(),
        color: color::PRIMARY,
        max_width: (fact_value_width(layout) * scale).round(),
        max_lines: FACT_LINES,
        spacing: 0.0,
    };
    (label_text, value_text)
}

/// One fact row's height, in epx: its taller column and the gap S above and below.
fn fact_row(gfx: &Graphics, layout: &Layout, label: &str, value: &str) -> f32 {
    let upper = label.to_uppercase();
    let (l, v) = fact_texts(layout, 1.0, &upper, value);
    let lines = |t: &Text| gfx.text_height(t).unwrap_or(t.line);
    lines(&l).max(lines(&v)) + 2.0 * layout.gap_s
}

impl DetailView {
    /// `window`: its size in physical pixels. The page starts with its skeleton.
    pub fn new(
        compositor: &Compositor,
        root: &ContainerVisual,
        window: (f32, f32),
        fonts: &std::path::Path,
        ui: UiThread,
        events: Arc<dyn Fn(Event) + Send + Sync>,
    ) -> Result<Self> {
        let notify = ui.clone();
        let loader = Loader::new(move || {
            notify.post_idle(|| {
                with("pictures", DetailView::show_pictures);
            });
        })
        .map_err(|error| {
            windows_core::Error::new(windows::Win32::Foundation::E_FAIL, error.to_string())
        })?;
        let layout = Layout::new(XBOX);
        let mut view = Self {
            gfx: Graphics::new(compositor, fonts)?,
            motion: Motion::new(compositor)?,
            loader,
            ui,
            events,
            page: Page::default(),
            state: State::Loading,
            model: Detail::new(
                layout.safe_bottom - layout.first_row_line,
                layout.first_row_line - layout.logo.top,
            ),
            active: true,
            root: root.clone(),
            window,
            scene: None,
            files: HashMap::new(),
            disk_hits: BTreeSet::new(),
            requests: HashMap::new(),
            wanted: Vec::new(),
            told: None,
            move_batch: None,
            rebuilding: false,
        };
        view.build()?;
        Ok(view)
    }

    /// Handles a key: what it did.
    pub fn input(&mut self, action: Action) -> Result<Move> {
        if self.state != State::Content {
            return Ok(match (&self.state, action) {
                (_, Action::Back) => Move::Back,
                (State::Error { .. }, Action::Select) => {
                    self.send(Event::Button);
                    Move::Nothing
                }
                _ => Move::Nothing,
            });
        }
        let moved = self.model.apply(action);
        match moved {
            Move::Moved => self.refresh(true)?,
            Move::Synopsis => self.send(Event::Synopsis),
            Move::Action(index) => {
                let index = index + lead(&self.page.actions);
                if let Some(item) = self.page.actions.get(index).filter(|item| {
                    !matches!(item.kind, ActionKind::Requesting | ActionKind::ComingSoon)
                }) {
                    self.send(Event::Action {
                        index,
                        kind: item.kind.name(),
                    });
                }
            }
            Move::Card(section, column) => {
                if let Some(card) = self
                    .page
                    .sections
                    .get(section)
                    .and_then(|s| s.cards.get(column))
                {
                    let id = card.id.clone();
                    log::write(&format!("detail selected {section}/{column}"));
                    self.pulse(section, column)?;
                    self.send(Event::Card {
                        section,
                        column,
                        id,
                    });
                }
            }
            _ => {}
        }
        Ok(moved)
    }

    /// The title's page. Focus stays where it was when the same parts are there (a section whose card count is
    /// unchanged keeps its card); `focus`: a card to put focus on (a return), else none.
    pub fn set_page(&mut self, page: Page, focus: Option<(usize, usize)>) -> Result<()> {
        let layout = Layout::new(XBOX);
        self.model.set_synopsis(!page.hero.synopsis.is_empty());
        self.model
            .set_actions(page.actions.len() - lead(&page.actions));
        let sections: Vec<ModelSection> = page
            .sections
            .iter()
            .map(|s| ModelSection {
                slots: if s.shape == SectionShape::Facts {
                    1
                } else {
                    slots(&layout, s.shape).count
                },
                count: s.stops(),
                height: section_height(&self.gfx, &layout, s),
                gap: layout.gap_l,
                block: s.shape == SectionShape::Facts,
                tabs: s.tabs.len(),
                selected: s.selected,
                seasons: s
                    .cards
                    .iter()
                    .map(|c| c.season.unwrap_or(s.selected))
                    .collect(),
            })
            .collect();
        self.model.set_sections(&sections);
        for (index, s) in page.sections.iter().enumerate() {
            if let Some(column) = s.remember {
                self.model.remember(index, column, s.remember_slot);
            }
        }
        if let Some((section, column)) = focus {
            self.model.focus_card(section, column);
        }
        self.model.settle();
        let first = self.state != State::Content;
        let hero_changed = first || self.page.hero != page.hero;
        self.retain_sections(&page)?;
        self.page = page;
        self.state = State::Content;
        self.told = None;
        if first {
            self.show_overlay()?;
        }
        if hero_changed {
            self.show_hero()?;
            log::write(&format!("detail hero shown restore {focus:?}"));
        }
        self.refresh(false)
    }

    /// The hero and the action row alone (a series' focused episode: its text and "Play S01E02"), the sections kept as
    /// they are.
    pub fn set_top(&mut self, hero: Hero, actions: Vec<ActionItem>) -> Result<()> {
        if self.state != State::Content {
            return Ok(());
        }
        let focused_action = (self.model.zone() == Zone::Actions)
            .then(|| {
                self.page
                    .actions
                    .get(lead(&self.page.actions) + self.model.action())
            })
            .flatten()
            .map(|action| action.kind);
        self.model.set_synopsis(!hero.synopsis.is_empty());
        self.model.set_actions(actions.len() - lead(&actions));
        if let Some(kind) = focused_action
            && let Some(index) = actions
                .iter()
                .skip(lead(&actions))
                .position(|a| a.kind == kind)
        {
            self.model.focus_action(index);
        }
        self.model.settle();
        let text_changed = hero != self.page.hero;
        self.page.hero = hero;
        self.page.actions = actions;
        self.told = None;
        if text_changed {
            self.show_hero()?;
        }
        self.refresh(true)
    }

    pub fn set_state(&mut self, state: State) -> Result<()> {
        if state == self.state {
            return Ok(());
        }
        self.state = state;
        self.told = None;
        if self.state != State::Content {
            self.page = Page::default();
            self.model.set_sections(&[]);
            self.model.set_actions(0);
            self.model.set_synopsis(false);
            self.drop_sections()?;
            self.show_hero()?;
        }
        self.show_overlay()?;
        self.refresh(false)
    }

    pub fn picture(&mut self, key: &str, path: Option<PathBuf>, cached: bool) -> Result<()> {
        if !self.wanted.iter().any(|k| k == key) {
            return Ok(());
        }
        // Repeated deliveries of a wanted key must not turn an in-flight download into a disk hit.
        if cached && !self.files.contains_key(key) {
            self.disk_hits.insert(key.to_owned());
        }
        self.files.insert(key.to_owned(), path);
        self.request_pictures()
    }

    /// Focus on action `index` of the row (the status pill takes none).
    pub fn focus_action(&mut self, index: usize) -> Result<()> {
        let Some(index) = index.checked_sub(lead(&self.page.actions)) else {
            return Ok(());
        };
        if self.model.focus_action(index) {
            self.refresh(false)?;
        }
        Ok(())
    }

    pub fn focus_card(&mut self, section: usize, column: usize) -> Result<()> {
        if self.model.focus_card(section, column) {
            self.refresh(false)?;
        }
        Ok(())
    }

    pub fn set_active(&mut self, active: bool) -> Result<()> {
        if active == self.active {
            return Ok(());
        }
        self.active = active;
        if matches!(self.state, State::Error { .. }) {
            // The error's button is drawn with the focus look only while the page has focus (ST-2).
            self.show_overlay()?;
        }
        self.refresh(false)
    }

    pub fn resize(&mut self, window: (f32, f32)) -> Result<()> {
        if window == self.window {
            return Ok(());
        }
        self.window = window;
        self.build()
    }

    pub fn set_accent(&mut self, argb: u32) -> Result<()> {
        if self.gfx.accent.set(argb) {
            self.build()?;
        }
        Ok(())
    }

    pub fn rebuild(&mut self) -> Result<()> {
        self.rebuilding = false;
        self.clear()?;
        self.gfx.recreate_device()?;
        self.build()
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

    pub fn place(&self) -> Where {
        let scene = self.scene.as_ref();
        let cards = || {
            scene
                .into_iter()
                .flat_map(|s| s.views.values())
                .flat_map(|v| v.cards.values())
        };
        Where {
            state: match self.state {
                State::Loading => "loading",
                State::Content => "content",
                State::Error { .. } => "error",
            }
            .to_owned(),
            zone: format!("{:?}", self.model.zone()).to_lowercase(),
            action: self.model.action() + lead(&self.page.actions),
            section: self.model.row(),
            column: self.model.card().map_or(0, |c| c.1),
            sections: self.page.sections.len(),
            realised_cards: cards().count(),
            pictures_shown: cards().filter(|c| c.has_picture()).count(),
            pending: self.requests.len(),
            files: self.files.values().filter(|f| f.is_some()).count(),
            wanted: self.wanted.len(),
        }
    }

    fn recover(&mut self) {
        if !self.rebuilding && self.gfx.is_lost() {
            log::write("graphics device lost: rebuilding the detail page");
            self.rebuilding = true;
            self.ui.post_idle(|| {
                with("rebuild", DetailView::rebuild);
            });
        }
    }

    fn send(&self, event: Event) {
        let events = self.events.clone();
        self.ui.post(move || events(event));
    }

    fn clear(&mut self) -> Result<()> {
        for id in std::mem::take(&mut self.requests).into_keys() {
            self.loader.cancel(id);
        }
        self.move_batch = None;
        self.root.Children()?.RemoveAll()?;
        self.scene = None;
        Ok(())
    }

    fn retain_sections(&mut self, page: &Page) -> Result<()> {
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        let mut keep = crate::detail_page::retained_sections(&self.page.sections, &page.sections);
        if self.page.badges != page.badges {
            for (section, index) in self.page.sections.iter().zip(&mut keep) {
                if matches!(section.shape, SectionShape::Wide | SectionShape::Poster) {
                    *index = None;
                }
            }
        }
        for (old, view) in std::mem::take(&mut scene.views) {
            if let Some(new) = keep[old] {
                scene.views.insert(new, view);
            } else {
                scene.sections.Children()?.Remove(&view.visual)?;
            }
        }
        self.requests.retain(|&id, target| {
            if let Target::Card(section, _) = target {
                let Some(new) = keep[*section] else {
                    self.loader.cancel(id);
                    return false;
                };
                *section = new;
            }
            true
        });
        log::write(&format!(
            "detail sections kept {} of {}",
            scene.views.len(),
            page.sections.len()
        ));
        Ok(())
    }

    fn drop_sections(&mut self) -> Result<()> {
        let cards: Vec<u64> = self
            .requests
            .iter()
            .filter(|(_, target)| matches!(target, Target::Card(..)))
            .map(|(&id, _)| id)
            .collect();
        for id in cards {
            self.loader.cancel(id);
            self.requests.remove(&id);
        }
        if let Some(scene) = &mut self.scene {
            scene.sections.Children()?.RemoveAll()?;
            scene.views.clear();
        }
        Ok(())
    }

    fn build(&mut self) -> Result<()> {
        log::write(&format!("detail scene built {:?}", self.window));
        self.clear()?;
        let layout = Layout::new(XBOX);
        let scale = scale_for(self.window, &XBOX);
        let px = |epx: f32| (epx * scale).round();
        let compositor = self.gfx.compositor.clone();
        let (width, height) = self.window;
        let root = self.root.Children()?;
        root.InsertAtTop(&self.gfx.fill(color::PAGE, width, height)?)?;
        let backdrop = backdrop_layers(&self.gfx, &layout, scale, &root)?;

        // §2.3 rule 4: the page is drawn directly between the safe edges, to the safe bottom; in the side margins a
        // picture of it through the edge fade.
        let bottom = px(layout.safe_bottom).min(height);
        let (left, right) = (px(layout.safe_left), px(layout.safe_right));
        let clip_host = compositor.CreateContainerVisual()?;
        clip_host.SetSize(Vector2 {
            X: width,
            Y: height,
        })?;
        // ui-components "Back bar": content scrolling under the bar fades out between the bar's bottom and the logo's
        // top, so at rest nothing is faded; the backdrop stays still.
        let (fade_top, fade_bottom) = (px(layout.bar_top + layout.bar_height), px(layout.logo.top));
        let clip = compositor.CreateInsetClipWithInsets(
            left,
            fade_bottom,
            width - right,
            height - bottom,
        )?;
        clip_host.SetClip(&clip)?;
        let host = compositor.CreateContainerVisual()?;
        let page = compositor.CreateContainerVisual()?;
        host.Children()?.InsertAtTop(&page)?;
        clip_host.Children()?.InsertAtTop(&host)?;
        root.InsertAtTop(&clip_host)?;
        let mut edges = Vec::new();
        for (from, to, fade) in [(0.0, left, Fade::ToRight), (right, width, Fade::ToLeft)] {
            let size = Vector2 {
                X: to - from,
                Y: bottom - fade_bottom,
            };
            let edge = self
                .gfx
                .edge_fade(&host.cast()?, point(from, fade_bottom), size, fade)?;
            root.InsertAtTop(&edge.visual)?;
            edges.push(edge);
        }
        let size = Vector2 {
            X: right - left,
            Y: fade_bottom - fade_top,
        };
        let top = self
            .gfx
            .edge_fade(&host.cast()?, point(left, fade_top), size, Fade::Down)?;
        root.InsertAtTop(&top.visual)?;
        edges.push(top);
        let layer = || compositor.CreateContainerVisual();
        let (logo, glow, text, actions, sections) =
            (layer()?, layer()?, layer()?, layer()?, layer()?);
        for visual in [&logo, &glow, &text, &actions, &sections] {
            page.Children()?.InsertAtTop(visual)?;
        }
        // B.1: a rail leaving upward slides under the first-row line and is clipped there, never over the actions.
        // In page coordinates, so the line moves with the page when a large block scrolls it (the rail it follows
        // stays on the line; only hidden rails are above it).
        sections.SetSize(Vector2 { X: width, Y: 1.0e6 })?;
        sections.SetClip(&compositor.CreateInsetClipWithInsets(
            0.0,
            px(layout.first_row_line),
            0.0,
            0.0,
        )?)?;
        let overlay = layer()?;
        root.InsertAtTop(&overlay)?;
        self.scene = Some(Scene {
            layout,
            scale,
            backdrop,
            backdrop_shown: None,
            page,
            logo,
            logo_drawn: Vec::new(),
            logo_shown: None,
            text,
            text_drawn: Vec::new(),
            glow,
            actions,
            action_views: Vec::new(),
            action_ring: None,
            sections,
            views: BTreeMap::new(),
            _clip: clip,
            _edges: edges,
            overlay,
            _overlay: Vec::new(),
            sweep: None,
            hero_marks: Vec::new(),
            logo_marks: Vec::new(),
            logo_request: LogoDecode::Idle,
            backdrop_request: None,
        });
        self.show_overlay()?;
        self.show_hero()?;
        self.refresh(false)
    }

    /// The skeleton, or the error and its button.
    fn show_overlay(&mut self) -> Result<()> {
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        let (layout, scale) = (scene.layout, scene.scale);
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
                // The info box's lines, the action row and the first section, in their final places.
                let sweep = Sweep::new(gfx, width)?;
                let line = layout.body.size;
                let lift = (layout.body.line - line) / 2.0;
                let left = layout.content_left;
                let mut shapes = vec![
                    (
                        left,
                        layout.logo.bottom - layout.logo.height() / 2.0,
                        layout.logo_width / 2.0,
                        layout.logo.height() / 2.0,
                        line / 2.0,
                    ),
                    (
                        left,
                        layout.metadata.top + lift,
                        layout.synopsis_width / 2.0,
                        line,
                        line / 2.0,
                    ),
                    (
                        left,
                        layout.synopsis.top + lift,
                        layout.synopsis_width,
                        line,
                        line / 2.0,
                    ),
                    (
                        left,
                        layout.synopsis.top + layout.body.line + lift,
                        layout.synopsis_width * 0.75,
                        line,
                        line / 2.0,
                    ),
                    (
                        left,
                        layout.details.top + lift,
                        layout.synopsis_width / 3.0,
                        line,
                        line / 2.0,
                    ),
                ];
                let h = layout.button_height;
                let mut x = left;
                for w in [h * 3.0, h, h, h] {
                    shapes.push((x, layout.buttons.top, w, h, h / 2.0));
                    x += w + layout.gap_s;
                }
                let top = layout.first_row_line;
                let heading = (layout.heading.line - layout.heading.size) / 2.0;
                shapes.push((
                    left,
                    top + heading,
                    layout.synopsis_width / 3.0,
                    layout.heading.size,
                    layout.heading.size / 2.0,
                ));
                let cast = layout.cast;
                for column in 0..cast.count {
                    let x = cast.left + column as f32 * cast.pitch;
                    shapes.push((
                        x,
                        top + layout.heading_to_art,
                        cast.width,
                        cast.height,
                        cast.radius,
                    ));
                }
                for (x, y, w, h, radius) in shapes {
                    let tile = sweep.tile(gfx, (px(x), px(y)), (px(w), px(h)), px(radius))?;
                    children.InsertAtTop(&tile)?;
                }
                scene.sweep = Some(sweep.clock);
            }
            State::Error { message, button } => {
                scene._overlay = draw_error(
                    gfx,
                    &children,
                    (width, ((height - px(layout.heading.line)) / 2.0).round()),
                    (&layout, scale),
                    message,
                    self.active.then_some(0),
                    [button.as_str()],
                )?;
            }
        }
        Ok(())
    }

    /// The hero for the title: the logo slot (its title until the logo is here), the text, and their pictures.
    fn show_hero(&mut self) -> Result<()> {
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        let (layout, scale) = (scene.layout, scene.scale);
        let hero = &self.page.hero;
        scene.text.Children()?.RemoveAll()?;
        scene.text_drawn.clear();
        scene.hero_marks.clear();
        if self.state == State::Content {
            let mut marks = Vec::new();
            let drawn = hero_text(&self.gfx, &layout, scale, hero, &mut marks)?;
            for item in &drawn {
                scene.text.Children()?.InsertAtTop(&item.visual)?;
            }
            scene.text_drawn = drawn;
            scene.hero_marks = marks;
        }
        if self.state != State::Content || hero.backdrop.is_none() {
            scene.backdrop.clear()?;
            scene.backdrop_shown = None;
        }
        // A new episode can have different title text in the same slot.
        if scene.logo_shown == Some(None) {
            scene.logo_shown = None;
            scene.logo.Children()?.RemoveAll()?;
            scene.logo_marks.clear();
            scene.logo_drawn.clear();
        }
        self.show_logo_slot()
    }

    fn show_logo_slot(&mut self) -> Result<()> {
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        let (layout, scale) = (scene.layout, scene.scale);
        let hero = &self.page.hero;
        // The logo slot: the logo once decoded; the title while there is none or it failed.
        let failed = hero.logo.as_ref().is_some_and(|key| {
            matches!(self.files.get(key), Some(None))
                || matches!(&scene.logo_request, LogoDecode::Failed(k) if k == key)
        });
        let wants_title = self.state == State::Content && (hero.logo.is_none() || failed);
        let showing_title = scene.logo_shown == Some(None);
        if wants_title && !showing_title {
            let mut marks = Vec::new();
            let drawn = title(&self.gfx, &layout, scale, hero, &mut marks)?;
            scene.logo.Children()?.RemoveAll()?;
            for item in &drawn {
                scene.logo.Children()?.InsertAtTop(&item.visual)?;
            }
            scene.logo_drawn = drawn;
            scene.logo_marks = marks;
            scene.logo_shown = Some(None);
        } else if self.state != State::Content
            || (!wants_title
                && scene
                    .logo_shown
                    .as_ref()
                    .is_some_and(|shown| shown.as_ref() != hero.logo.as_ref()))
        {
            scene.logo.Children()?.RemoveAll()?;
            scene.logo_drawn.clear();
            scene.logo_marks.clear();
            scene.logo_shown = None;
        }
        Ok(())
    }

    /// The action row (B.1 "Action row"): Play white and labelled; the others circles, the focused one expanded into
    /// a labelled pill; the row laid out from Play, the ring on the focused button.
    fn show_actions(&mut self) -> Result<()> {
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        let (layout, scale) = (scene.layout, scene.scale);
        let px = |epx: f32| (epx * scale).round();
        let gfx = &self.gfx;
        let children = scene.actions.Children()?;
        children.RemoveAll()?;
        scene.action_views.clear();
        scene.action_ring = None;
        let first = lead(&self.page.actions);
        let expanded = self.model.expanded().map(|index| index + first);
        let focused = expanded.filter(|_| self.active);
        let (h, icon_side, pad, gap) = (
            px(layout.button_height),
            px(layout.button_icon),
            px(layout.button_pad),
            px(layout.gap_s),
        );
        let top = px(layout.buttons.top);
        let lift = px(layout.label_lift);
        let mut x = px(layout.content_left);
        for (index, item) in self.page.actions.iter().enumerate() {
            let play = item.kind == ActionKind::Play;
            let (white, labelled) = (item.kind.white(), item.kind.labelled());
            let ink = if white {
                color::FILL_FOCUSED_TEXT
            } else {
                color::PRIMARY
            };
            let max_width = px(layout.content_right - layout.content_left);
            let label_text = |text, color, font| {
                one_line(text, font, layout.body.size * scale, h, color, max_width)
            };
            let show_label = labelled || (expanded == Some(index) && item.kind != ActionKind::More);
            let label = show_label
                .then(|| gfx.text(&label_text(&item.label, ink, Font::Semibold)))
                .transpose()?;
            let detail = (play && item.detail.is_some())
                .then(|| {
                    gfx.text(&label_text(
                        item.detail.as_deref().unwrap_or_default(),
                        color::TIME_LEFT,
                        Font::Regular,
                    ))
                })
                .transpose()?;
            let ink_width =
                |d: &Drawn| -> Result<f32> { Ok(d.visual.Size()?.X - 2.0 * d.inset as f32) };
            // Play: its padding, icon, label (and time left); an expanded action: the icon at the circle's own inset.
            let inset = if labelled {
                pad
            } else {
                ((h - icon_side) / 2.0).round()
            };
            let glyph = item.kind.icon();
            let has_icon = play || glyph.is_some();
            let mut width = if has_icon { inset + icon_side } else { inset };
            let mut label_at = None;
            if let Some(label) = &label {
                let lead_gap = if has_icon { gap } else { 0.0 };
                label_at = Some(width + lead_gap);
                width += lead_gap + ink_width(label)?;
            }
            let mut detail_at = None;
            if let Some(detail) = &detail {
                detail_at = Some(width + gap);
                width += gap + ink_width(detail)?;
            }
            width = if label.is_some() { width + pad } else { h };
            let button = gfx.compositor.CreateContainerVisual()?;
            button.SetOffset(point(x, top))?;
            button.SetClip(&gfx.rounded_clip(width, h, h / 2.0)?)?;
            let fill = if white {
                color::FILL_FOCUSED
            } else {
                color::FILL_REST
            };
            button.Children()?.InsertAtTop(&gfx.fill(fill, width, h)?)?;
            if let Some(progress) = item.progress.filter(|_| play) {
                let tint = (width * progress.clamp(0.0, 1.0)).round();
                if tint > 0.0 {
                    button
                        .Children()?
                        .InsertAtTop(&gfx.fill(color::PROGRESS_TINT, tint, h)?)?;
                }
            }
            let mut drawn = Vec::new();
            // B.1 (decisions #25): Play's triangle is filled; the other actions keep their outline icons.
            let icon = if play {
                Some(gfx.glyph(crate::icon::Glyph::Play, icon_side, ink)?)
            } else {
                glyph
                    .map(|glyph| gfx.icon(glyph, icon_side, ink))
                    .transpose()?
            };
            let mut icon_rect = None;
            if let Some(icon) = icon {
                let icon_x = if label.is_some() {
                    inset
                } else {
                    ((h - icon_side) / 2.0).round()
                };
                let icon_y = ((h - icon_side) / 2.0).round();
                icon.place(icon_x, icon_y)?;
                button.Children()?.InsertAtTop(&icon.visual)?;
                icon_rect = Some([x + icon_x, top + icon_y, icon_side, icon_side]);
                drawn.push(icon);
            }
            let mut label_rect = None;
            let mut letters = None;
            for (text, at) in [(label, label_at), (detail, detail_at)] {
                if let (Some(text), Some(at)) = (text, at) {
                    text.place(at, -lift)?;
                    button.Children()?.InsertAtTop(&text.visual)?;
                    if label_rect.is_none() {
                        let r = text.rect()?;
                        label_rect = Some([x + r[0], top + r[1], r[2], r[3]]);
                        if let Some((capital, low)) = crate::trueline::capital_and_low(&item.label)
                        {
                            let shown = label_text(&item.label, ink, Font::Semibold);
                            let letter = |index| -> Result<[f32; 4]> {
                                let b = gfx.letter_box(&shown, index)?;
                                Ok([x + r[0] + b[0], top + r[1] + b[1], b[2], b[3]])
                            };
                            letters = Some((letter(capital)?, letter(low)?));
                        }
                    }
                    drawn.push(text);
                }
            }
            children.InsertAtTop(&button)?;
            if focused == Some(index) {
                let reach = px(layout.focus_reach);
                let ring = gfx.outline(
                    width + 2.0 * reach,
                    h + 2.0 * reach,
                    h / 2.0 + reach,
                    px(layout.focus_line),
                )?;
                ring.SetOffset(point(x - reach, top - reach))?;
                children.InsertAtTop(&ring)?;
                scene.action_ring =
                    Some([x - reach, top - reach, width + 2.0 * reach, h + 2.0 * reach]);
            }
            scene.action_views.push(ActionView {
                rect: [x, top, width, h],
                icon: icon_rect,
                label: label_rect,
                letters,
                _drawn: drawn,
            });
            x += width + gap;
        }
        Ok(())
    }

    /// The synopsis while it has focus: a soft highlight behind it (as DetailPage's synopsis button).
    fn show_glow(&mut self) -> Result<()> {
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        scene.glow.Children()?.RemoveAll()?;
        if !(self.active && self.model.zone() == Zone::Synopsis) {
            return Ok(());
        }
        let Some(&(_, rect)) = scene.hero_marks.iter().find(|(p, _)| *p == Part::Synopsis) else {
            return Ok(());
        };
        let px = |epx: f32| (epx * scene.scale).round();
        let pad = px(scene.layout.gap_s);
        let (w, h) = (rect[2] + 2.0 * pad, rect[3] + 2.0 * pad);
        let glow = self.gfx.fill(color::FILL_REST, w, h)?;
        glow.SetClip(&self.gfx.rounded_clip(w, h, px(SYNOPSIS_GLOW_RADIUS))?)?;
        glow.SetOffset(point(rect[0] - pad, rect[1] - pad))?;
        scene.glow.Children()?.InsertAtTop(&glow)?;
        Ok(())
    }

    fn refresh(&mut self, animate: bool) -> Result<()> {
        self.realise()?;
        self.show_actions()?;
        self.show_glow()?;
        self.move_to_targets(animate)?;
        self.tell_host();
        self.request_pictures()
    }

    /// Adds every section's view and the cards its rail shows or may show next.
    fn realise(&mut self) -> Result<()> {
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        if self.state != State::Content {
            return Ok(());
        }
        let (layout, scale) = (scene.layout, scene.scale);
        let px = |epx: f32| (epx * scale).round();
        let gfx = &self.gfx;
        for (index, data) in self.page.sections.iter().enumerate() {
            if data.stops() == 0 {
                continue;
            }
            let slots = slots(&layout, data.shape);
            if !scene.views.contains_key(&index) {
                log::write(&format!("detail row rebuilt {index}"));
                let view = section_view(gfx, &layout, scale, data, slots, self.window.0)?;
                view.visual.SetOffset(point(
                    0.0,
                    px(layout.first_row_line + self.model.rest(index).y),
                ))?;
                scene.sections.Children()?.InsertAtTop(&view.visual)?;
                scene.views.insert(index, view);
            }
            let view = scene.views.get_mut(&index).expect("inserted");
            // The facts block: one focus stop and no cards (section_view drew it).
            for (column, card) in data.cards_in(self.model.rail(index).realised()) {
                if view.cards.contains_key(&column) {
                    continue;
                }
                let kind = match data.shape {
                    SectionShape::Cast => CardKind::Cast(cast_card(gfx, &layout, scale, card)?),
                    _ => CardKind::Media(CardView::new(
                        gfx,
                        &layout,
                        scale,
                        slots,
                        &card.face,
                        self.page.badges.as_ref(),
                    )?),
                };
                let x = px(slots.left + column as f32 * slots.pitch);
                kind.visual().SetOffset(point(x, 0.0))?;
                view.strip.Children()?.InsertAtTop(kind.visual())?;
                view.cards.insert(column, kind);
            }
            view.rings.raise(&view.strip)?;
        }
        Ok(())
    }

    fn move_to_targets(&mut self, animate: bool) -> Result<()> {
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        let (layout, scale) = (scene.layout, scene.scale);
        let px = |epx: f32| (epx * scale).round();
        let y = -px(self.model.offset());
        let (model, motion, gfx) = (&self.model, &self.motion, &self.gfx);
        let active = self.active;
        let page = &scene.page;
        let views = &mut scene.views;
        let sections = &self.page.sections;
        let mut start = || -> Result<()> {
            if animate {
                motion.slide_y(&page.cast::<Visual>()?, y, timing::SCROLL)?;
            } else {
                page.SetOffset(point(0.0, y))?;
            }
            for (&index, view) in views.iter_mut() {
                let slots = slots(&layout, sections[index].shape);
                let x = -px(model.rail(index).first() as f32 * slots.pitch);
                if animate {
                    motion.slide_x(&view.strip.cast()?, x, timing::SCROLL)?;
                } else {
                    view.strip
                        .SetOffset(point(x, px(art_top(&layout, &sections[index]))))?;
                }
                // B.1 rails swap in place: every view retargets from where it is (FR-6/FR-7).
                let rest = model.rest(index);
                let at = px(layout.first_row_line + rest.y);
                if animate {
                    let visual = view.visual.cast::<Visual>()?;
                    motion.slide_y(&visual, at, timing::SCROLL)?;
                    motion.fade(&visual, rest.opacity, timing::SCROLL)?;
                } else {
                    view.visual.SetOffset(point(0.0, at))?;
                    view.visual.SetOpacity(rest.opacity)?;
                }
                if let Some(row) = &mut view.tabs {
                    let focused = model.tab().filter(|t| active && t.0 == index).map(|t| t.1);
                    let state = (focused, model.selected_tab(index));
                    show_tabs(
                        gfx,
                        motion,
                        &layout,
                        scale,
                        &sections[index].tabs,
                        row,
                        state,
                        animate,
                    )?;
                }
                let focused = model.card().filter(|c| active && c.0 == index).map(|c| c.1);
                if let Some(glow) = &view.glow {
                    if view.focused != focused {
                        let to = if focused.is_some() { 1.0 } else { 0.0 };
                        motion.fade(&glow.cast()?, to, timing::FOCUS)?;
                        view.focused = focused;
                    }
                    continue;
                }
                if view.focused != focused {
                    if let Some(card) = view.focused.and_then(|old| view.cards.get(&old)) {
                        set_card_focus(gfx, motion, card, false)?;
                    }
                    let at = focused.map(|new| (px(slots.left + new as f32 * slots.pitch), 0.0));
                    view.rings.show(motion, at)?;
                    if let Some(card) = focused.and_then(|new| view.cards.get(&new)) {
                        set_card_focus(gfx, motion, card, true)?;
                    }
                    view.focused = focused;
                }
            }
            Ok(())
        };
        self.move_batch = None;
        if animate {
            let token = Arc::new(());
            let current = Arc::downgrade(&token);
            let batch = motion.batch(start, move || {
                // A replaced batch can still complete during the next slide.
                if current.upgrade().is_some() {
                    with("trim", DetailView::trim_cards);
                }
            })?;
            self.move_batch = Some((batch, token));
            Ok(())
        } else {
            start()?;
            self.trim_cards()
        }
    }

    fn trim_cards(&mut self) -> Result<()> {
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        // Resolve the current section indices after any late row reconciliation.
        for (&section, view) in &mut scene.views {
            for card in self.model.rail(section).evict(&mut view.cards) {
                if let Some(id) = card.request() {
                    self.loader.cancel(id);
                    self.requests.remove(&id);
                }
                view.strip.Children()?.Remove(card.visual())?;
            }
        }
        Ok(())
    }

    fn pulse(&self, section: usize, column: usize) -> Result<()> {
        let Some(scene) = &self.scene else {
            return Ok(());
        };
        if let Some(CardKind::Media(card)) =
            scene.views.get(&section).and_then(|v| v.cards.get(&column))
        {
            let slots = slots(&scene.layout, self.page.sections[section].shape);
            card.pulse(&self.motion, slots, scene.scale)?;
        }
        Ok(())
    }

    /// Focus and the pictures wanted, when they changed.
    fn tell_host(&mut self) {
        let wanted = self.wanted_pictures();
        if wanted != self.wanted {
            self.files.retain(|key, _| wanted.contains(key));
            self.disk_hits.retain(|key| self.files.contains_key(key));
            self.wanted = wanted.clone();
            self.send(Event::WantPictures(wanted));
        }
        let (focus, name) = match (&self.state, self.model.zone()) {
            (State::Error { button, .. }, _) => ((-3, 0), button.clone()),
            (State::Loading, _) => return,
            (State::Content, Zone::Synopsis) => ((-2, 0), self.page.hero.synopsis.clone()),
            (State::Content, Zone::Actions) if self.model.actions() > 0 => {
                let index = self.model.action() + lead(&self.page.actions);
                let name = self
                    .page
                    .actions
                    .get(index)
                    .map(|a| a.label.clone())
                    .unwrap_or_default();
                ((-1, index as i32), name)
            }
            (State::Content, Zone::Tabs) => match self.model.tab() {
                Some((s, t)) => match self.page.sections[s].tabs.get(t) {
                    Some(tab) => ((-4, t as i32), format!("{}, {}", tab.name, tab.count)),
                    None => return,
                },
                None => return,
            },
            (State::Content, Zone::Sections) => match self.model.card() {
                Some((s, c)) => {
                    let name = self.page.sections[s].stop_name(c).to_owned();
                    ((s as i32, c as i32), name)
                }
                None => return,
            },
            // Nothing on the page takes focus (a status pill alone, no synopsis, no rail): the host's back bar.
            (State::Content, Zone::Actions) => ((-5, 0), String::new()),
        };
        if self.told != Some(focus) {
            self.told = Some(focus);
            self.send(Event::Focus {
                first: focus.0,
                second: focus.1,
                name,
            });
        }
    }

    /// The logo and the backdrop first, then the cards of every section's realised window, focused section first.
    fn wanted_pictures(&self) -> Vec<String> {
        if self.state != State::Content {
            return Vec::new();
        }
        let hero = &self.page.hero;
        let mut wanted: Vec<String> = hero.logo.iter().chain(&hero.backdrop).cloned().collect();
        let focus = self.model.row();
        let mut order: Vec<usize> = (0..self.page.sections.len()).collect();
        order.sort_by_key(|&s| s.abs_diff(focus));
        for s in order {
            let section = &self.page.sections[s];
            if section.cards.is_empty() {
                continue;
            }
            for column in self.model.rail(s).realised() {
                let card = &section.cards[column];
                let art = card.title_art.as_ref().filter(|_| card.picture.is_none());
                let keys = card.picture.iter().chain(
                    art.into_iter()
                        .flat_map(|art| std::iter::once(&art.logo).chain(&art.background))
                        .filter(|key| !key.is_empty()),
                );
                for key in keys {
                    if !wanted.contains(key) {
                        wanted.push(key.clone());
                    }
                }
            }
        }
        wanted
    }

    /// Asks for the decodes of the pictures whose files are here and not asked for yet.
    fn request_pictures(&mut self) -> Result<()> {
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        let (layout, scale) = (scene.layout, scene.scale);
        let px = |epx: f32| (epx * scale).round();
        let file = |key: &String| self.files.get(key).cloned().flatten();
        let hero = &self.page.hero;
        if let Some(key) = &hero.backdrop
            && scene.backdrop_shown.as_ref() != Some(key)
            && scene.backdrop_request.as_ref().map(|r| &r.1) != Some(key)
            && let Some(path) = file(key)
        {
            let size = (
                px(layout.backdrop.width) as u32,
                px(layout.backdrop.height) as u32,
            );
            let id = self.loader.request(&path, size, Fit::TopRight, 0);
            self.requests.insert(id, Target::Backdrop(key.clone()));
            scene.backdrop_request = Some((id, key.clone()));
        }
        if let Some(key) = &hero.logo
            && scene
                .logo_shown
                .as_ref()
                .is_none_or(|s| s.as_ref() != Some(key))
            && !scene.logo_request.settled_or_pending(key)
            && let Some(path) = file(key)
        {
            let size = (
                px(layout.logo_width) as u32,
                px(layout.logo.height()) as u32,
            );
            let id = self.loader.request(&path, size, Fit::Inside, 0);
            self.requests.insert(id, Target::Logo(key.clone()));
            scene.logo_request = LogoDecode::Pending(id, key.clone());
        }
        let focus = self.model.row();
        for (&s, view) in &mut scene.views {
            let section = &self.page.sections[s];
            let slots = slots(&layout, section.shape);
            let size = (px(slots.width) as u32, px(slots.height) as u32);
            let on_screen = self.model.rail(s).on_screen();
            for (&column, card) in &mut view.cards {
                if card.has_picture() || card.request().is_some() {
                    continue;
                }
                let priority =
                    2 * s.abs_diff(focus) as u32 + u32::from(!on_screen.contains(&column)) + 1;
                let entry = &section.cards[column];
                let id = if let Some(key) = &entry.picture {
                    let Some(path) = file(key) else {
                        continue;
                    };
                    self.loader.request(&path, size, Fit::Centre, priority)
                } else if let Some(art) = &entry.title_art {
                    // Both files settled (a background that could not be had leaves the rest fill).
                    // An empty logo key: title art off, the background alone.
                    let logo = if art.logo.is_empty() {
                        None
                    } else {
                        let Some(Some(logo)) = self.files.get(&art.logo) else {
                            continue;
                        };
                        Some(logo.as_path())
                    };
                    let background = match &art.background {
                        None => None,
                        Some(key) => match self.files.get(key) {
                            None => continue,
                            Some(path) => path.as_deref(),
                        },
                    };
                    self.loader.request_title_art(
                        background,
                        logo,
                        size,
                        title_art_look(&layout, scale),
                        priority,
                    )
                } else {
                    continue;
                };
                self.requests.insert(id, Target::Card(s, column));
                card.set_request(Some(id));
            }
        }
        // A logo that could not be had: the title stands in.
        if hero
            .logo
            .as_ref()
            .is_some_and(|key| matches!(self.files.get(key), Some(None)))
        {
            self.show_logo_slot()?;
        }
        Ok(())
    }

    /// Uploads decoded pictures, a few milliseconds at a time.
    fn show_pictures(&mut self) -> Result<()> {
        let budget = UploadBudget::start();
        while let Some((id, picture)) = self.loader.take_finished() {
            let Some(target) = self.requests.remove(&id) else {
                continue;
            };
            match picture {
                Ok(pixels) => self.show_picture(id, target, &pixels)?,
                Err(error) => {
                    log::write(&format!("detail picture decode failed: {error}"));
                    if let Target::Logo(key) = target
                        && let Some(scene) = &mut self.scene
                        && scene
                            .logo_request
                            .finish(id, self.page.hero.logo.as_deref(), false)
                    {
                        self.files.insert(key, None);
                        self.show_logo_slot()?;
                    }
                }
            }
            if budget.spent() {
                self.ui.post_idle(|| {
                    with("pictures", DetailView::show_pictures);
                });
                break;
            }
        }
        Ok(())
    }

    fn show_picture(&mut self, id: u64, target: Target, pixels: &Pixels) -> Result<()> {
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        match target {
            Target::Card(section, column) => {
                let Some(card) = scene
                    .views
                    .get_mut(&section)
                    .and_then(|view| view.cards.get_mut(&column))
                    .filter(|card| card.request() == Some(id))
                else {
                    return Ok(());
                };
                card.set_request(None);
                let drawn = self.gfx.picture(pixels)?;
                let entry = &self.page.sections[section].cards[column];
                let cached = entry.picture.as_ref().map_or_else(
                    || {
                        entry.title_art.as_ref().is_some_and(|art| {
                            (art.logo.is_empty() || self.disk_hits.contains(&art.logo))
                                && art
                                    .background
                                    .as_ref()
                                    .is_none_or(|k| self.disk_hits.contains(k))
                        })
                    },
                    |key| self.disk_hits.contains(key),
                );
                match card {
                    CardKind::Media(card) => {
                        card.attach_picture((!cached).then_some(&self.motion), drawn)?
                    }
                    CardKind::Cast(card) => {
                        if !cached {
                            drawn.visual.SetOpacity(0.0)?;
                            self.motion
                                .fade(&drawn.visual.cast()?, 1.0, timing::FOCUS)?;
                        }
                        card.art.Children()?.InsertAtTop(&drawn.visual)?;
                        card.picture = Some(drawn);
                    }
                }
                log::write(&format!(
                    "detail card {section}/{column} shown {}",
                    if cached { "cached" } else { "loaded" }
                ));
            }
            Target::Backdrop(key) => {
                if scene.backdrop_request.as_ref().is_some_and(|r| r.0 == id) {
                    scene.backdrop_request = None;
                    log::write(if self.disk_hits.contains(&key) {
                        "detail backdrop cached"
                    } else {
                        "detail backdrop loaded"
                    });
                    scene.backdrop_shown = Some(key);
                    let drawn = self.gfx.backdrop(pixels, scene.layout.backdrop)?;
                    scene.backdrop.show(
                        &self.gfx,
                        &self.motion,
                        vec![drawn],
                        false,
                        timing::BACKDROP,
                        |layer| {
                            with("backdrop fade", |view| match &mut view.scene {
                                Some(scene) => scene.backdrop.ended(layer),
                                None => Ok(()),
                            });
                        },
                    )?;
                    log::write("detail backdrop shown (horizontal and vertical scrims attached)");
                }
            }
            Target::Logo(key) => {
                if scene
                    .logo_request
                    .finish(id, self.page.hero.logo.as_deref(), true)
                {
                    let drawn = self.gfx.picture(pixels)?;
                    let px = |epx: f32| (epx * scene.scale).round();
                    // Bottom left in the logo slot.
                    drawn.place(
                        px(scene.layout.content_left),
                        px(scene.layout.logo.bottom) - pixels.height as f32,
                    )?;
                    scene.logo.Children()?.RemoveAll()?;
                    scene.logo.Children()?.InsertAtTop(&drawn.visual)?;
                    scene.logo_marks = vec![(Part::Logo, drawn.rect()?)];
                    scene.logo_drawn = vec![drawn];
                    log::write(if self.disk_hits.contains(&key) {
                        "detail logo shown cached"
                    } else {
                        "detail logo shown loaded"
                    });
                    scene.logo_shown = Some(Some(key));
                }
            }
        }
        Ok(())
    }

    /// The focused card's art rect at rest, in view epx from the page's top left; `None` when no card has focus.
    pub fn focused_art(&self) -> Option<[f32; 4]> {
        let scene = self.scene.as_ref()?;
        let layout = &scene.layout;
        let scroll = self.model.offset();
        for (&index, view) in &scene.views {
            let Some(column) = view.focused else {
                continue;
            };
            let section = self.page.sections.get(index)?;
            let rest = self.model.rest(index);
            if rest.opacity == 0.0 {
                continue;
            }
            let slots = slots(layout, section.shape);
            let first = self.model.rail(index).first() as f32 * slots.pitch;
            let x = slots.left + column as f32 * slots.pitch - first;
            let y = layout.first_row_line + rest.y - scroll + art_top(layout, section);
            return Some([x, y, slots.width, slots.height]);
        }
        None
    }

    /// The action's resting rect, with each coordinate expressed as a fraction of the page width.
    pub fn action_rect(&self, index: usize) -> Option<[f32; 4]> {
        let scene = self.scene.as_ref()?;
        let [x, y, width, height] = scene.action_views.get(index)?.rect;
        let page_width = self.window.0;
        let scroll = self.model.offset() * scene.scale;
        Some([x, y - scroll, width, height].map(|value| value / page_width))
    }

    /// The page at rest as a Trueline screen (Trueline's README, "A screen"), in epx: the hero, the action row and the
    /// sections inside the clip (the safe edges and the safe bottom). Read it after the slide has ended.
    pub fn trueline(&self) -> Option<String> {
        let scene = self.scene.as_ref()?;
        let (layout, scale) = (&scene.layout, scene.scale);
        let size = (self.window.0 / scale, self.window.1 / scale);
        let mut screen = Screen::new("Rust detail", layout, size, true);
        let scroll = self.model.offset();
        let at = |px: [f32; 4]| Rect::from_px(px, scale, (0.0, -scroll));
        hero_items(&mut screen, &scene.logo_marks, &scene.hero_marks, at);
        for (k, view) in scene.action_views.iter().enumerate() {
            let id = format!("action{k}");
            let mut button = Item::new(&id, "button", format!("action {}", k + 1), at(view.rect))
                .with("spaced", "actions");
            if k == 0 {
                button = button.with("edge", "left");
            }
            screen.push(button);
            let icon_centre = if view.label.is_some() { "y" } else { "xy" };
            if let Some(icon) = view.icon {
                screen.push(
                    Item::new(format!("{id}-icon"), "icon", "action icon", at(icon))
                        .with("in", id.as_str())
                        .with("centre", icon_centre)
                        .with("ink", true),
                );
            }
            if let Some(label) = view.label {
                let mut item = Item::new(format!("{id}-label"), "text", "action label", at(label))
                    .with("in", id.as_str())
                    .with("centre", "y")
                    .with("ink", true);
                if let Some((capital, low)) = view.letters {
                    item = item.with("capital", at(capital)).with("low", at(low));
                }
                screen.push(item);
            }
        }
        if let Some(ring) = scene.action_ring {
            screen.push(Item::new("action-ring", "ring", "focus ring", at(ring)));
        }
        let shown = (0.0, 0.0, size.0, layout.safe_bottom.min(size.1));
        for (&index, view) in &scene.views {
            let section = &self.page.sections[index];
            let slots = slots(layout, section.shape);
            // Rail mode: only the shown rail (B.1 rails swap in place); on a large block, it and the rail it follows.
            let rest = self.model.rest(index);
            if rest.opacity == 0.0 {
                continue;
            }
            let y = layout.first_row_line + rest.y - scroll;
            let height = section_height(&self.gfx, layout, section);
            let row_box = Rect::new(0.0, y, size.0, height);
            if !row_box.meets(shown) {
                continue;
            }
            let id = format!("row{index}");
            screen.push(Item::new(
                &id,
                "row",
                format!("section {}", index + 1),
                row_box,
            ));
            if let Some(tabs) = &view.tabs {
                let height = tab_height(layout);
                for (k, (&(x, w), tab)) in tabs.boxes.iter().zip(&section.tabs).enumerate() {
                    let mut item = Item::new(
                        format!("{id}-tab{k}"),
                        "pill",
                        tab.name.as_str(),
                        Rect::from_px([x - tabs.scroll, 0.0, w, height * scale], scale, (0.0, y)),
                    )
                    .with("in", id.as_str());
                    if k == 0 {
                        item = item.with("edge", "left");
                    }
                    screen.push(item);
                }
            } else if let Ok(heading) = view.heading.rect() {
                screen.push(
                    Item::new(
                        format!("{id}-heading"),
                        "heading",
                        section.title.as_str(),
                        Rect::from_px(heading, scale, (0.0, y)),
                    )
                    .with("in", id.as_str())
                    .with("edge", "left"),
                );
            }
            if let Some(Ok(count)) = view.count.as_ref().map(Drawn::rect) {
                screen.push(
                    Item::new(
                        format!("{id}-count"),
                        "text",
                        "count",
                        Rect::from_px(count, scale, (0.0, y)),
                    )
                    .with("level", format!("{id}-heading"))
                    .with("ink", true),
                );
            }
            if section.shape == SectionShape::Facts {
                let top = layout.heading.line + layout.gap_m;
                let block = Rect::new(
                    layout.content_left,
                    y + top,
                    layout.synopsis_width,
                    height - top,
                );
                let mut item = Item::new(format!("{id}-facts"), "block", "details facts", block)
                    .with("in", id.as_str())
                    .with("edge", "left");
                if view.focused.is_some() && self.active {
                    item = item.with("focused", true);
                }
                screen.push(item);
                continue;
            }
            let first = self.model.rail(index).first() as f32 * slots.pitch;
            for (&column, card) in &view.cards {
                let x = slots.left + column as f32 * slots.pitch - first;
                let art_at = (x, y + art_top(layout, section));
                let art = Rect::new(art_at.0, art_at.1, slots.width, slots.height);
                if !art.meets(shown) {
                    continue;
                }
                let focused = view.focused == Some(column) && self.active;
                let ring = focused.then_some(layout.focus_reach);
                let card_id = format!("{id}-card{column}");
                match card {
                    CardKind::Media(card) => {
                        if let Ok(parts) = card.trueline_parts(scale, art_at, slots, ring) {
                            push_card(&mut screen, &card_id, &id, &parts);
                        }
                    }
                    CardKind::Cast(card) => {
                        // §2.3: the photo is the poster slot's width snapped to u, in the slot; the slot is the card
                        // (8 across, its gaps and edges as the posters'), the photo a mark centred in it.
                        let slot_x =
                            layout.poster.left + column as f32 * layout.poster.pitch - first;
                        let slot = Rect::new(slot_x, art.y, layout.poster.width, art.h);
                        let parts = CardParts {
                            art: slot,
                            corner: 0.0,
                            ring: ring.map(|r| {
                                Rect::new(art.x - r, art.y - r, art.w + 2.0 * r, art.h + 2.0 * r)
                            }),
                            ..CardParts::default()
                        };
                        push_card(&mut screen, &card_id, &id, &parts);
                        screen.push(
                            Item::new(format!("{card_id}-photo"), "mark", "cast photo", art)
                                .with("in", card_id.as_str())
                                .with("centre", "x"),
                        );
                        // A card cut at the side (the peek) has its text cut too: not centred.
                        let whole = slot.x >= layout.safe_left - 0.01
                            && slot.x + slot.w <= layout.safe_right + 0.01;
                        if !whole {
                            continue;
                        }
                        for (part, name, drawn) in [
                            ("name", "cast name", Some(&card.name)),
                            ("role", "cast role", card.role.as_ref()),
                        ] {
                            if let Some(Ok(r)) = drawn.map(Drawn::rect) {
                                screen.push(
                                    Item::new(
                                        format!("{card_id}-{part}"),
                                        "text",
                                        name,
                                        Rect::from_px(r, scale, art_at),
                                    )
                                    .with("in", card_id.as_str())
                                    .with("centre", "x")
                                    .with("ink", true),
                                );
                            }
                        }
                    }
                }
            }
        }
        Some(screen.to_json())
    }
}

/// One line of text, cut to `max_width`.
fn one_line(text: &str, font: Font, size: f32, line: f32, color: u32, max_width: f32) -> Text<'_> {
    Text {
        text,
        font,
        size,
        line,
        color,
        max_width,
        max_lines: 1,
        spacing: 0.0,
    }
}

/// The synopsis highlight's corner (DetailPage's SkylineDetailFactsStopStyle highlight, 18 epx).
const SYNOPSIS_GLOW_RADIUS: f32 = 18.0;

fn set_card_focus(gfx: &Graphics, motion: &Motion, card: &CardKind, focused: bool) -> Result<()> {
    match card {
        CardKind::Media(card) => card.set_focused(gfx, motion, focused),
        CardKind::Cast(card) => {
            let to = if focused {
                1.0
            } else {
                color::TERTIARY_OPACITY
            };
            motion.fade(&card.name.visual.cast()?, to, timing::FOCUS)
        }
    }
}

/// A section's heading (with its count after one S gap, body size, tertiary), its strip and its rings.
fn section_view(
    gfx: &Graphics,
    layout: &Layout,
    scale: f32,
    data: &Section,
    slots: &Slots,
    window: f32,
) -> Result<SectionView> {
    let px = |epx: f32| (epx * scale).round();
    let visual = gfx.compositor.CreateContainerVisual()?;
    let heading = gfx.text(&Text {
        text: &data.title,
        font: Font::Semibold,
        size: layout.heading.size * scale,
        line: px(layout.heading.line),
        color: color::PRIMARY,
        max_width: px(layout.content_right - layout.content_left),
        max_lines: 1,
        spacing: 0.0,
    })?;
    heading.place(px(layout.content_left), 0.0)?;
    if data.tabs.is_empty() {
        visual.Children()?.InsertAtTop(&heading.visual)?;
    }
    // B.1 "Row headings on Detail": a count when the row holds more cards than its visible slots.
    let count = match data
        .count
        .as_ref()
        .filter(|_| data.cards.len() > slots.count)
    {
        Some(count) => {
            let ink = heading.visual.Size()?.X - 2.0 * heading.inset as f32;
            let drawn = gfx.text(&Text {
                text: count,
                font: Font::Regular,
                size: layout.body.size * scale,
                line: px(layout.body.line),
                color: color::with_alpha(color::PRIMARY, color::TERTIARY_OPACITY),
                max_width: px(layout.synopsis_width),
                max_lines: 1,
                spacing: 0.0,
            })?;
            // On the heading's line, its middle on the heading's middle.
            drawn.place(
                px(layout.content_left) + ink + px(layout.gap_s),
                ((px(layout.heading.line) - px(layout.body.line)) / 2.0).round(),
            )?;
            visual.Children()?.InsertAtTop(&drawn.visual)?;
            Some(drawn)
        }
        None => None,
    };
    let strip = gfx.compositor.CreateContainerVisual()?;
    strip.SetOffset(point(0.0, px(art_top(layout, data))))?;
    visual.Children()?.InsertAtTop(&strip)?;
    let tabs = if data.tabs.is_empty() {
        None
    } else {
        let row = gfx.compositor.CreateContainerVisual()?;
        visual.Children()?.InsertAtTop(&row)?;
        Some(TabRow {
            row,
            boxes: Vec::new(),
            state: None,
            scroll: 0.0,
            _drawn: Vec::new(),
        })
    };
    let rings = Rings::new(gfx, &strip, layout, scale, slots)?;
    // PM-Series-6: a season still loading shows skeleton cards at the rail's ends (ui-components Loading), in the
    // card columns before the first card and after the last.
    let (before, after) = data.skeletons;
    let sweep = if before + after > 0 {
        let sweep = Sweep::new(gfx, window)?;
        let count = data.cards.len() as i64;
        let columns = (-(before as i64)..0).chain(count..count + after as i64);
        for column in columns {
            let x = slots.left + column as f32 * slots.pitch;
            let tile = sweep.tile(
                gfx,
                (px(x), 0.0),
                (px(slots.width), px(slots.height)),
                px(slots.radius),
            )?;
            strip.Children()?.InsertAtBottom(&tile)?;
        }
        Some(sweep.clock)
    } else {
        None
    };
    let (glow, facts) = if data.shape == SectionShape::Facts {
        let (glow, hairlines, facts) = facts_block(gfx, layout, scale, &data.facts)?;
        visual.Children()?.InsertAtBottom(&glow)?;
        for line in &hairlines {
            visual.Children()?.InsertAtTop(line)?;
        }
        for drawn in &facts {
            visual.Children()?.InsertAtTop(&drawn.visual)?;
        }
        (Some(glow), facts)
    } else {
        (None, Vec::new())
    };
    Ok(SectionView {
        visual,
        strip,
        rings,
        heading,
        count,
        cards: BTreeMap::new(),
        focused: None,
        glow,
        _facts: facts,
        tabs,
        _sweep: sweep,
    })
}

/// Redraws the season tabs when focus or the selection changed, and scrolls the row to keep the focused (else the
/// selected) pill whole inside the content edges (PM-Series-7; TM-2 like a rail).
#[allow(clippy::too_many_arguments)]
fn show_tabs(
    gfx: &Graphics,
    motion: &Motion,
    layout: &Layout,
    scale: f32,
    tabs: &[SeasonTab],
    row: &mut TabRow,
    state: (Option<usize>, usize),
    animate: bool,
) -> Result<()> {
    if row.state == Some(state) {
        return Ok(());
    }
    let first = row.state.is_none();
    row.state = Some(state);
    let px = |epx: f32| (epx * scale).round();
    let children = row.row.Children()?;
    children.RemoveAll()?;
    row._drawn.clear();
    row.boxes.clear();
    let (focused, selected) = state;
    let mut x = px(layout.content_left);
    for (k, tab) in tabs.iter().enumerate() {
        let (pill, width, drawn) =
            season_pill(gfx, layout, scale, tab, focused == Some(k), selected == k)?;
        pill.SetOffset(point(x, 0.0))?;
        children.InsertAtTop(&pill)?;
        row._drawn.extend(drawn);
        row.boxes.push((x, width));
        x += width + px(layout.gap_s);
    }
    let (left, right) = (px(layout.content_left), px(layout.content_right));
    if let Some(&(x, w)) = row.boxes.get(focused.unwrap_or(selected)) {
        if x + w - row.scroll > right {
            row.scroll = x + w - right;
        }
        if x - row.scroll < left {
            row.scroll = x - left;
        }
    }
    if animate && !first {
        motion.slide_x(&row.row.cast()?, -row.scroll, timing::SCROLL)
    } else {
        row.row.SetOffset(point(-row.scroll, 0.0))
    }
}

/// A season tab: a B.4 pill at tab height (white 10 %, selected 20 %; label white 60 %, bright when selected or
/// focused; focus the cursor line inside it), "<season> · <count>" while focused with the count in tertiary ink, and a
/// started season's unwatched share shaded black 45 % inside its outline.
pub(super) fn season_pill(
    gfx: &Graphics,
    layout: &Layout,
    scale: f32,
    tab: &SeasonTab,
    focused: bool,
    selected: bool,
) -> Result<(ContainerVisual, f32, Vec<Drawn>)> {
    let px = |epx: f32| (epx * scale).round();
    let height = px(tab_height(layout));
    let radius = height / 2.0;
    let pad = px(layout.gap_m);
    let ink = if focused || selected {
        color::PRIMARY
    } else {
        color::with_alpha(color::PRIMARY, TAB_LABEL_REST)
    };
    let text = |text: &str, color: u32| {
        gfx.text(&Text {
            text,
            font: Font::Regular,
            size: layout.body.size * scale,
            line: height,
            color,
            max_width: px(layout.content_right - layout.content_left),
            max_lines: 1,
            spacing: 0.0,
        })
    };
    let ink_width =
        |drawn: &Drawn| -> Result<f32> { Ok(drawn.visual.Size()?.X - 2.0 * drawn.inset as f32) };
    let mut drawn = vec![text(&tab.name, ink)?];
    drawn[0].place(pad, 0.0)?;
    let mut x = pad + ink_width(&drawn[0])?;
    if focused && !tab.count.is_empty() {
        let count = text(
            &format!(" \u{b7} {}", tab.count),
            color::with_alpha(color::PRIMARY, color::TERTIARY_OPACITY),
        )?;
        count.place(x, 0.0)?;
        x += ink_width(&count)?;
        drawn.push(count);
    }
    let width = x + pad;
    let visual = gfx.compositor.CreateContainerVisual()?;
    visual.SetSize(Vector2 {
        X: width,
        Y: height,
    })?;
    let body = gfx.compositor.CreateContainerVisual()?;
    body.SetSize(Vector2 {
        X: width,
        Y: height,
    })?;
    body.SetClip(&gfx.rounded_clip(width, height, radius)?)?;
    let alpha = if selected { TAB_SELECTED } else { TAB_REST };
    body.Children()?.InsertAtTop(&gfx.fill(
        color::with_alpha(color::PRIMARY, alpha),
        width,
        height,
    )?)?;
    if tab.watched > 0.0 && tab.watched < 1.0 {
        let from = (tab.watched * width).round();
        let shade = gfx.fill(TAB_SHADE, width - from, height)?;
        shade.SetOffset(point(from, 0.0))?;
        body.Children()?.InsertAtTop(&shade)?;
    }
    visual.Children()?.InsertAtTop(&body)?;
    for part in &drawn {
        visual.Children()?.InsertAtTop(&part.visual)?;
    }
    if focused {
        visual.Children()?.InsertAtTop(&gfx.outline_in(
            color::PRIMARY,
            width,
            height,
            radius,
            px(layout.focus_line),
        )?)?;
    }
    Ok((visual, width, drawn))
}

/// B.4 pills: white 10 % at rest, 20 % selected; the label white 60 % at rest.
pub(super) const TAB_REST: f32 = 0.10;
const TAB_SELECTED: f32 = 0.20;
const TAB_LABEL_REST: f32 = 0.60;
/// B.4 Season tabs: a started season's unwatched share, black 45 %.
const TAB_SHADE: u32 = 0x7300_0000;

/// The facts rows under the heading (the gap M between), their hairlines, and the block's focus highlight around
/// them: white 6 %, the synopsis highlight's corner, padded M across and S down (C#: 20 and 12), hidden at rest.
fn facts_block(
    gfx: &Graphics,
    layout: &Layout,
    scale: f32,
    facts: &[(String, String)],
) -> Result<(Sprite, Vec<Sprite>, Vec<Drawn>)> {
    let px = |epx: f32| (epx * scale).round();
    let left = layout.content_left;
    let top = layout.heading.line + layout.gap_m;
    let mut y = top;
    let mut drawn = Vec::new();
    let mut hairlines = Vec::new();
    for (k, (label, value)) in facts.iter().enumerate() {
        let row = fact_row(gfx, layout, label, value);
        if k > 0 {
            let line = gfx.fill(FACT_HAIRLINE, px(layout.synopsis_width), 1.0)?;
            line.SetOffset(point(px(left), px(y)))?;
            hairlines.push(line);
        }
        let upper = label.to_uppercase();
        let (l, v) = fact_texts(layout, scale, &upper, value);
        let label = gfx.text(&l)?;
        label.place(px(left), px(y + layout.gap_s))?;
        let value = gfx.text(&v)?;
        value.place(
            px(left + FACT_LABEL_WIDTH + layout.gap_m),
            px(y + layout.gap_s),
        )?;
        drawn.extend([label, value]);
        y += row;
    }
    let (pad_x, pad_y) = (layout.gap_m, layout.gap_s);
    let (w, h) = (
        px(layout.synopsis_width + 2.0 * pad_x),
        px(y - top + 2.0 * pad_y),
    );
    let glow = gfx.fill(color::FILL_REST, w, h)?;
    glow.SetClip(&gfx.rounded_clip(w, h, px(SYNOPSIS_GLOW_RADIUS))?)?;
    glow.SetOffset(point(px(left - pad_x), px(top - pad_y)))?;
    glow.SetOpacity(0.0)?;
    Ok((glow, hairlines, drawn))
}

/// The hairline between fact rows (Skyline's SkylineHairline: white 12 %).
const FACT_HAIRLINE: u32 = 0x1FFF_FFFF;

/// A cast card (ui-layout-gen.py `movie`): the circle, then the name (body, semibold) and the role (caption, quaternary) centred
/// on the photo, each at most the poster slot's width, one line each; with no role the name may take two lines.
fn cast_card(gfx: &Graphics, layout: &Layout, scale: f32, card: &SectionCard) -> Result<CastCard> {
    let px = |epx: f32| (epx * scale).round();
    let cast = layout.cast;
    let side = px(cast.width);
    let slot = px(layout.poster.width);
    let visual = gfx.compositor.CreateContainerVisual()?;
    let art = gfx.compositor.CreateContainerVisual()?;
    art.SetSize(Vector2 { X: side, Y: side })?;
    art.SetClip(&gfx.rounded_clip(side, side, side / 2.0)?)?;
    art.Children()?
        .InsertAtBottom(&gfx.fill(color::PANEL, side, side)?)?;
    visual.Children()?.InsertAtTop(&art)?;
    let line = |text, font, size: f32, height: f32, ink| {
        one_line(text, font, size * scale, px(height), ink, slot)
    };
    // Centred on the photo (the text may be as wide as the slot), by its typeset advance: the drawn box ends on the
    // next whole pixel (rule 8), which would put every odd one half a pixel left.
    let centred = |drawn: &Drawn, text: &Text, top: f32| -> Result<()> {
        // A cut line: its drawn width.
        let drawn_width = drawn.visual.Size()?.X - 2.0 * drawn.inset as f32;
        let advance = gfx.advance(text)?.min(drawn_width);
        drawn.place(((side - advance) / 2.0).round(), top)
    };
    // B.1 (decisions #26): the name semibold, the role regular.
    let mut name_text = line(
        &card.face.title,
        Font::Semibold,
        layout.body.size,
        layout.body.line,
        color::PRIMARY,
    );
    // No role: the name may wrap into the role's line, two lines then "…", each centred (B.2 item 2, owner 12-12).
    if card.role.is_empty() {
        name_text.max_lines = 2;
    }
    let wraps = card.role.is_empty() && gfx.text_height(&name_text)? > name_text.line;
    let name = if wraps {
        gfx.text_centered(&name_text)?
    } else {
        gfx.text(&name_text)?
    };
    let name_top = side + px(layout.gap_s);
    if wraps {
        let drawn_width = name.visual.Size()?.X - 2.0 * name.inset as f32;
        name.place(((side - drawn_width) / 2.0).round(), name_top)?;
    } else {
        centred(&name, &name_text, name_top)?;
    }
    name.visual.SetOpacity(color::TERTIARY_OPACITY)?;
    visual.Children()?.InsertAtTop(&name.visual)?;
    let role_text = line(
        &card.role,
        Font::Regular,
        layout.caption.size,
        layout.caption.line,
        color::QUATERNARY,
    );
    let role = (!card.role.is_empty())
        .then(|| gfx.text(&role_text))
        .transpose()?;
    if let Some(role) = &role {
        centred(role, &role_text, name_top + px(layout.body.line))?;
        visual.Children()?.InsertAtTop(&role.visual)?;
    }
    Ok(CastCard {
        visual,
        art,
        picture: None,
        name,
        role,
        request: None,
    })
}

/// Wide card art's look (ui-components.md, ui-pages.md B.2 item 6): the logo in 70 % x 60 % of the card, the
/// background blurred 16 epx and dimmed to 40 %, the logo's shadow black 50 % with the artwork shadow's 1.5u blur. A
/// composition blur radius is taken as two standard deviations.
fn title_art_look(layout: &Layout, scale: f32) -> TitleArtLook {
    TitleArtLook {
        logo_box: (0.70, 0.60),
        blur: 16.0 * scale,
        brightness: 0.40,
        shadow_blur: layout.artwork_shadow_blur * scale / 2.0,
        shadow_opacity: 0.50,
    }
}
