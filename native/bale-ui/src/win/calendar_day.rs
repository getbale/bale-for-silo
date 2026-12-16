//! The Calendar's day under the strip (ui-pages.md B.2 item 6; CalendarPage): the selected day's releases as a grid of
//! wide cards (title, then the episode code and time), or the loading tiles, the empty day, or the error with Retry.
//! The host chooses each card's art (CalendarArtwork) and sends it by key: a picture covering the card (a still or wide
//! art), the poster fitted inside it, or a logo over its poster blurred and dimmed. Focus and scroll are the grid
//! pages' (crate::grid): rows rest on two lines and scroll by whole rows.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use windows::UI::Composition::ContainerVisual;
use windows_core::{Interface, Result};
use windows_numerics::Vector2;

use super::card::{CardView, Rings};
use super::gfx::{Drawn, Graphics, point};
use super::grid::{Sweep, pill};
use super::motion::Motion;
use super::pictures::{Fit, Loader, Pixels};
use super::text::{Font, Text};
use crate::art::TitleArtLook;
use crate::card::Face;
use crate::grid::{Body as GridBody, Grid, Move};
use crate::icon::Icon;
use crate::input::Action;
use crate::layout::{Layout, Slots, color, timing};
use crate::log;

/// SkylineMediaCardSubtitleStyle: white at 32 %; the empty state's icon at 50 % (CalendarEmptyIconOpacity).
const SUBTITLE_ALPHA: f32 = 0.32;
const EMPTY_ICON_ALPHA: f32 = 0.50;
/// LoadingSkeleton.Rows: the rows of tiles while a day loads.
const LOADING_ROWS: usize = 3;

/// A card's art as the host chose it.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Art {
    /// Nothing (yet): the card's rest fill.
    #[default]
    None,
    /// An episode's still or the title's wide art, covering the card.
    Cover(String),
    /// The whole poster, fitted inside the card (no logo to show).
    Poster(String),
    /// The title's logo centred over its poster blurred and dimmed, or over the rest fill.
    Title {
        logo: String,
        background: Option<String>,
    },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Release {
    pub id: String,
    pub title: String,
    /// "S03E05 · 9:00 PM", a movie's release kind.
    pub caption: String,
    pub name: String,
    pub art: Art,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Body {
    #[default]
    Loading,
    /// "Nothing scheduled for {date}.": the text before the date, the date (primary, 600), the text after.
    Empty(String, String, String),
    /// The message and Retry's label.
    Error(String, String),
    Cards(Vec<Release>),
}

/// The places as the host's layout has them, in epx.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Places {
    /// The first row's art top, the columns' lefts, the card's width, height and corner, the row pitch.
    pub top: f32,
    pub lefts: Vec<f32>,
    pub card: (f32, f32, f32),
    pub pitch: f32,
    /// The empty and error states' area (its top and bottom), centred in it; the empty icon's size.
    pub area: (f32, f32),
    pub icon: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Day {
    /// The day shown: another day starts at its first card, unscrolled.
    pub key: String,
    pub body: Body,
    pub places: Places,
}

/// What an input on the day did, for the view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DayMove {
    Nothing,
    Moved,
    Open(usize),
    Retry,
    /// Up from the first row, or Back: focus goes to the strip.
    Leave,
}

struct Placed {
    card: CardView,
    _subtitle: Drawn,
}

pub struct DayGrid {
    container: ContainerVisual,
    scroll: ContainerVisual,
    day: Day,
    model: Grid,
    cards: BTreeMap<usize, Placed>,
    rings: Option<Rings>,
    statics: Vec<Drawn>,
    retry: Option<(ContainerVisual, f32, Drawn)>,
    loader: Loader,
    files: HashMap<String, Option<PathBuf>>,
    asked: Vec<String>,
    requests: HashMap<u64, usize>,
    scale: f32,
    focused: bool,
}

impl DayGrid {
    pub fn new(gfx: &Graphics, loader: Loader) -> Result<Self> {
        let container = gfx.compositor.CreateContainerVisual()?;
        let scroll = gfx.compositor.CreateContainerVisual()?;
        Ok(Self {
            container,
            scroll,
            day: Day::default(),
            model: Grid::new(1, 0),
            cards: BTreeMap::new(),
            rings: None,
            statics: Vec::new(),
            retry: None,
            loader,
            files: HashMap::new(),
            asked: Vec::new(),
            requests: HashMap::new(),
            scale: 1.0,
            focused: false,
        })
    }

    pub fn current(&self) -> &Day {
        &self.day
    }

    pub fn visual(&self) -> &ContainerVisual {
        &self.container
    }

    fn ids(body: &Body) -> Option<Vec<&str>> {
        match body {
            Body::Cards(cards) => Some(cards.iter().map(|c| c.id.as_str()).collect()),
            _ => None,
        }
    }

    /// The day as it is now. Returns the keys of pictures it wants that the host has not been asked for.
    pub fn set(
        &mut self,
        gfx: &Graphics,
        motion: &Motion,
        layout: &Layout,
        scale: f32,
        day: Day,
    ) -> Result<Vec<String>> {
        if day == self.day && scale == self.scale {
            return Ok(Vec::new());
        }
        let same_cards = day.key == self.day.key
            && Self::ids(&day.body).is_some()
            && Self::ids(&day.body) == Self::ids(&self.day.body)
            && day.places == self.day.places
            && scale == self.scale;
        let columns = day.places.lefts.len().max(1);
        if same_cards {
            // The same releases: only art can have changed; a card whose art changed is made again.
            if let (Body::Cards(old), Body::Cards(new)) = (&self.day.body, &day.body) {
                let changed: Vec<usize> = (0..new.len()).filter(|&i| old[i] != new[i]).collect();
                for i in changed {
                    if let Some(placed) = self.cards.remove(&i) {
                        self.scroll.Children()?.Remove(&placed.card.visual)?;
                        if let Some(id) = placed.card.request {
                            self.loader.cancel(id);
                            self.requests.remove(&id);
                        }
                    }
                }
            }
            self.day = day;
        } else {
            let focus = self.model.focused_card().map(|i| {
                let index = match (&self.day.body, &day.body) {
                    (Body::Cards(old), Body::Cards(new)) => crate::calendar::release_index(
                        i,
                        old.get(i).map(|c| c.id.as_str()),
                        new.iter().map(|c| c.id.as_str()),
                    ),
                    _ => i,
                };
                (index, self.model.row().saturating_sub(self.model.top()))
            });
            let keep = day.key == self.day.key;
            self.day = day;
            self.scale = scale;
            let count = match &self.day.body {
                Body::Cards(cards) => cards.len(),
                _ => 0,
            };
            self.model = Grid::new(columns, count);
            self.model.set_body(match &self.day.body {
                Body::Cards(_) => GridBody::Cards,
                Body::Error(..) => GridBody::Buttons(1),
                _ => GridBody::Nothing,
            });
            if keep && let Some((i, line)) = focus {
                self.model
                    .restore_card(i.min(count.saturating_sub(1)), line);
            }
            self.build(gfx, layout)?;
        }
        self.realise(gfx, motion, layout)?;
        Ok(self.wanted())
    }

    /// Only the drawing surfaces belong to the lost device. Keep the release list and its
    /// model together so focus, resting line, active state and pending files all survive.
    pub fn rebuild(
        &mut self,
        gfx: &Graphics,
        motion: &Motion,
        layout: &Layout,
    ) -> Result<Vec<String>> {
        self.build(gfx, layout)?;
        self.realise(gfx, motion, layout)?;
        Ok(self.wanted())
    }

    /// Everything but the cards: the scroll, the rings, the tiles or the state.
    fn build(&mut self, gfx: &Graphics, layout: &Layout) -> Result<()> {
        for (_, placed) in std::mem::take(&mut self.cards) {
            if let Some(id) = placed.card.request {
                self.loader.cancel(id);
            }
        }
        self.requests.clear();
        self.statics.clear();
        self.retry = None;
        self.rings = None;
        let children = self.container.Children()?;
        children.RemoveAll()?;
        self.scroll = gfx.compositor.CreateContainerVisual()?;
        let scale = self.scale;
        let px = |epx: f32| (epx * scale).round();
        let places = self.day.places.clone();
        let (width, height, radius) = (px(places.card.0), px(places.card.1), px(places.card.2));
        // The day's area: from a focus ring's reach over the first row down; rows scroll up under the strip's edge.
        let reach = px(layout.focus_reach);
        let window_w = px(layout.platform.width);
        let window_h = px(layout.platform.height);
        let top = px(places.top);
        self.container.SetOffset(point(0.0, top - reach))?;
        self.container.SetSize(Vector2 {
            X: window_w,
            Y: (window_h - top + reach).max(1.0),
        })?;
        self.container.SetClip(&gfx.compositor.CreateInsetClip()?)?;
        match self.day.body.clone() {
            Body::Cards(_) => {
                self.scroll.SetOffset(point(0.0, reach - self.offset()))?;
                children.InsertAtTop(&self.scroll)?;
                let slots = self.slots();
                self.rings = Some(Rings::new(gfx, &self.scroll, layout, scale, &slots)?);
            }
            Body::Loading => {
                let sweep = Sweep::new(gfx, window_w)?;
                for row in 0..LOADING_ROWS {
                    for &left in &places.lefts {
                        let tile = sweep.tile(
                            gfx,
                            (px(left), reach + row as f32 * px(places.pitch)),
                            (width, height),
                            radius,
                        )?;
                        children.InsertAtTop(&tile)?;
                    }
                }
            }
            Body::Empty(before, date, after) => {
                let icon = px(places.icon);
                let line = px(layout.caption.line);
                let block = icon + px(layout.gap_s) + line;
                let (area_top, area_bottom) = (px(places.area.0), px(places.area.1));
                let y = ((area_top + area_bottom - block) / 2.0).round() - (top - reach);
                let glyph = gfx.icon_stroked(
                    Icon::CalendarX,
                    icon,
                    color::with_alpha(color::PRIMARY, EMPTY_ICON_ALPHA),
                    1.5,
                )?;
                glyph.place(((window_w - icon) / 2.0).round(), y)?;
                children.InsertAtTop(&glyph.visual)?;
                self.statics.push(glyph);
                let run = |text: &str, font: Font, ink: u32| {
                    gfx.text(&Text {
                        text,
                        font,
                        size: layout.caption.size * scale,
                        line,
                        color: ink,
                        max_width: px(layout.content_right - layout.content_left),
                        max_lines: 1,
                        spacing: 0.0,
                    })
                };
                let parts = [
                    (before, Font::Regular, color::SECONDARY),
                    (date, Font::Semibold, color::PRIMARY),
                    (after, Font::Regular, color::SECONDARY),
                ];
                let mut drawn = Vec::new();
                let mut total = 0.0;
                for (text, font, ink) in parts.iter().filter(|p| !p.0.is_empty()) {
                    let d = run(text, *font, *ink)?;
                    let w = gfx.advance(&Text {
                        text,
                        font: *font,
                        size: layout.caption.size * scale,
                        line,
                        color: *ink,
                        max_width: px(layout.content_right - layout.content_left),
                        max_lines: 1,
                        spacing: 0.0,
                    })?;
                    total += w;
                    drawn.push((d, w));
                }
                let mut x = ((window_w - total) / 2.0).round();
                for (d, w) in drawn {
                    d.place(x, y + icon + px(layout.gap_s))?;
                    children.InsertAtTop(&d.visual)?;
                    x += w;
                    self.statics.push(d);
                }
            }
            Body::Error(message, retry) => {
                let line = px(layout.body.line);
                let pill_h = px(14.0 * layout.platform.height / 270.0);
                let block = line + px(layout.gap_s) + pill_h;
                let (area_top, area_bottom) = (px(places.area.0), px(places.area.1));
                let y = ((area_top + area_bottom - block) / 2.0).round() - (top - reach);
                let text = gfx.text(&Text {
                    text: &message,
                    font: Font::Regular,
                    size: layout.body.size * scale,
                    line,
                    color: color::PRIMARY,
                    max_width: px(layout.content_right - layout.content_left),
                    max_lines: 1,
                    spacing: 0.0,
                })?;
                super::grid::centre(&text, window_w, y)?;
                children.InsertAtTop(&text.visual)?;
                self.statics.push(text);
                self.draw_retry(gfx, layout, &retry, y + line + px(layout.gap_s))?;
            }
        }
        Ok(())
    }

    fn draw_retry(&mut self, gfx: &Graphics, layout: &Layout, label: &str, y: f32) -> Result<()> {
        if let Some((old, _, _)) = self.retry.take() {
            self.container.Children()?.Remove(&old)?;
        }
        let focused = self.focused && self.model.focused_card().is_none();
        let (visual, text) = pill(gfx, layout, self.scale, label, focused)?;
        let width = visual.Size()?.X;
        let window_w = (layout.platform.width * self.scale).round();
        visual.SetOffset(point(((window_w - width) / 2.0).round(), y))?;
        if focused {
            let height = visual.Size()?.Y;
            let reach = (layout.focus_reach * self.scale).round();
            let ring = gfx.outline(
                width + 2.0 * reach,
                height + 2.0 * reach,
                height / 2.0 + reach,
                (layout.focus_line * self.scale).round(),
            )?;
            ring.SetOffset(point(-reach, -reach))?;
            visual.Children()?.InsertAtTop(&ring)?;
        }
        self.container.Children()?.InsertAtTop(&visual)?;
        self.retry = Some((visual, y, text));
        Ok(())
    }

    fn slots(&self) -> Slots {
        let p = &self.day.places;
        Slots {
            count: p.lefts.len(),
            width: p.card.0,
            height: p.card.1,
            pitch: p
                .lefts
                .get(1)
                .zip(p.lefts.first())
                .map_or(p.card.0, |(b, a)| b - a),
            left: p.lefts.first().copied().unwrap_or(0.0),
            radius: p.card.2,
        }
    }

    fn offset(&self) -> f32 {
        (self.model.offset(self.day.places.pitch) * self.scale).round()
    }

    /// A card's art top left in the scroll, in pixels.
    fn at(&self, index: usize) -> (f32, f32) {
        let px = |epx: f32| (epx * self.scale).round();
        let slot = self.model.slot(index);
        let columns = self.model.columns();
        let left = self
            .day
            .places
            .lefts
            .get(slot % columns)
            .copied()
            .unwrap_or(0.0);
        (
            px(left),
            (slot / columns) as f32 * px(self.day.places.pitch),
        )
    }

    /// Makes the cards of the rows near the screen, drops the others, and shows focus and scroll.
    fn realise(&mut self, gfx: &Graphics, motion: &Motion, layout: &Layout) -> Result<()> {
        let Body::Cards(releases) = self.day.body.clone() else {
            return Ok(());
        };
        let wanted = self.model.cards(self.model.realised_rows());
        let gone: Vec<usize> = self
            .cards
            .keys()
            .copied()
            .filter(|i| !wanted.contains(i))
            .collect();
        for i in gone {
            if let Some(placed) = self.cards.remove(&i) {
                self.scroll.Children()?.Remove(&placed.card.visual)?;
                if let Some(id) = placed.card.request {
                    self.loader.cancel(id);
                    self.requests.remove(&id);
                }
            }
        }
        let slots = self.slots();
        let scale = self.scale;
        let px = |epx: f32| (epx * scale).round();
        for i in wanted {
            if self.cards.contains_key(&i) {
                continue;
            }
            let release = &releases[i];
            let face = Face {
                title: release.title.clone(),
                ..Face::default()
            };
            // The caption on the spec's tokens (owner, round .126): the title's body line gap.S under the art, the
            // code/time caption line right under it.
            let card = CardView::new(gfx, layout, scale, &slots, &face, None)?;
            let (x, y) = self.at(i);
            card.visual.SetOffset(point(x, y))?;
            let subtitle = gfx.text(&Text {
                text: &release.caption,
                font: Font::Regular,
                size: layout.caption.size * scale,
                line: px(layout.caption.line),
                color: color::with_alpha(color::PRIMARY, SUBTITLE_ALPHA),
                max_width: px(slots.width),
                max_lines: 1,
                spacing: 0.0,
            })?;
            subtitle.place(
                0.0,
                px(slots.height) + px(layout.gap_s) + px(layout.body.line),
            )?;
            card.visual.Children()?.InsertAtTop(&subtitle.visual)?;
            self.scroll.Children()?.InsertAtTop(&card.visual)?;
            self.cards.insert(
                i,
                Placed {
                    card,
                    _subtitle: subtitle,
                },
            );
        }
        if let Some(rings) = &self.rings {
            rings.raise(&self.scroll)?;
        }
        self.show_focus(gfx, motion)?;
        self.request_pictures(layout);
        Ok(())
    }

    fn show_focus(&mut self, gfx: &Graphics, motion: &Motion) -> Result<()> {
        let focused = self.focused.then(|| self.model.focused_card()).flatten();
        let at = focused.map(|i| self.at(i));
        if let Some(rings) = &mut self.rings {
            rings.show(motion, at)?;
        }
        for (&i, placed) in &self.cards {
            placed.card.set_focused(gfx, motion, Some(i) == focused)?;
        }
        Ok(())
    }

    /// Slides the rows to the resting place of the focused row.
    fn scroll_to(&self, motion: &Motion, layout: &Layout) -> Result<()> {
        let reach = (layout.focus_reach * self.scale).round();
        motion.slide_y(&self.scroll.cast()?, reach - self.offset(), timing::SCROLL)
    }

    fn wanted(&mut self) -> Vec<String> {
        let Body::Cards(releases) = &self.day.body else {
            return Vec::new();
        };
        let mut keys = Vec::new();
        for i in self.model.wanted(1) {
            let art = &releases[i].art;
            let mine: Vec<&String> = match art {
                Art::None => vec![],
                Art::Cover(k) | Art::Poster(k) => vec![k],
                Art::Title { logo, background } => {
                    std::iter::once(logo).chain(background).collect()
                }
            };
            for key in mine {
                if !self.files.contains_key(key) && !self.asked.contains(key) && !keys.contains(key)
                {
                    keys.push(key.clone());
                }
            }
        }
        self.asked.extend(keys.iter().cloned());
        keys
    }

    /// The file of `key` (none: it can't be had).
    pub fn picture(&mut self, layout: &Layout, key: &str, path: Option<PathBuf>) {
        self.asked.retain(|k| k != key);
        self.files.insert(key.to_owned(), path);
        self.request_pictures(layout);
    }

    fn request_pictures(&mut self, layout: &Layout) {
        let Body::Cards(releases) = &self.day.body else {
            return;
        };
        let scale = self.scale;
        let px = |epx: f32| (epx * scale).round();
        let size = (
            px(self.day.places.card.0) as u32,
            px(self.day.places.card.1) as u32,
        );
        let focus_row = self.model.row();
        let columns = self.model.columns();
        for (&i, placed) in &mut self.cards {
            if placed.card.has_picture() || placed.card.request.is_some() {
                continue;
            }
            let priority = (i / columns).abs_diff(focus_row) as u32;
            let file = |key: &String| self.files.get(key).cloned().flatten();
            let id = match &releases[i].art {
                Art::None => continue,
                Art::Cover(key) => {
                    let Some(path) = file(key) else { continue };
                    self.loader.request(&path, size, Fit::Centre, priority)
                }
                Art::Poster(key) => {
                    let Some(path) = file(key) else { continue };
                    self.loader.request(&path, size, Fit::Inside, priority)
                }
                Art::Title { logo, background } => {
                    let Some(Some(logo)) = self.files.get(logo) else {
                        continue;
                    };
                    let background = match background {
                        None => None,
                        Some(key) => match self.files.get(key) {
                            None => continue,
                            Some(path) => path.as_deref(),
                        },
                    };
                    self.loader.request_title_art(
                        background,
                        Some(logo),
                        size,
                        title_art_look(layout, scale),
                        priority,
                    )
                }
            };
            placed.card.request = Some(id);
            self.requests.insert(id, i);
        }
    }

    /// A decoded picture for request `id`.
    pub fn show_picture(
        &mut self,
        gfx: &Graphics,
        motion: &Motion,
        id: u64,
        pixels: &Pixels,
    ) -> Result<()> {
        let Some(index) = self.requests.remove(&id) else {
            return Ok(());
        };
        let Some(placed) = self
            .cards
            .get_mut(&index)
            .filter(|p| p.card.request == Some(id))
        else {
            return Ok(());
        };
        placed.card.request = None;
        let drawn = gfx.picture(pixels)?;
        // A poster fitted inside sits centred on the card.
        let (w, h) = (pixels.width as f32, pixels.height as f32);
        let size = placed.card.art.Size()?;
        if w < size.X || h < size.Y {
            drawn.visual.SetOffset(point(
                ((size.X - w) / 2.0).round(),
                ((size.Y - h) / 2.0).round(),
            ))?;
        }
        placed.card.show_picture(motion, drawn)
    }

    pub fn loader(&self) -> &Loader {
        &self.loader
    }

    pub fn log_failure(&mut self, id: u64, error: &str) {
        if let Some(index) = self.requests.remove(&id) {
            if let Some(placed) = self.cards.get_mut(&index) {
                placed.card.request = None;
            }
            log::write(&format!("calendar card {index}: {error}"));
        }
    }

    /// Focus came to the day (or left it).
    pub fn set_focused(
        &mut self,
        gfx: &Graphics,
        motion: &Motion,
        layout: &Layout,
        focused: bool,
    ) -> Result<()> {
        self.focused = focused;
        self.show_focus(gfx, motion)?;
        self.redraw_retry(gfx, layout)
    }

    fn redraw_retry(&mut self, gfx: &Graphics, layout: &Layout) -> Result<()> {
        if let (Body::Error(_, label), Some((_, y, _))) = (self.day.body.clone(), &self.retry) {
            let y = *y;
            self.draw_retry(gfx, layout, &label, y)?;
        }
        Ok(())
    }

    /// Whether anything on the day takes focus: a card, or Retry.
    pub fn focusable(&self) -> bool {
        match &self.day.body {
            Body::Cards(cards) => !cards.is_empty(),
            Body::Error(..) => true,
            _ => false,
        }
    }

    /// The focused card's index, if a card has focus.
    pub fn focused_card(&self) -> Option<usize> {
        self.model.focused_card()
    }

    /// Focus on card `index` (Retry on an error day). Return newly wanted art, or None if nothing can take focus.
    pub fn focus_card(
        &mut self,
        gfx: &Graphics,
        motion: &Motion,
        layout: &Layout,
        index: usize,
    ) -> Result<Option<Vec<String>>> {
        if !self.focusable() {
            return Ok(None);
        }
        if !self.model.focus_card(index) {
            self.model.focus_body();
        }
        self.focused = true;
        self.scroll_to(motion, layout)?;
        self.realise(gfx, motion, layout)?;
        self.redraw_retry(gfx, layout)?;
        Ok(Some(self.wanted()))
    }

    pub fn input(
        &mut self,
        gfx: &Graphics,
        motion: &Motion,
        layout: &Layout,
        action: Action,
    ) -> Result<(DayMove, Vec<String>)> {
        let before = self.model.top();
        let moved = match self.model.apply(action) {
            Move::Moved => {
                if self.model.top() != before {
                    self.scroll_to(motion, layout)?;
                }
                self.realise(gfx, motion, layout)?;
                DayMove::Moved
            }
            Move::Selected => match (&self.day.body, self.model.focused_card()) {
                (Body::Cards(_), Some(i)) => DayMove::Open(i),
                (Body::Error(..), _) => DayMove::Retry,
                _ => DayMove::Nothing,
            },
            Move::LeaveUp | Move::Back => DayMove::Leave,
            _ => DayMove::Nothing,
        };
        Ok((moved, self.wanted()))
    }

    pub fn focused_index(&self) -> Option<usize> {
        self.model.focused_card()
    }

    /// What the focused card or Retry is called.
    pub fn focus_name(&self) -> String {
        match (&self.day.body, self.model.focused_card()) {
            (Body::Cards(cards), Some(i)) => {
                cards.get(i).map(|c| c.name.clone()).unwrap_or_default()
            }
            (Body::Error(_, retry), _) => retry.clone(),
            _ => String::new(),
        }
    }

    /// The release ids, for an opened card.
    pub fn id(&self, index: usize) -> Option<String> {
        match &self.day.body {
            Body::Cards(cards) => cards.get(index).map(|c| c.id.clone()),
            _ => None,
        }
    }

    /// The cards on screen at rest and the state shown, for the stats.
    pub fn stats(&self) -> (&'static str, usize, usize, usize) {
        let state = match &self.day.body {
            Body::Loading => "loading",
            Body::Empty(..) => "empty",
            Body::Error(..) => "error",
            Body::Cards(_) => "cards",
        };
        let shown = self.cards.values().filter(|p| p.card.has_picture()).count();
        (state, self.model.count(), self.cards.len(), shown)
    }

    /// The cards' boxes on screen, in pixels, with their names: for Trueline.
    pub fn marks(&self) -> Result<Vec<(String, String, [f32; 4])>> {
        let Body::Cards(cards) = &self.day.body else {
            return Ok(Vec::new());
        };
        let origin = self.container.Offset()?;
        let scroll = self.scroll.Offset()?;
        let (w, h) = (
            (self.day.places.card.0 * self.scale).round(),
            (self.day.places.card.1 * self.scale).round(),
        );
        Ok(self
            .model
            .cards(self.model.on_screen_rows())
            .map(|i| {
                let (x, y) = self.at(i);
                (
                    format!("card{i}"),
                    cards[i].name.clone(),
                    [x, origin.Y + scroll.Y + y, w, h],
                )
            })
            .collect())
    }
}

/// Wide card art's look, as the detail page's (ui-pages.md B.2 item 6): the logo in 70 % x 60 % of the card, the
/// poster blurred 16 epx and dimmed to 40 %, the logo's shadow black 50 % with the artwork shadow's 1.5u blur.
fn title_art_look(layout: &Layout, scale: f32) -> TitleArtLook {
    TitleArtLook {
        logo_box: (0.70, 0.60),
        blur: 16.0 * scale,
        brightness: 0.40,
        shadow_blur: layout.artwork_shadow_blur * scale / 2.0,
        shadow_opacity: 0.50,
    }
}
