//! The landing pages (ui-pages.md B.1; Home, a library's Recommended, For You): the hero of the card focus rests on
//! (backdrop, logo slot, metadata line with its score boxes, synopsis, details line, the empty button band) over a
//! stack of rails under the host's top bar. It draws what [`Landing`] says, keeps visuals only for the rows and cards
//! near focus, and asks its host for pictures by key, as the grid page does.
//!
//! Backdrops are the biggest pictures: the view holds the one shown (two while they crossfade) and at most one more,
//! decoded ahead for the next card while focus rests; every other is freed.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use windows::Foundation::TypedEventHandler;
use windows::System::{DispatcherQueue, DispatcherQueueTimer};
use windows::UI::Composition::{
    CompositionPropertySet, CompositionScopedBatch, Compositor, ContainerVisual, InsetClip,
    SpriteVisual, Visual,
};
use windows_core::{Interface, Result};
use windows_numerics::Vector2;

use super::card::CardView;
use super::gfx::{Drawn, EdgeFade, Fade, Graphics, Shade, point};
use super::grid::{Sweep, centre, message_line, pill};
use super::motion::Motion;
use super::pictures::{Fit, Loader, Pixels, UploadBudget};
use super::rows::{Fading, RowView};
use super::system::{GpuMemory, Memory, UiThread};
use super::text::{Font, Text};
use crate::card::{BadgeStyle, Face};
use crate::icon::Glyph;
use crate::input::Action;
use crate::landing::{Body, Landing, Move};
use crate::layout::{Layout, Slots, XBOX, color, scale_for, timing};
use crate::line::{cut, first_gives_way, join, joined_width, separator_gap};
use crate::log;
use crate::trueline::{Item, Rect, Screen, push_card};

/// The subtitle line under a split title: TitleBlock's LayoutV2 heading text (tokens `text.heading`), letter
/// spacing 38/1000 em (SkylineDetailSubtitleStyle), white at 0xF2, right under the title (TextTitle.Spacing 0).
const SUBTITLE_COLOR: u32 = 0xF2FF_FFFF;
const SUBTITLE_SPACING: f32 = 38.0 / 1000.0;

/// The hero title's own shadow (TitleBlock.AttachTitleShadow): black at 0.55, blur 8, 2 down, in epx.
const TITLE_SHADOW: (f32, f32, f32) = (0.55, 8.0, 2.0);

/// The Explore all end card (Themes/Skyline.xaml SkylineExploreAllCardStyle): white over the page at rest and
/// focused, its circle, and its label's opacity.
mod explore {
    pub const SURFACE: (f32, f32) = (0x14 as f32 / 255.0, 0x29 as f32 / 255.0);
    pub const CIRCLE: (f32, f32) = (0x24 as f32 / 255.0, 0x3D as f32 / 255.0);
    pub const LABEL: (f32, f32) = (0xD9 as f32 / 255.0, 1.0);
    /// The circle's and the arrow's sides, and the gap to the label, in epx.
    pub const CIRCLE_SIDE: f32 = 44.0;
    pub const ARROW: f32 = 24.0;
    pub const GAP: f32 = 10.0;
    pub const LABEL_SIZE: f32 = 13.33;
    pub const LABEL_LINE: f32 = 15.91;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shape {
    #[default]
    Poster,
    Wide,
}

/// A score box on the metadata line (ui-pages.md B.1 "Ratings on the metadata line").
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rating {
    pub text: String,
    /// The source's longest score: the box is never narrower than it with its padding.
    pub sample: Option<String>,
    pub fill: u32,
    pub ink: u32,
    /// The ink at the score's right end (a two-tone score); `ink` when plain.
    pub ink_to: u32,
    pub outline: u32,
}

/// What the hero shows for a card.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hero {
    /// In the logo slot when there is no logo, or it could not be had.
    pub title: String,
    /// The title's second part, on a smaller line under it (TitleBlock.SetTitle); empty if none.
    pub subtitle: String,
    /// The host's keys for the logo and the backdrop.
    pub logo: Option<String>,
    pub backdrop: Option<String>,
    /// The metadata line's text, then with one genre fewer each, down to the first: the line drops the second score,
    /// then genres, before it cuts its text.
    pub metadata: Vec<String>,
    pub ratings: Vec<Rating>,
    pub synopsis: String,
    pub details: String,
    /// The details line's credit ("Starring …"), its first part when not empty: it gives way to the playback parts.
    pub credit: String,
    /// A failed action's message, the details line's last part in Destructive (Request Detail, ui-pages B.2 item 11);
    /// empty if none.
    pub alert: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    /// The host's id, given back when the card is activated.
    pub id: String,
    /// What a screen reader says.
    pub name: String,
    pub face: Face,
    pub picture: Option<String>,
    /// The row's Explore all end card.
    pub explore: bool,
    pub hero: Hero,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub column: usize,
    pub slot: usize,
    pub title: String,
    pub shape: Shape,
    pub cards: Vec<Card>,
    /// The badges' look on this row's cards when it differs from the page's (wide cards measure their own).
    pub badges: Option<BadgeStyle>,
}

/// What the page shows besides rows.
#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// The first load is on its way: the skeleton.
    Loading,
    Content,
    /// No rows: a heading, its hint and a button (Refresh) centred on the screen.
    Empty {
        heading: String,
        hint: String,
        button: Option<String>,
    },
    /// The rows could not be loaded: the message and its button (Retry).
    Error {
        message: String,
        button: String,
    },
}

/// What the page tells its host.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Activate {
        row: usize,
        column: usize,
        id: String,
    },
    /// The pictures wanted now, nearest first; any other the host holds for this page can go.
    WantPictures(Vec<String>),
    /// Focus moved to a card, or (`row` none) to the state's button.
    Focus {
        row: Option<usize>,
        column: usize,
        name: String,
    },
    /// The hero settled on a card: the host may add what it knows more of it (ratings, the credit).
    Hero {
        row: usize,
        column: usize,
        id: String,
    },
    /// The empty or error state's button.
    Button,
}

/// Where focus is, and what is held.
#[derive(Clone, Debug)]
pub struct Where {
    pub state: String,
    pub row: usize,
    pub column: usize,
    pub rows: usize,
    pub hero: Option<(usize, usize)>,
    pub realised_rows: Vec<usize>,
    pub realised_cards: usize,
    pub pictures_shown: usize,
    pub pending: usize,
    pub files: usize,
    pub wanted: usize,
    /// Backdrops decoded and held: shown (two while they crossfade) and decoded ahead.
    pub backdrops_shown: usize,
    pub backdrop_ahead: bool,
}

#[derive(Clone, Debug, PartialEq)]
enum Target {
    Card(usize, usize),
    Backdrop(String),
    Logo(String),
    Ahead(String),
}

/// An Explore all card's parts that change with focus.
struct ExploreParts {
    surface: SpriteVisual,
    circle: SpriteVisual,
    label: Drawn,
    _arrow: Drawn,
}

/// The visuals of a page, dropped and rebuilt as one (a resize, a lost device).
struct Scene {
    layout: Layout,
    scale: f32,
    backdrop: Fading,
    logo: Fading,
    hero: Fading,
    rows_scroll: ContainerVisual,
    /// The rows' clip: its bottom follows the focused row's end, so no row is shown cut under it.
    rows_inset: InsetClip,
    /// The page's height in pixels and the safe bottom, the clip's lowest end.
    rows_height: f32,
    rows_bottom: f32,
    _edges: Vec<EdgeFade>,
    rows: BTreeMap<usize, RowView>,
    explore: HashMap<(usize, usize), ExploreParts>,
    overlay: ContainerVisual,
    _overlay: Vec<Drawn>,
    sweep: Option<CompositionPropertySet>,
    /// The hero's text is for this card.
    shown: Option<(usize, usize)>,
    /// The backdrop and logo shown (their keys), and those on their way.
    backdrop_shown: Option<String>,
    backdrop_request: Option<(u64, String)>,
    logo_shown: Option<String>,
    logo_request: Option<(u64, String)>,
    /// The next card's backdrop, decoded ahead (one at most), and its decode.
    ahead: Option<(String, Drawn)>,
    ahead_request: Option<(u64, String)>,
    /// What the hero's text and the logo slot hold now, for Trueline.
    hero_marks: Vec<Mark>,
    logo_marks: Vec<Mark>,
}

/// A hero part's role and its box in pixels.
pub(super) type Mark = (Part, [f32; 4]);

/// What a hero part is, for Trueline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Part {
    Logo,
    Title,
    Subtitle,
    MetaText,
    MetaDot,
    Rating,
    Score,
    Synopsis,
    DetailText,
    DetailDot,
}

pub struct LandingView {
    gfx: Graphics,
    motion: Motion,
    loader: Loader,
    ui: UiThread,
    events: Arc<dyn Fn(Event) + Send + Sync>,
    rows: Vec<Row>,
    badges: Option<BadgeStyle>,
    state: State,
    model: Landing,
    /// The host's focus is on the page: the ring and the bright caption show.
    active: bool,
    root: ContainerVisual,
    window: (f32, f32),
    scene: Option<Scene>,
    files: HashMap<String, Option<PathBuf>>,
    disk_hits: BTreeSet<String>,
    requests: HashMap<u64, Target>,
    wanted: Vec<String>,
    /// The focus last told to the host.
    told: Option<(Option<usize>, usize)>,
    dwell: DispatcherQueueTimer,
    move_batch: Option<CompositionScopedBatch>,
    generation: u64,
    rebuilding: bool,
}

super::slot::page_slot!(LandingView);

impl Drop for LandingView {
    fn drop(&mut self) {
        // The outgoing slot still owns the visual tree until the end of the page fade.
        let _ = self.dwell.Stop();
    }
}

impl LandingView {
    /// `window`: its size in physical pixels. `fonts`: the folder of the packaged fonts. `events` runs on the UI
    /// thread, never inside a call to the view. The page starts with its skeleton.
    pub fn new(
        compositor: &Compositor,
        root: &ContainerVisual,
        window: (f32, f32),
        fonts: &std::path::Path,
        ui: UiThread,
        events: Arc<dyn Fn(Event) + Send + Sync>,
    ) -> Result<Self> {
        let dwell = DispatcherQueue::GetForCurrentThread()?.CreateTimer()?;
        dwell.SetInterval(Duration::from_millis(timing::HERO_DWELL).into())?;
        dwell.SetIsRepeating(false)?;
        dwell.Tick(&TypedEventHandler::new(|_, _| {
            with("hero", LandingView::settle);
            Ok(())
        }))?;
        let notify = ui.clone();
        let loader = Loader::new(move || {
            notify.post_idle(|| {
                with("pictures", LandingView::show_pictures);
            });
        })
        .map_err(|error| {
            windows_core::Error::new(windows::Win32::Foundation::E_FAIL, error.to_string())
        })?;
        let mut view = Self {
            gfx: Graphics::new(compositor, fonts)?,
            motion: Motion::new(compositor)?,
            loader,
            ui,
            events,
            rows: Vec::new(),
            badges: None,
            state: State::Loading,
            model: Landing::default(),
            active: true,
            root: root.clone(),
            window,
            scene: None,
            files: HashMap::new(),
            disk_hits: BTreeSet::new(),
            requests: HashMap::new(),
            wanted: Vec::new(),
            told: None,
            dwell,
            move_batch: None,
            generation: 0,
            rebuilding: false,
        };
        view.build()?;
        Ok(view)
    }

    /// Handles a key: what it did.
    pub fn input(&mut self, action: Action) -> Result<Move> {
        let moved = self.model.apply(action);
        match moved {
            Move::Moved => self.after_move()?,
            Move::Selected if self.model.body() == Body::Button => self.send(Event::Button),
            Move::Selected => self.activate()?,
            _ => {}
        }
        Ok(moved)
    }

    fn activate(&mut self) -> Result<()> {
        let Some((row, column)) = self.model.card() else {
            return Ok(());
        };
        let Some(card) = self.rows.get(row).and_then(|r| r.cards.get(column)) else {
            return Ok(());
        };
        let id = card.id.clone();
        if let Some(scene) = &self.scene
            && let Some(view) = scene.rows.get(&row).and_then(|v| v.cards.get(&column))
        {
            let slots = slots(&scene.layout, self.rows[row].shape);
            view.pulse(&self.motion, slots, scene.scale)?;
        }
        log::write(&format!("landing selected {row}/{column}"));
        self.send(Event::Activate { row, column, id });
        Ok(())
    }

    /// Replaces the rows; focus goes to `focus` (row, column) when there is such a card, else to the first. The hero
    /// shows that card at once.
    pub fn set_rows(
        &mut self,
        rows: Vec<Row>,
        badges: Option<BadgeStyle>,
        focus: Option<(usize, usize)>,
    ) -> Result<()> {
        let old_hero = self
            .scene
            .as_ref()
            .and_then(|s| s.shown)
            .and_then(|(r, c)| self.card(r, c))
            .map(|card| (card.id.clone(), card.hero.clone()));
        let mut pictures = self.replace_rows(&rows, badges.as_ref())?;
        self.rows = rows;
        self.badges = badges;
        let layout = Layout::new(XBOX);
        let dims: Vec<_> = self
            .rows
            .iter()
            .map(|row| {
                let slots = slots(&layout, row.shape);
                (
                    slots.count,
                    row.cards.len(),
                    layout.row_height(slots) + layout.gap_m,
                )
            })
            .collect();
        self.model.set_rows(&dims);
        self.model
            .restore(self.rows.iter().map(|r| (r.column, r.slot)), focus);
        self.model.set_body(self.body());
        self.told = None;
        let hero = self.model.card();
        let same = hero
            .and_then(|(r, c)| self.card(r, c))
            .zip(old_hero.as_ref())
            .is_some_and(|(card, (id, old))| {
                card.id == *id
                    && card.hero.logo == old.logo
                    && card.hero.backdrop == old.backdrop
                    && card.hero.title == old.title
                    && card.hero.subtitle == old.subtitle
            });
        if let Some(scene) = &mut self.scene {
            scene.shown = if same { hero } else { None };
        }
        log::write(&format!(
            "landing restore {:?} slot {}",
            self.model.hero(),
            self.return_slot()
        ));
        self.realise(&mut pictures)?;
        self.move_to_targets(false)?;
        self.trim_rows()?;
        self.dwell.Stop()?;
        if same {
            self.tell_host();
            // Keep the enriched credit and scores on screen while the host refreshes them.
            if let Some((r, c)) = hero
                && let Some((_, old)) = old_hero
            {
                let card = &mut self.rows[r].cards[c];
                if card.hero.synopsis == old.synopsis && !card.explore {
                    card.hero = old;
                } else {
                    self.show_hero_text(true)?;
                }
            }
            self.request_hero_pictures()?;
            if let Some((row, column)) = hero
                && let Some(card) = self.card(row, column).filter(|card| !card.explore)
            {
                self.send(Event::Hero {
                    row,
                    column,
                    id: card.id.clone(),
                });
            }
            Ok(())
        } else {
            self.settle()?;
            self.tell_host();
            Ok(())
        }
    }

    /// The scores and the details line (its text and its credit) of card `id`, which the host learned after the card was set.
    pub fn set_hero(
        &mut self,
        id: &str,
        metadata: Option<Vec<String>>,
        ratings: Vec<Rating>,
        details: Option<(String, String)>,
        logo: Option<Option<String>>,
    ) -> Result<()> {
        let mut changed = false;
        let mut logo_changed = false;
        for (r, row) in self.rows.iter_mut().enumerate() {
            for (c, card) in row.cards.iter_mut().enumerate() {
                if card.id != id {
                    continue;
                }
                let shown = self.scene.as_ref().is_some_and(|s| s.shown == Some((r, c)));
                if let Some(logo) = &logo
                    && card.hero.logo != *logo
                {
                    card.hero.logo.clone_from(logo);
                    logo_changed |= shown;
                }
                if card.hero.ratings == ratings
                    && metadata.as_ref().is_none_or(|m| *m == card.hero.metadata)
                    && details
                        .as_ref()
                        .is_none_or(|(d, c)| *d == card.hero.details && *c == card.hero.credit)
                {
                    continue;
                }
                if let Some(metadata) = &metadata {
                    card.hero.metadata.clone_from(metadata);
                }
                card.hero.ratings.clone_from(&ratings);
                if let Some((details, credit)) = &details {
                    card.hero.details.clone_from(details);
                    card.hero.credit.clone_from(credit);
                }
                changed |= shown;
            }
        }
        if changed {
            self.show_hero_text(true)?;
        }
        if logo_changed {
            self.show_logo_slot()?;
            self.tell_host();
            self.request_hero_pictures()?;
        }
        Ok(())
    }

    pub fn set_state(&mut self, state: State) -> Result<()> {
        if state == self.state {
            return Ok(());
        }
        self.state = state;
        self.told = None;
        self.model.set_body(self.body());
        if self.state != State::Content {
            self.dwell.Stop()?;
            if let Some(scene) = &mut self.scene {
                scene.shown = None;
            }
            self.clear_hero()?;
        }
        self.show_overlay()?;
        if self.state == State::Content {
            self.settle()?;
        }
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
        self.request_hero_pictures()
    }

    /// Puts focus on a card without a slide, as a return to the page does.
    pub fn focus_card(&mut self, row: usize, column: usize) -> Result<()> {
        if self.model.focus_card(row, column) {
            self.realise(&mut Vec::new())?;
            self.move_to_targets(false)?;
            self.trim_rows()?;
            self.tell_host();
            self.dwell.Stop()?;
            self.settle()?;
        }
        Ok(())
    }

    /// The focused card's art at rest, in epx from the page's top left: (left, top, width, height); none when the
    /// rows don't have focus. The host anchors the card menu on it.
    pub fn focused_art(&self) -> Option<[f32; 4]> {
        let scene = self.scene.as_ref()?;
        let (row, column) = self.model.card()?;
        let layout = &scene.layout;
        let slots = slots(layout, self.rows.get(row)?.shape);
        Some([
            slots.left + column as f32 * slots.pitch - rail_offset(&self.model, row, slots),
            layout.first_row_line + layout.heading_to_art,
            slots.width,
            slots.height,
        ])
    }

    pub fn set_active(&mut self, active: bool) -> Result<()> {
        if active == self.active {
            return Ok(());
        }
        self.active = active;
        self.move_to_targets(false)?;
        self.show_overlay()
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

    pub fn shown_hero(&self) -> Option<&Hero> {
        let (row, column) = self.scene.as_ref()?.shown?;
        Some(&self.card(row, column)?.hero)
    }

    pub fn place(&self) -> Where {
        let scene = self.scene.as_ref();
        let (row, column) = self.model.hero().unwrap_or_default();
        Where {
            state: match self.state {
                State::Loading => "loading",
                State::Content => "content",
                State::Empty { .. } => "empty",
                State::Error { .. } => "error",
            }
            .to_owned(),
            row,
            column,
            rows: self.rows.len(),
            hero: scene.and_then(|s| s.shown),
            realised_rows: scene.map_or(Vec::new(), |s| s.rows.keys().copied().collect()),
            realised_cards: scene.map_or(0, |s| s.rows.values().map(|r| r.cards.len()).sum()),
            pictures_shown: scene.map_or(0, |s| {
                s.rows
                    .values()
                    .flat_map(|r| r.cards.values())
                    .filter(|c| c.has_picture())
                    .count()
            }),
            pending: self.requests.len(),
            files: self.files.values().filter(|file| file.is_some()).count(),
            wanted: self.wanted.len(),
            backdrops_shown: scene.map_or(0, |s| s.backdrop.len()),
            backdrop_ahead: scene.is_some_and(|s| s.ahead.is_some()),
        }
    }

    /// The page at rest as a Trueline screen (Trueline's README, "A screen"), in epx: the hero's text, and the rows
    /// and cards the clip shows (the focused row is the last: nothing peeks under it, decisions #21). Rows slide and
    /// the hero crossfades: read it after focus has rested.
    pub fn trueline(&self) -> Option<String> {
        let scene = self.scene.as_ref()?;
        let (layout, scale) = (&scene.layout, scene.scale);
        let size = (self.window.0 / scale, self.window.1 / scale);
        let mut screen = Screen::new("Rust landing", layout, size, true);
        let at = |px: [f32; 4]| Rect::from_px(px, scale, (0.0, 0.0));
        hero_items(&mut screen, &scene.logo_marks, &scene.hero_marks, at);
        // The clip the rows show through: the first-row line to the focused row's end, above the safe bottom.
        let line = layout.first_row_line;
        let end = self
            .rows
            .get(self.model.row())
            .map_or(line, |row| {
                line + layout.row_height(slots(layout, row.shape))
            })
            .min(layout.safe_bottom)
            .min(size.1);
        let shown = (0.0, line, size.0, end);
        for (&row, view) in &scene.rows {
            let slots = slots(layout, self.rows[row].shape);
            // Only the shown rail (B.1 rails swap in place).
            let rest = self.model.rest(row);
            let y = line + rest.y;
            let row_box = Rect::new(0.0, y, size.0, layout.row_height(slots));
            if rest.opacity == 0.0 || !row_box.meets(shown) {
                continue;
            }
            let id = format!("row{row}");
            screen.push(Item::new(&id, "row", format!("row {}", row + 1), row_box));
            if let Ok(heading) = view.heading.rect() {
                screen.push(
                    Item::new(
                        format!("{id}-heading"),
                        "heading",
                        format!("heading of row {}", row + 1),
                        Rect::from_px(heading, scale, (0.0, y)),
                    )
                    .with("in", id.as_str())
                    .with("edge", "left"),
                );
            }
            let scroll = rail_offset(&self.model, row, slots);
            let ring = view.rings.at().map(|(x, _)| x);
            for (&column, card) in &view.cards {
                let x = slots.left + column as f32 * slots.pitch;
                let art_at = (x - scroll, y + layout.heading_to_art);
                let art = Rect::new(art_at.0, art_at.1, slots.width, slots.height);
                if !art.meets(shown) {
                    continue;
                }
                let focused = ring == Some((x * scale).round());
                let Ok(parts) = card.trueline_parts(
                    scale,
                    art_at,
                    slots,
                    focused.then_some(layout.focus_reach),
                ) else {
                    continue;
                };
                push_card(&mut screen, &format!("{id}-card{column}"), &id, &parts);
            }
        }
        Some(screen.to_json())
    }

    fn body(&self) -> Body {
        match &self.state {
            State::Content if !self.rows.is_empty() => Body::Rows,
            State::Error { .. }
            | State::Empty {
                button: Some(_), ..
            } => Body::Button,
            _ => Body::Nothing,
        }
    }

    fn recover(&mut self) {
        if !self.rebuilding && self.gfx.is_lost() {
            log::write("graphics device lost: rebuilding the landing");
            self.rebuilding = true;
            self.ui.post_idle(|| {
                with("rebuild", LandingView::rebuild);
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
        self.generation += 1;
        self.root.Children()?.RemoveAll()?;
        self.scene = None;
        Ok(())
    }

    /// A quiet read can change badges, reorder cards or insert rows. Retain unchanged rows
    /// (including pending decodes), and hand the other rows' art straight to its new slots.
    fn replace_rows(
        &mut self,
        rows: &[Row],
        badges: Option<&BadgeStyle>,
    ) -> Result<Vec<(Shape, String, Drawn)>> {
        let mut pictures = Vec::new();
        let Some(scene) = &mut self.scene else {
            return Ok(pictures);
        };
        for (r, mut view) in std::mem::take(&mut scene.rows) {
            let old = &self.rows[r];
            if rows.get(r).is_some_and(|new| {
                old.title == new.title
                    && old.shape == new.shape
                    && old.badges.as_ref().or(self.badges.as_ref())
                        == new.badges.as_ref().or(badges)
                    && view.cards.keys().all(|&c| {
                        new.cards.get(c).is_some_and(|card| {
                            let prev = &old.cards[c];
                            prev.face == card.face
                                && prev.picture == card.picture
                                && prev.explore == card.explore
                        })
                    })
            }) {
                scene.rows.insert(r, view);
                continue;
            }
            scene.rows_scroll.Children()?.Remove(&view.visual)?;
            scene.explore.retain(|&(row, _), _| row != r);
            for (c, card) in &mut view.cards {
                if let Some(id) = card.request {
                    self.loader.cancel(id);
                    self.requests.remove(&id);
                }
                if let (Some(key), Some(drawn)) = (&old.cards[*c].picture, card.take_picture()?) {
                    pictures.push((old.shape, key.clone(), drawn));
                }
            }
        }
        log::write(&format!(
            "landing rows kept {} pictures to move {}",
            scene.rows.len(),
            pictures.len()
        ));
        Ok(pictures)
    }

    /// Called after the host has answered disk hits. Network misses and prefetch never hold Back.
    pub fn artwork_pending(&self) -> bool {
        self.requests.values().any(|target| match target {
            Target::Backdrop(key) | Target::Logo(key) => self.disk_hits.contains(key),
            Target::Card(r, c) => {
                *r == self.model.row()
                    && self.model.rail(*r).on_screen().contains(c)
                    && self.rows[*r].cards[*c]
                        .picture
                        .as_ref()
                        .is_some_and(|key| self.disk_hits.contains(key))
            }
            Target::Ahead(_) => false,
        })
    }

    pub fn return_slot(&self) -> usize {
        self.model
            .hero()
            .map_or(0, |(r, c)| c - self.model.rail(r).first())
    }

    fn build(&mut self) -> Result<()> {
        log::write(&format!("landing scene built {:?}", self.window));
        self.clear()?;
        let layout = Layout::new(XBOX);
        let scale = scale_for(self.window, &XBOX);
        let px = |epx: f32| (epx * scale).round();
        let compositor = self.gfx.compositor.clone();
        let (width, height) = self.window;
        let root = self.root.Children()?;
        root.InsertAtTop(&self.gfx.fill(color::PAGE, width, height)?)?;

        let backdrop = backdrop_layers(&self.gfx, &layout, scale, &root)?;

        let logo = Fading::new(&compositor)?;
        root.InsertAtTop(&logo.parent)?;
        let hero = Fading::new(&compositor)?;
        root.InsertAtTop(&hero.parent)?;

        // §2.3 rule 4: the rows scroll under a clip on the first-row line; between the safe edges they are drawn
        // directly, in the side margins a picture of them through the edge fade. The focused row ends on the safe
        // bottom (rule 3), and nothing shows under it, as on BrowsePage: the clip's bottom is the safe line.
        let line = px(layout.first_row_line);
        let bottom = px(layout.safe_bottom).min(height);
        let (left, right) = (px(layout.safe_left), px(layout.safe_right));
        let rows_clip = compositor.CreateContainerVisual()?;
        rows_clip.SetSize(Vector2 {
            X: width,
            Y: height,
        })?;
        let rows_inset =
            compositor.CreateInsetClipWithInsets(left, line, width - right, height - bottom)?;
        rows_clip.SetClip(&rows_inset)?;
        let rows_host = compositor.CreateContainerVisual()?;
        let rows_scroll = compositor.CreateContainerVisual()?;
        rows_host.Children()?.InsertAtTop(&rows_scroll)?;
        rows_clip.Children()?.InsertAtTop(&rows_host)?;
        root.InsertAtTop(&rows_clip)?;
        let mut edges = Vec::new();
        for (from, to, fade) in [(0.0, left, Fade::ToRight), (right, width, Fade::ToLeft)] {
            let size = Vector2 {
                X: to - from,
                Y: bottom - line,
            };
            let edge = self
                .gfx
                .edge_fade(&rows_host.cast()?, point(from, line), size, fade)?;
            root.InsertAtTop(&edge.visual)?;
            edges.push(edge);
        }
        let overlay = compositor.CreateContainerVisual()?;
        root.InsertAtTop(&overlay)?;
        self.scene = Some(Scene {
            layout,
            scale,
            backdrop,
            logo,
            hero,
            rows_scroll,
            rows_inset,
            rows_height: height,
            rows_bottom: bottom,
            _edges: edges,
            rows: BTreeMap::new(),
            explore: HashMap::new(),
            overlay,
            _overlay: Vec::new(),
            sweep: None,
            shown: None,
            backdrop_shown: None,
            backdrop_request: None,
            logo_shown: None,
            logo_request: None,
            ahead: None,
            ahead_request: None,
            hero_marks: Vec::new(),
            logo_marks: Vec::new(),
        });
        self.show_overlay()?;
        self.refresh(false)?;
        self.settle()
    }

    /// The skeleton, or the empty or error message and its button.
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
        let focused = self.active && self.model.body() == Body::Button;
        match &self.state {
            State::Content => {}
            State::Loading => {
                // The info box's lines and the first rows' heading and cards, in their final places.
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
                let slots = layout.poster;
                let pitch = layout.row_height(&slots) + layout.gap_m;
                let mut top = layout.first_row_line;
                while top < layout.safe_bottom {
                    let heading = (layout.heading.line - layout.heading.size) / 2.0;
                    shapes.push((
                        left,
                        top + heading,
                        layout.synopsis_width / 3.0,
                        layout.heading.size,
                        layout.heading.size / 2.0,
                    ));
                    for column in 0..slots.count {
                        let x = slots.left + column as f32 * slots.pitch;
                        let y = top + layout.heading_to_art;
                        shapes.push((x, y, slots.width, slots.height, slots.radius));
                    }
                    top += pitch;
                }
                for (x, y, w, h, radius) in shapes {
                    let tile = sweep.tile(gfx, (px(x), px(y)), (px(w), px(h)), px(radius))?;
                    children.InsertAtTop(&tile)?;
                }
                scene.sweep = Some(sweep.clock);
            }
            State::Empty {
                heading,
                hint,
                button,
            } => {
                let heading = message_line(gfx, &layout, scale, heading, true)?;
                let hint = (!hint.is_empty())
                    .then(|| message_line(gfx, &layout, scale, hint, false))
                    .transpose()?;
                let block = px(layout.heading.line)
                    + hint
                        .as_ref()
                        .map_or(0.0, |_| px(layout.gap_s + layout.caption.line));
                let y = ((height - block) / 2.0).round();
                centre(&heading, width, y)?;
                if let Some(hint) = &hint {
                    centre(hint, width, y + px(layout.heading.line + layout.gap_s))?;
                }
                for drawn in std::iter::once(heading).chain(hint) {
                    children.InsertAtTop(&drawn.visual)?;
                    scene._overlay.push(drawn);
                }
                if let Some(button) = button {
                    let (pill, label) = pill(gfx, &layout, scale, button, focused)?;
                    let pill_width = pill.Size()?.X;
                    pill.SetOffset(point(
                        ((width - pill_width) / 2.0).round(),
                        y + block + px(layout.gap_m),
                    ))?;
                    children.InsertAtTop(&pill)?;
                    scene._overlay.push(label);
                }
            }
            State::Error { message, button } => {
                let heading = message_line(gfx, &layout, scale, message, true)?;
                let y = ((height - px(layout.heading.line)) / 2.0).round();
                centre(&heading, width, y)?;
                children.InsertAtTop(&heading.visual)?;
                scene._overlay.push(heading);
                let (pill, label) = pill(gfx, &layout, scale, button, focused)?;
                let size = pill.Size()?;
                pill.SetOffset(point(
                    ((width - size.X) / 2.0).round(),
                    y + px(layout.heading.line + layout.gap_m),
                ))?;
                children.InsertAtTop(&pill)?;
                scene._overlay.push(label);
            }
        }
        Ok(())
    }

    fn refresh(&mut self, animate: bool) -> Result<()> {
        self.realise(&mut Vec::new())?;
        self.move_to_targets(animate)?;
        if !animate {
            self.trim_rows()?;
        }
        self.tell_host();
        Ok(())
    }

    fn after_move(&mut self) -> Result<()> {
        self.refresh(true)?;
        let hero = self.model.hero();
        if self.scene.as_ref().is_some_and(|s| s.shown != hero) {
            // TM-5: the hero waits until focus rests.
            self.dwell.Stop()?;
            self.dwell.Start()?;
        }
        Ok(())
    }

    /// The events a change of focus, rows or state gives the host: focus and the pictures wanted.
    fn tell_host(&mut self) {
        let wanted = self.wanted_pictures();
        if wanted != self.wanted {
            self.files.retain(|key, _| wanted.contains(key));
            self.disk_hits.retain(|key| self.files.contains_key(key));
            self.wanted = wanted.clone();
            self.send(Event::WantPictures(wanted));
        }
        let focus = match self.model.body() {
            Body::Rows => self.model.card().and_then(|(row, column)| {
                let card = self.rows.get(row)?.cards.get(column)?;
                Some(((Some(row), column), card.name.clone()))
            }),
            Body::Button => match &self.state {
                State::Error { button, .. }
                | State::Empty {
                    button: Some(button),
                    ..
                } => Some(((None, 0), button.clone())),
                _ => None,
            },
            Body::Nothing => None,
        };
        match focus {
            Some((told, name)) if self.told != Some(told) => {
                self.told = Some(told);
                self.send(Event::Focus {
                    row: told.0,
                    column: told.1,
                    name,
                });
            }
            Some(_) => {}
            None => self.told = None,
        }
    }

    /// The hero's pictures first (backdrop, logo), then the focused row's cards, the next card's backdrop, the other
    /// rows' cards.
    fn wanted_pictures(&self) -> Vec<String> {
        if self.state != State::Content || self.rows.is_empty() {
            return Vec::new();
        }
        let mut keys: Vec<String> = Vec::new();
        let shown = self.scene.as_ref().and_then(|s| s.shown);
        if let Some(hero) = shown.and_then(|(r, c)| self.card(r, c)).map(|c| &c.hero) {
            keys.extend(hero.backdrop.iter().chain(&hero.logo).cloned());
        }
        let focus_row = self.model.row();
        let mut rows: Vec<usize> = self.model.realised_rows().collect();
        rows.sort_by_key(|&row| row.abs_diff(focus_row));
        let cards = |row: usize| {
            self.model
                .rail(row)
                .realised()
                .filter_map(move |column| self.rows[row].cards[column].picture.clone())
        };
        let mut rest = rows.into_iter();
        if let Some(first) = rest.next() {
            keys.extend(cards(first));
        }
        if let Some(ahead) = self.ahead_key() {
            keys.push(ahead);
        }
        for row in rest {
            keys.extend(cards(row));
        }
        let mut seen = BTreeSet::new();
        keys.retain(|key| seen.insert(key.clone()));
        keys
    }

    fn card(&self, row: usize, column: usize) -> Option<&Card> {
        self.rows.get(row)?.cards.get(column)
    }

    /// The backdrop worth decoding ahead while the hero rests: the next card's in the row, else the one before.
    fn ahead_key(&self) -> Option<String> {
        let (row, column) = self.scene.as_ref()?.shown?;
        let current = self.card(row, column)?.hero.backdrop.as_ref();
        [column + 1, column.wrapping_sub(1)]
            .into_iter()
            .filter_map(|c| self.card(row, c))
            .filter_map(|card| card.hero.backdrop.as_ref())
            .find(|key| Some(*key) != current)
            .cloned()
    }

    /// Scroll, rows' strips, rings and captions to where the model is.
    fn move_to_targets(&mut self, animate: bool) -> Result<()> {
        self.generation += 1;
        let generation = self.generation;
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        let (model, motion, rows, gfx) = (&self.model, &self.motion, &self.rows, &self.gfx);
        let active = self.active;
        let (layout, scale) = (scene.layout, scene.scale);
        let px = |epx: f32| (epx * scale).round();
        // B.1 rails swap in place: the stack stays on the first-row line, each row slides and fades to its rest.
        let y = px(layout.first_row_line);
        // Whole rows only (XAML Home): the clip ends under the focused row's captions, never through a heading.
        if let Some(row) = rows.get(model.row()) {
            let end = px(layout.first_row_line + layout.row_height(slots(&layout, row.shape)));
            scene
                .rows_inset
                .SetBottomInset(scene.rows_height - end.min(scene.rows_bottom))?;
        }
        scene.rows_scroll.SetOffset(point(0.0, y))?;
        let explore = &scene.explore;
        let mut start = || -> Result<()> {
            for (&row, view) in &mut scene.rows {
                let slots = slots(&layout, rows[row].shape);
                let x = -px(rail_offset(model, row, slots));
                if animate {
                    motion.slide_x(&view.strip.cast()?, x, timing::SCROLL)?;
                } else {
                    view.strip.SetOffset(point(x, px(layout.heading_to_art)))?;
                }
                let rest = model.rest(row);
                if animate {
                    let visual = view.visual.cast::<Visual>()?;
                    motion.slide_y(&visual, px(rest.y), timing::SCROLL)?;
                    motion.fade(&visual, rest.opacity, timing::SCROLL)?;
                } else {
                    view.visual.SetOffset(point(0.0, px(rest.y)))?;
                    view.visual.SetOpacity(rest.opacity)?;
                }
                let focused = model
                    .card()
                    .filter(|card| active && card.0 == row)
                    .map(|card| card.1);
                view.set_focus(gfx, motion, slots, scale, focused)?;
            }
            for (&(row, column), parts) in explore {
                let on = active && model.card() == Some((row, column));
                parts.set_focused(motion, on)?;
            }
            Ok(())
        };
        if !animate {
            return start();
        }
        self.move_batch = Some(motion.batch(start, move || {
            with("trim", |view| {
                if view.generation == generation {
                    view.trim_rows()?;
                }
                Ok(())
            });
        })?);
        Ok(())
    }

    /// Adds the rows and cards the target shows or may show next.
    fn realise(&mut self, pictures: &mut Vec<(Shape, String, Drawn)>) -> Result<()> {
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        if self.state != State::Content {
            return Ok(());
        }
        let (gfx, model) = (&self.gfx, &self.model);
        let (layout, scale) = (scene.layout, scene.scale);
        let px = |epx: f32| (epx * scale).round();
        for row in model.realised_rows() {
            let data = &self.rows[row];
            let slots = slots(&layout, data.shape);
            let view = match scene.rows.entry(row) {
                std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
                std::collections::btree_map::Entry::Vacant(entry) => {
                    log::write(&format!("landing row rebuilt {row}"));
                    let view = RowView::new(gfx, &layout, scale, &data.title, slots)?;
                    let rest = model.rest(row);
                    view.visual.SetOffset(point(0.0, px(rest.y)))?;
                    view.visual.SetOpacity(rest.opacity)?;
                    let x = -px(rail_offset(model, row, slots));
                    view.strip.SetOffset(point(x, px(layout.heading_to_art)))?;
                    scene.rows_scroll.Children()?.InsertAtTop(&view.visual)?;
                    entry.insert(view)
                }
            };
            for column in model.rail(row).realised() {
                if view.cards.contains_key(&column) {
                    continue;
                }
                let card = &data.cards[column];
                let mut card_view = if card.explore {
                    let face = Face::default();
                    let card_view = CardView::new(gfx, &layout, scale, slots, &face, None)?;
                    let parts = ExploreParts::new(gfx, &card_view, slots, scale)?;
                    scene.explore.insert((row, column), parts);
                    card_view
                } else {
                    CardView::new(
                        gfx,
                        &layout,
                        scale,
                        slots,
                        &card.face,
                        data.badges.as_ref().or(self.badges.as_ref()),
                    )?
                };
                if let Some(key) = &card.picture
                    && let Some(at) = pictures
                        .iter()
                        .position(|(shape, k, _)| *shape == data.shape && k == key)
                {
                    card_view.attach_picture(None, pictures.swap_remove(at).2)?;
                    log::write(&format!("landing card {row}/{column} shown retained"));
                }
                // Beside the strip's start by whole pixels, so every card rests on the pixel grid.
                let x = px(slots.left + column as f32 * slots.pitch);
                card_view.visual.SetOffset(point(x, 0.0))?;
                view.strip.Children()?.InsertAtTop(&card_view.visual)?;
                view.cards.insert(column, card_view);
            }
            // Kept above the cards added since.
            view.rings.raise(&view.strip)?;
        }
        self.request_pictures();
        Ok(())
    }

    /// Drops the rows and cards that are no longer near the target.
    fn trim_rows(&mut self) -> Result<()> {
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        let content = self.state == State::Content;
        let rows: BTreeSet<_> = if content {
            self.model.realised_rows().collect()
        } else {
            BTreeSet::new()
        };
        let mut dropped = Vec::new();
        let gone: Vec<_> = scene
            .rows
            .keys()
            .copied()
            .filter(|row| !rows.contains(row))
            .collect();
        for row in gone {
            if let Some(view) = scene.rows.remove(&row) {
                scene.rows_scroll.Children()?.Remove(&view.visual)?;
                dropped.extend(view.cards.into_values().filter_map(|card| card.request));
            }
            scene.explore.retain(|&(r, _), _| r != row);
        }
        for (&row, view) in &mut scene.rows {
            let keep = self.model.rail(row).realised();
            let gone: Vec<_> = view
                .cards
                .keys()
                .copied()
                .filter(|column| !keep.contains(column))
                .collect();
            for column in gone {
                if let Some(card) = view.cards.remove(&column) {
                    view.strip.Children()?.Remove(&card.visual)?;
                    dropped.extend(card.request);
                }
                scene.explore.remove(&(row, column));
            }
        }
        for id in dropped {
            self.loader.cancel(id);
            self.requests.remove(&id);
        }
        Ok(())
    }

    /// Asks for the decode of every realised card whose file is here.
    fn request_pictures(&mut self) {
        let Some(scene) = &mut self.scene else {
            return;
        };
        let (layout, scale) = (scene.layout, scene.scale);
        let px = |epx: f32| (epx * scale).round();
        let focus_row = self.model.row();
        for (&row, view) in &mut scene.rows {
            let slots = slots(&layout, self.rows[row].shape);
            let size = (px(slots.width) as u32, px(slots.height) as u32);
            let on_screen = self.model.rail(row).on_screen();
            for (&column, card) in &mut view.cards {
                if card.has_picture() || card.request.is_some() {
                    continue;
                }
                let path = self.rows[row].cards[column]
                    .picture
                    .as_ref()
                    .and_then(|key| self.files.get(key))
                    .and_then(Option::as_ref);
                if let Some(path) = path {
                    let distance = row.abs_diff(focus_row) as u32;
                    let priority = 2 * distance + u32::from(!on_screen.contains(&column)) + 1;
                    let id = self.loader.request(path, size, Fit::Centre, priority);
                    self.requests.insert(id, Target::Card(row, column));
                    card.request = Some(id);
                }
            }
        }
    }

    /// Focus rests: the hero shows the focused card, and its pictures (and the next backdrop) are asked for.
    fn settle(&mut self) -> Result<()> {
        let hero = self.model.hero().filter(|_| self.state == State::Content);
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        if scene.shown == hero {
            return Ok(());
        }
        scene.shown = hero;
        let Some((row, column)) = hero else {
            return self.clear_hero();
        };
        log::write(&format!("landing hero shown {row}/{column}"));
        self.show_hero_text(false)?;
        self.show_logo_slot()?;
        self.tell_host();
        self.request_hero_pictures()?;
        if let Some(card) = self.card(row, column).filter(|card| !card.explore) {
            self.send(Event::Hero {
                row,
                column,
                id: card.id.clone(),
            });
        }
        Ok(())
    }

    /// Takes the hero away (no rows): its text, logo and backdrop, and what was decoded for them.
    fn clear_hero(&mut self) -> Result<()> {
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        for request in [
            scene.backdrop_request.take(),
            scene.logo_request.take(),
            scene.ahead_request.take(),
        ]
        .into_iter()
        .flatten()
        {
            self.loader.cancel(request.0);
            self.requests.remove(&request.0);
        }
        scene.ahead = None;
        scene.backdrop_shown = None;
        scene.logo_shown = None;
        for fading in [&mut scene.backdrop, &mut scene.logo, &mut scene.hero] {
            fading.clear()?;
        }
        scene.hero_marks.clear();
        scene.logo_marks.clear();
        Ok(())
    }

    /// The metadata line, synopsis and details line of the hero's card. `again`: the same card with more known, which
    /// replaces the text without a crossfade.
    fn show_hero_text(&mut self, again: bool) -> Result<()> {
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        let Some((row, column)) = scene.shown else {
            return Ok(());
        };
        let Some(card) = self.rows.get(row).and_then(|r| r.cards.get(column)) else {
            return Ok(());
        };
        let mut marks = Vec::new();
        let drawn = hero_text(
            &self.gfx,
            &scene.layout,
            scene.scale,
            &card.hero,
            &mut marks,
        )?;
        scene.hero_marks = marks;
        let ms = if again { 0 } else { timing::FOCUS };
        scene
            .hero
            .show(&self.gfx, &self.motion, drawn, true, ms, |id| {
                with("hero fade", |view| match &mut view.scene {
                    Some(scene) => scene.hero.ended(id),
                    None => Ok(()),
                });
            })
    }

    /// The logo slot for the hero's card: its title when it has no logo; empty while the logo is on its way.
    fn show_logo_slot(&mut self) -> Result<()> {
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        let Some(card) = scene
            .shown
            .and_then(|(r, c)| self.rows.get(r)?.cards.get(c))
        else {
            return Ok(());
        };
        if card.hero.logo.is_some()
            && scene.logo_request.as_ref().map(|r| &r.1) == card.hero.logo.as_ref()
        {
            return Ok(());
        }
        if let Some((id, _)) = scene.logo_request.take() {
            self.loader.cancel(id);
            self.requests.remove(&id);
        }
        let logo = card.hero.logo.clone();
        if logo.is_some() && logo == scene.logo_shown {
            return Ok(());
        }
        let failed = logo
            .as_ref()
            .is_some_and(|key| matches!(self.files.get(key), Some(None)));
        let mut marks = Vec::new();
        let drawn = if logo.is_none() || failed {
            title(
                &self.gfx,
                &scene.layout,
                scene.scale,
                &card.hero,
                &mut marks,
            )?
        } else {
            Vec::new()
        };
        scene.logo_marks = marks;
        scene.logo_shown = None;
        // An empty first layer would make even the first cached logo a crossfade.
        if drawn.is_empty() && scene.logo.len() == 0 {
            return Ok(());
        }
        show_fading(
            &self.gfx,
            &self.motion,
            &mut scene.logo,
            drawn,
            true,
            Slot::Logo,
        )
    }

    /// Asks for the decodes of the hero's backdrop and logo and of the backdrop ahead, whose files are here.
    fn request_hero_pictures(&mut self) -> Result<()> {
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        let Some(hero) = scene
            .shown
            .and_then(|(r, c)| self.rows.get(r)?.cards.get(c))
            .map(|card| card.hero.clone())
        else {
            return Ok(());
        };
        let (layout, scale) = (scene.layout, scene.scale);
        let px = |epx: f32| (epx * scale).round();
        let backdrop_size = (
            px(layout.backdrop.width) as u32,
            px(layout.backdrop.height) as u32,
        );
        let file = |key: &String| self.files.get(key).cloned().flatten();
        // The backdrop: from the one decoded ahead when it is that, else decoded now.
        if hero.backdrop != scene.backdrop_shown
            && scene.backdrop_request.as_ref().map(|r| &r.1) != hero.backdrop.as_ref()
        {
            if let Some((id, _)) = scene.backdrop_request.take() {
                self.loader.cancel(id);
                self.requests.remove(&id);
            }
            match &hero.backdrop {
                Some(key) if scene.ahead.as_ref().is_some_and(|(k, _)| k == key) => {
                    let (key, drawn) = scene.ahead.take().expect("checked");
                    log::write(if self.disk_hits.contains(&key) {
                        "landing backdrop cached"
                    } else {
                        "landing backdrop loaded"
                    });
                    scene.backdrop_shown = Some(key);
                    show_fading(
                        &self.gfx,
                        &self.motion,
                        &mut scene.backdrop,
                        vec![drawn],
                        false,
                        Slot::Backdrop,
                    )?;
                }
                Some(key) => {
                    if let Some(path) = file(key) {
                        let id = self.loader.request(&path, backdrop_size, Fit::TopRight, 0);
                        self.requests.insert(id, Target::Backdrop(key.clone()));
                        scene.backdrop_request = Some((id, key.clone()));
                    }
                }
                None => {
                    // No backdrop: the page shows through.
                    scene.backdrop_shown = None;
                    show_fading(
                        &self.gfx,
                        &self.motion,
                        &mut scene.backdrop,
                        Vec::new(),
                        true,
                        Slot::Backdrop,
                    )?;
                }
            }
        }
        if let Some(key) = &hero.logo
            && scene.logo_shown.as_ref() != Some(key)
            && scene.logo_request.is_none()
        {
            match self.files.get(key) {
                Some(Some(path)) => {
                    let size = (
                        px(layout.logo_width) as u32,
                        px(layout.logo.height()) as u32,
                    );
                    let id = self.loader.request(path, size, Fit::Inside, 0);
                    self.requests.insert(id, Target::Logo(key.clone()));
                    scene.logo_request = Some((id, key.clone()));
                }
                Some(None) => {
                    // No logo after all: the title stands in.
                    let mut marks = Vec::new();
                    let drawn = title(&self.gfx, &layout, scale, &hero, &mut marks)?;
                    scene.logo_marks = marks;
                    scene.logo_shown = Some(key.clone());
                    show_fading(
                        &self.gfx,
                        &self.motion,
                        &mut scene.logo,
                        drawn,
                        true,
                        Slot::Logo,
                    )?;
                }
                None => {}
            }
        }
        // One backdrop ahead at most: any other is dropped.
        let ahead = {
            let (row, column) = scene.shown.unwrap_or_default();
            let current = hero.backdrop.as_ref();
            [column + 1, column.wrapping_sub(1)]
                .into_iter()
                .filter_map(|c| self.rows.get(row)?.cards.get(c))
                .filter_map(|card| card.hero.backdrop.as_ref())
                .find(|key| Some(*key) != current)
                .cloned()
        };
        if scene
            .ahead
            .as_ref()
            .is_some_and(|(k, _)| Some(k) != ahead.as_ref())
        {
            scene.ahead = None;
        }
        if scene
            .ahead_request
            .as_ref()
            .is_some_and(|(_, k)| Some(k) != ahead.as_ref())
            && let Some((id, _)) = scene.ahead_request.take()
        {
            self.loader.cancel(id);
            self.requests.remove(&id);
        }
        if let Some(key) = ahead
            && scene.ahead.is_none()
            && scene.ahead_request.is_none()
            && scene.backdrop_shown.as_ref() != Some(&key)
            && let Some(path) = file(&key)
        {
            let id = self.loader.request(&path, backdrop_size, Fit::TopRight, 8);
            self.requests.insert(id, Target::Ahead(key.clone()));
            scene.ahead_request = Some((id, key));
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
                Err(error) => log::write(&format!("picture of {target:?}: {error}")),
            }
            if budget.spent() {
                self.ui.post_idle(|| {
                    with("pictures", LandingView::show_pictures);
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
            Target::Card(row, column) => {
                let card = scene
                    .rows
                    .get_mut(&row)
                    .and_then(|view| view.cards.get_mut(&column))
                    .filter(|card| card.request == Some(id));
                if let Some(card) = card {
                    card.request = None;
                    let cached = self.rows[row].cards[column]
                        .picture
                        .as_ref()
                        .is_some_and(|key| self.disk_hits.contains(key));
                    card.attach_picture(
                        (!cached).then_some(&self.motion),
                        self.gfx.picture(pixels)?,
                    )?;
                    log::write(&format!(
                        "landing card {row}/{column} shown {}",
                        if cached { "cached" } else { "loaded" }
                    ));
                }
            }
            Target::Backdrop(key) => {
                if scene.backdrop_request.as_ref().is_some_and(|r| r.0 == id) {
                    scene.backdrop_request = None;
                    log::write(if self.disk_hits.contains(&key) {
                        "landing backdrop cached"
                    } else {
                        "landing backdrop loaded"
                    });
                    scene.backdrop_shown = Some(key);
                    let drawn = self.gfx.backdrop(pixels, scene.layout.backdrop)?;
                    show_fading(
                        &self.gfx,
                        &self.motion,
                        &mut scene.backdrop,
                        vec![drawn],
                        false,
                        Slot::Backdrop,
                    )?;
                    // The next one may be decoded ahead now.
                    return self.request_hero_pictures();
                }
            }
            Target::Logo(key) => {
                if scene.logo_request.as_ref().is_some_and(|r| r.0 == id) {
                    scene.logo_request = None;
                    log::write(if self.disk_hits.contains(&key) {
                        "landing logo cached"
                    } else {
                        "landing logo loaded"
                    });
                    scene.logo_shown = Some(key);
                    let drawn = self.gfx.picture(pixels)?;
                    // Bottom left in the logo slot.
                    let px = |epx: f32| (epx * scene.scale).round();
                    drawn.place(
                        px(scene.layout.content_left),
                        px(scene.layout.logo.bottom) - pixels.height as f32,
                    )?;
                    scene.logo_marks = vec![(Part::Logo, drawn.rect()?)];
                    show_fading(
                        &self.gfx,
                        &self.motion,
                        &mut scene.logo,
                        vec![drawn],
                        true,
                        Slot::Logo,
                    )?;
                }
            }
            Target::Ahead(key) => {
                if scene.ahead_request.as_ref().is_some_and(|r| r.0 == id) {
                    scene.ahead_request = None;
                    scene.ahead = Some((key, self.gfx.backdrop(pixels, scene.layout.backdrop)?));
                }
            }
        }
        Ok(())
    }
}

/// Which crossfade a layer's end is for.
#[derive(Clone, Copy)]
enum Slot {
    Backdrop,
    Logo,
}

/// Shows `drawn` in `fading`, crossfading from what was there.
fn show_fading(
    gfx: &Graphics,
    motion: &Motion,
    fading: &mut Fading,
    drawn: Vec<Drawn>,
    out: bool,
    slot: Slot,
) -> Result<()> {
    let ms = match slot {
        Slot::Backdrop => timing::BACKDROP,
        Slot::Logo => timing::FOCUS,
    };
    let showing = matches!(slot, Slot::Backdrop) && !drawn.is_empty();
    fading.show(gfx, motion, drawn, out, ms, move |id| {
        with("fade", |view| match &mut view.scene {
            Some(scene) => match slot {
                Slot::Backdrop => scene.backdrop.ended(id),
                Slot::Logo => scene.logo.ended(id),
            },
            None => Ok(()),
        });
    })?;
    if showing {
        log::write("landing backdrop shown (horizontal and vertical scrims attached)");
    }
    Ok(())
}

/// B.1 item 3: the crossfade layer for pictures drawn with their scrims.
pub(super) fn backdrop_layers(
    gfx: &Graphics,
    layout: &Layout,
    scale: f32,
    root: &windows::UI::Composition::VisualCollection,
) -> Result<Fading> {
    let px = |epx: f32| (epx * scale).round();
    let b = layout.backdrop;
    let backdrop = Fading::new(&gfx.compositor)?;
    backdrop.parent.SetOffset(point(px(b.left), 0.0))?;
    root.InsertAtTop(&backdrop.parent)?;
    Ok(backdrop)
}

/// The hero's metadata line, synopsis and details line (ui-pages.md B.1), each part's box in `marks`.
pub(super) fn hero_text(
    gfx: &Graphics,
    layout: &Layout,
    scale: f32,
    hero: &Hero,
    marks: &mut Vec<Mark>,
) -> Result<Vec<Drawn>> {
    let px = |epx: f32| (epx * scale).round();
    let (left, width) = (px(layout.content_left), px(layout.synopsis_width));
    let body = |text, color, lines| Text {
        text,
        font: Font::Regular,
        size: layout.body.size * scale,
        line: px(layout.body.line),
        color,
        max_width: width,
        max_lines: lines,
        spacing: 0.0,
    };
    let mut drawn = metadata_line(
        gfx,
        layout,
        scale,
        hero,
        (left, px(layout.metadata.top)),
        &mut *marks,
    )?;
    if !hero.synopsis.is_empty() {
        let line = gfx.text(&body(&hero.synopsis, color::PRIMARY, 2))?;
        line.place(left, px(layout.synopsis.top))?;
        gfx.shadowed(&line, &art_shades(layout, scale))?;
        marks.push((Part::Synopsis, line.rect()?));
        drawn.push(line);
    }
    // The details line's parts (DetailsLine joins them with " · "), spaced by rule 8.
    let mut parts: Vec<&str> = hero
        .details
        .split(" · ")
        .filter(|part| !part.is_empty())
        .collect();
    let alert = !hero.alert.is_empty();
    if alert {
        parts.push(&hero.alert);
    }
    let style = body("", color::QUATERNARY, 1);
    let mut first = None;
    if !hero.credit.is_empty() && parts.first() == Some(&hero.credit.as_str()) {
        // Owner decision 27: the playback parts always show whole, the credit is cut before its dot.
        let of = |text| Text { text, ..style };
        let gap = separator_gap(gfx.advance(&of(" "))?);
        let dot = gfx.advance(&of("·"))?;
        let rest = parts[1..]
            .iter()
            .map(|part| gfx.advance(&of(part)))
            .collect::<Result<Vec<_>>>()?;
        match first_gives_way(
            gfx.advance(&of(parts[0]))?,
            &rest,
            gap,
            dot,
            style.max_width,
        ) {
            Some(room) => first = Some(room),
            None => {
                parts.remove(0);
            }
        }
    }
    drawn.extend(joined_text(
        gfx,
        &parts,
        style,
        (first, alert),
        (left, px(layout.details.top)),
        &art_shades(layout, scale),
        (Part::DetailText, Part::DetailDot, marks),
    )?);
    Ok(drawn)
}

/// The title in the logo slot (Inter Tight Black, bottom on the slot's bottom): two lines, or one and its subtitle
/// under it (TitleBlock.SetTitle), each under the title's own shadow.
pub(super) fn title(
    gfx: &Graphics,
    layout: &Layout,
    scale: f32,
    hero: &Hero,
    marks: &mut Vec<Mark>,
) -> Result<Vec<Drawn>> {
    let px = |epx: f32| (epx * scale).round();
    let shades = Shade {
        color: 0,
        opacity: TITLE_SHADOW.0,
        blur: TITLE_SHADOW.1 * scale,
        y: TITLE_SHADOW.2 * scale,
    };
    let (left, bottom) = (px(layout.content_left), px(layout.logo.bottom));
    let mut drawn = Vec::new();
    let mut bottom_of_title = bottom;
    if !hero.subtitle.is_empty() {
        let size = layout.heading.size * scale;
        let subtitle = gfx.text(&Text {
            text: &hero.subtitle,
            font: Font::Title,
            size,
            line: px(layout.heading.line),
            color: SUBTITLE_COLOR,
            max_width: px(layout.logo_width),
            max_lines: 1,
            spacing: SUBTITLE_SPACING * size,
        })?;
        let top = bottom - (subtitle.height - 2 * subtitle.inset) as f32;
        subtitle.place(left, top)?;
        gfx.shadowed(&subtitle, &shades)?;
        bottom_of_title = top;
        marks.push((Part::Subtitle, subtitle.rect()?));
        drawn.push(subtitle);
    }
    let title = gfx.text(&Text {
        text: &hero.title,
        font: Font::Title,
        // TitleBlock's LayoutV2: tokens `text.page_title`, at most two lines in `logo_max_width`.
        size: layout.page_title.size * scale,
        line: px(layout.page_title.line),
        color: color::PRIMARY,
        max_width: px(layout.logo_width),
        max_lines: if hero.subtitle.is_empty() { 2 } else { 1 },
        spacing: 0.0,
    })?;
    title.place(
        left,
        bottom_of_title - (title.height - 2 * title.inset) as f32,
    )?;
    gfx.shadowed(&title, &shades)?;
    marks.insert(0, (Part::Title, title.rect()?));
    drawn.insert(0, title);
    Ok(drawn)
}

/// One line of text parts joined by dots (§2.3 rule 8) from `left`, no wider than `style.max_width`: a part that no
/// longer fits is cut with an ellipsis, and one with no room left goes with its dot. `first`: the first part's width
/// when it must give way to the others (cut with an ellipsis to it).
fn joined_text(
    gfx: &Graphics,
    parts: &[&str],
    style: Text,
    (first, alert): (Option<f32>, bool),
    (left, top): (f32, f32),
    shades: &Shade,
    (text_part, dot_part, marks): (Part, Part, &mut Vec<Mark>),
) -> Result<Vec<Drawn>> {
    let width = style.max_width;
    let of = |text| Text { text, ..style };
    let gap = separator_gap(gfx.advance(&of(" "))?);
    let dot_width = gfx.advance(&of("·"))?;
    let mut parts: Vec<std::borrow::Cow<str>> = parts.iter().map(|&part| part.into()).collect();
    let mut widths = parts
        .iter()
        .map(|part| {
            gfx.advance(&Text {
                text: part,
                ..style
            })
        })
        .collect::<Result<Vec<_>>>()?;
    // A first part that gives way is cut here, and placed by its cut advance: the gap after it stays the line's gap.
    if let (Some(first), Some(width)) = (first, widths.first_mut())
        && *width > first
    {
        let shown = cut(&parts[0], first, |text| {
            gfx.advance(&Text { text, ..style })
        })?;
        *width = gfx.advance(&Text {
            text: &shown,
            ..style
        })?;
        parts[0] = shown.into();
    }
    if parts.first().is_some_and(|part| part.is_empty()) {
        parts.remove(0);
        widths.remove(0);
    }
    let placed = join(left, &widths, gap, dot_width);
    let mut drawn = Vec::new();
    for (i, (part, &at)) in parts.iter().zip(&placed.parts).enumerate() {
        let room = left + width - at;
        // Less room than a dot's worth: the part is left out, with its dot.
        if room < dot_width + 2.0 * gap {
            break;
        }
        if i > 0 {
            let separator = gfx.text(&of("·"))?;
            separator.place(placed.dots[i - 1], top)?;
            gfx.shadowed(&separator, shades)?;
            marks.push((dot_part, separator.rect()?));
            drawn.push(separator);
        }
        let color = if alert && i + 1 == parts.len() {
            color::DESTRUCTIVE
        } else {
            style.color
        };
        let line = gfx.text(&Text {
            text: part,
            max_width: room,
            color,
            ..style
        })?;
        line.place(at, top)?;
        gfx.shadowed(&line, shades)?;
        marks.push((text_part, line.rect()?));
        drawn.push(line);
        if widths[i] > room {
            break;
        }
    }
    Ok(drawn)
}

/// Text on artwork (ui-tokens.md "Text on artwork shadow", one layer since 12-11): the tokens' black 45 %, 0.5u down,
/// 1.5u blur, as the layout snapped them.
pub(super) fn art_shades(layout: &Layout, scale: f32) -> Shade {
    Shade {
        color: color::ARTWORK_SHADOW,
        opacity: color::ARTWORK_SHADOW_ALPHA,
        blur: layout.artwork_shadow_blur * scale,
        y: layout.artwork_shadow_y * scale,
    }
}

/// Gives a closure that makes a [`Text`] of a borrowed string the signature that lets it borrow any.
fn texts_of<F: for<'a> Fn(&'a str, f32) -> Text<'a>>(make: F) -> F {
    make
}

fn scores_of<F: for<'a> Fn(&'a str, u32) -> Text<'a>>(make: F) -> F {
    make
}

/// The metadata line (ui-pages.md B.1): its text, then a dot and a box for each score shown. A line too long drops
/// the second score, then genres down to the first, and only then cuts its text.
pub(super) fn metadata_line(
    gfx: &Graphics,
    layout: &Layout,
    scale: f32,
    hero: &Hero,
    (left, top): (f32, f32),
    marks: &mut Vec<Mark>,
) -> Result<Vec<Drawn>> {
    let px = |epx: f32| (epx * scale).round();
    let unit = layout.platform.height / 270.0;
    let width = px(layout.synopsis_width);
    let line = px(layout.body.line);
    let text = texts_of(|text, max_width: f32| Text {
        text,
        font: Font::Regular,
        size: layout.body.size * scale,
        line,
        color: color::SECONDARY,
        max_width: max_width.max(1.0),
        max_lines: 1,
        spacing: 0.0,
    });
    let (box_height, pad, radius, edge) = (
        px(7.0 * unit),
        px(2.0 * unit),
        px(1.5 * unit),
        (0.5 * unit * scale).max(1.0),
    );
    let score = scores_of(|text, ink: u32| Text {
        text,
        font: Font::Bold,
        size: layout.caption.size * scale,
        line: box_height,
        color: ink,
        max_width: width,
        max_lines: 1,
        spacing: 0.0,
    });
    // §2.3 rule 8: every dot has two spaces' advance on each side, to a word's advance end or a box's outline.
    let dot = "·";
    let gap = separator_gap(gfx.advance(&text(" ", width))?);
    let dot_width = gfx.advance(&text(dot, width))?;
    let mut boxes = Vec::new();
    for rating in &hero.ratings {
        let ink_width = gfx.text_width(&score(&rating.text, rating.ink))?;
        let sample = match &rating.sample {
            Some(sample) => gfx.text_width(&score(sample, rating.ink))?,
            None => 0.0,
        };
        boxes.push((rating, ink_width.max(sample).ceil() + 2.0 * pad));
    }
    let texts: Vec<&str> = if hero.metadata.is_empty() {
        vec![""]
    } else {
        hero.metadata.iter().map(String::as_str).collect()
    };
    let text_width = |i: usize| -> Result<f32> {
        let t = texts[i];
        if t.is_empty() {
            return Ok(0.0);
        }
        // Its own parts (" · " in the host's text) joined by rule 8, as the boxes are.
        let parts = t
            .split(" · ")
            .map(|part| gfx.advance(&text(part, width)))
            .collect::<Result<Vec<_>>>()?;
        Ok(joined_width(&parts, gap, dot_width))
    };
    // The line's parts: its text (when there is one), then the boxes shown.
    let widths = |text: f32, shown: usize| -> Vec<f32> {
        (text > 0.0)
            .then_some(text)
            .into_iter()
            .chain(boxes.iter().take(shown).map(|(_, w)| *w))
            .collect()
    };
    let mut shown = boxes.len();
    let mut genres = 0;
    let fits = |genres: usize, shown: usize| -> Result<bool> {
        Ok(joined_width(&widths(text_width(genres)?, shown), gap, dot_width) <= width)
    };
    if shown > 1 && !fits(genres, shown)? {
        shown = 1;
    }
    while genres + 1 < texts.len() && !fits(genres, shown)? {
        genres += 1;
    }
    let first = texts[genres];
    // A text still too long is cut to what the boxes and their dots leave.
    let boxes_room = joined_width(&widths(0.0, shown), gap, dot_width)
        + if shown > 0 {
            2.0 * gap + dot_width.ceil()
        } else {
            0.0
        };
    let room = (width - boxes_room).floor();
    let first_width = if first.is_empty() {
        0.0
    } else {
        text_width(genres)?.min(room)
    };
    let placed = join(left, &widths(first_width, shown), gap, dot_width);
    let mut drawn = Vec::new();
    let mut parts = placed.parts.iter().copied();
    if !first.is_empty() {
        let pieces: Vec<&str> = first.split(" · ").collect();
        drawn.extend(joined_text(
            gfx,
            &pieces,
            text("", room),
            (None, false),
            (parts.next().unwrap_or(left), top),
            &art_shades(layout, scale),
            (Part::MetaText, Part::MetaDot, &mut *marks),
        )?);
    }
    for &at in &placed.dots {
        let separator = gfx.text(&text(dot, width))?;
        separator.place(at, top)?;
        gfx.shadowed(&separator, &art_shades(layout, scale))?;
        marks.push((Part::MetaDot, separator.rect()?));
        drawn.push(separator);
    }
    let box_top = top + ((line - box_height) / 2.0).round();
    for ((rating, box_width), x) in boxes.iter().take(shown).zip(parts) {
        let ink_text = score(&rating.text, rating.ink);
        let label = gfx.text_ink(
            &Text {
                max_width: box_width - 2.0 * pad,
                ..ink_text
            },
            rating.ink_to,
        )?;
        // The box: its fill at its corners, the outline inside its edge, the score centred.
        let surface = gfx.draw_box(
            (*box_width, box_height),
            radius,
            rating.fill,
            (rating.outline, edge),
        )?;
        surface.place(x, box_top)?;
        marks.push((Part::Rating, surface.rect()?));
        drawn.push(surface);
        let ink = label.visual.Size()?.X - 2.0 * label.inset as f32;
        label.place(x + ((box_width - ink) / 2.0).round(), box_top)?;
        marks.push((Part::Score, label.rect()?));
        drawn.push(label);
    }
    Ok(drawn)
}

impl ExploreParts {
    /// Draws the Explore all card's face over `card`'s art: the surface, the circle with its arrow, the label.
    fn new(gfx: &Graphics, card: &CardView, slots: &Slots, scale: f32) -> Result<Self> {
        let px = |epx: f32| (epx * scale).round();
        let (width, height) = (px(slots.width), px(slots.height));
        let parts = card.art.Children()?;
        // Over the page itself, not the card's rest fill.
        parts.RemoveAll()?;
        let surface = gfx.fill(color::PRIMARY, width, height)?;
        surface.SetOpacity(explore::SURFACE.0)?;
        parts.InsertAtTop(&surface)?;
        let side = px(explore::CIRCLE_SIDE);
        let label = gfx.text(&Text {
            text: "Explore all",
            font: Font::Semibold,
            size: explore::LABEL_SIZE * scale,
            line: px(explore::LABEL_LINE),
            color: color::PRIMARY,
            max_width: width,
            max_lines: 1,
            spacing: 0.0,
        })?;
        let block = side + px(explore::GAP) + px(explore::LABEL_LINE);
        let top = ((height - block) / 2.0).round();
        let circle = gfx.fill(color::PRIMARY, side, side)?;
        circle.SetClip(&gfx.rounded_clip(side, side, side / 2.0)?)?;
        circle.SetOffset(point(((width - side) / 2.0).round(), top))?;
        circle.SetOpacity(explore::CIRCLE.0)?;
        parts.InsertAtTop(&circle)?;
        let arrow_side = px(explore::ARROW);
        let arrow = gfx.glyph(Glyph::Arrow, arrow_side, color::PRIMARY)?;
        arrow.place(
            ((width - arrow_side) / 2.0).round(),
            top + ((side - arrow_side) / 2.0).round(),
        )?;
        parts.InsertAtTop(&arrow.visual)?;
        let ink = label.visual.Size()?.X - 2.0 * label.inset as f32;
        label.place(((width - ink) / 2.0).round(), top + side + px(explore::GAP))?;
        label.visual.SetOpacity(explore::LABEL.0)?;
        parts.InsertAtTop(&label.visual)?;
        Ok(Self {
            surface,
            circle,
            label,
            _arrow: arrow,
        })
    }

    fn set_focused(&self, motion: &Motion, focused: bool) -> Result<()> {
        let pick = |(rest, on): (f32, f32)| if focused { on } else { rest };
        motion.fade(&self.surface.cast()?, pick(explore::SURFACE), timing::FOCUS)?;
        motion.fade(&self.circle.cast()?, pick(explore::CIRCLE), timing::FOCUS)?;
        motion.fade(
            &self.label.visual.cast()?,
            pick(explore::LABEL),
            timing::FOCUS,
        )
    }
}

fn slots(layout: &Layout, shape: Shape) -> &Slots {
    match shape {
        Shape::Poster => &layout.poster,
        Shape::Wide => &layout.wide,
    }
}

/// How far row `row` is scrolled, in epx.
fn rail_offset(model: &Landing, row: usize, slots: &Slots) -> f32 {
    model.rail(row).first() as f32 * slots.pitch
}

/// The hero's items: the logo or title, then each line on the left edge (§2.3 rule 1); the metadata line's and the
/// details line's parts equally spaced (rule 8), the score boxes alike and level with the line's text, each score
/// centred in its box.
pub(super) fn hero_items(
    screen: &mut Screen,
    logo: &[Mark],
    hero: &[Mark],
    at: impl Fn([f32; 4]) -> Rect,
) {
    for (k, &(part, px)) in logo.iter().enumerate() {
        let (kind, name) = match part {
            Part::Logo => ("whole", "logo"),
            Part::Subtitle => ("text", "subtitle"),
            _ => ("text", "title"),
        };
        let mut item = Item::new(format!("logo{k}"), kind, name, at(px)).with("edge", "left");
        if kind == "text" {
            item = item.with("ink", true);
        }
        screen.push(item);
    }
    for (line, text, dot, name) in [
        ("metadata", Part::MetaText, Part::MetaDot, "metadata line"),
        ("details", Part::DetailText, Part::DetailDot, "details line"),
    ] {
        let parts: Vec<(Part, Rect)> = hero
            .iter()
            .filter(|(p, _)| *p == text || *p == dot || (line == "metadata" && *p == Part::Rating))
            .map(|&(p, px)| (p, at(px)))
            .collect();
        let Some(whole) = parts.iter().map(|(_, r)| *r).reduce(|a, b| a.union(&b)) else {
            continue;
        };
        screen.push(Item::new(line, "line", name, whole).with("edge", "left"));
        let first_text = hero.iter().position(|(p, _)| *p == text);
        let mut rating = 0;
        for (k, &(p, rect)) in parts.iter().enumerate() {
            let id = format!("{line}{k}");
            let item = match p {
                Part::Rating => {
                    let mut item = Item::new(format!("rating{rating}"), "badge", "score box", rect)
                        .with("alike", "score boxes");
                    if first_text.is_some() {
                        item = item.with("level", format!("{line}0"));
                    }
                    rating += 1;
                    item
                }
                p if p == dot => Item::new(id, "text", "dot", rect),
                _ => Item::new(id, "text", format!("{name} text"), rect),
            };
            screen.push(item.with("spaced", line));
        }
    }
    let scores = hero.iter().filter(|(p, _)| *p == Part::Score);
    for (k, &(_, px)) in scores.enumerate() {
        screen.push(
            Item::new(format!("rating{k}-score"), "text", "score", at(px))
                .with("in", format!("rating{k}"))
                .with("centre", "xy")
                .with("ink", true),
        );
    }
    for &(_, px) in hero.iter().filter(|(p, _)| *p == Part::Synopsis) {
        screen.push(
            Item::new("synopsis", "text", "synopsis", at(px))
                .with("edge", "left")
                .with("ink", true),
        );
    }
}
