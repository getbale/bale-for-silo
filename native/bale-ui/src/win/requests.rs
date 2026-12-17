//! The Requests page (RequestsPage; TvRequestsPage.kt), drawn for a host that keeps the data and every action: the
//! marquee of the card focus rests on (title, facts, overview, status and the stage track), the rows of request
//! posters (badge, title, then the status of an own request or the year), the focused row pinned to the top of the
//! rows' band, and the loading skeleton, the empty page and the error with Retry. The backdrop and its wash sit
//! behind the page. The host keeps the toast and action dialog and times Select on a card (a short press opens it,
//! a held one opens the dialog). Events: focus, Retry, the pictures wanted.
//!
//! The sizes are RequestsPage's XAML (Themes/Skyline.xaml, SkylineRequest*), in epx; the rows' places come from the
//! host's layout of its invisible rows.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use windows::UI::Composition::{Compositor, ContainerVisual};
use windows_core::{Interface, Result};
use windows_numerics::{Vector2, Vector3};

use super::gfx::{Drawn, Graphics, point};
use super::grid::{centre, message_line, pill};
use super::motion::Motion;
use super::pictures::{Fit, Loader, Pixels, UploadBudget};
use super::rows::Fading;
use super::system::{GpuMemory, Memory, UiThread};
use super::text::{Font, Text};
use crate::input::Action;
use crate::layout::{Layout, XBOX, color, scale_for, timing};
use crate::log;
use crate::requests::{Body as FocusBody, Move, Requests};
use crate::trueline::{Item as Part, Rect, Screen};
use bale_gradient::Stop;

super::slot::page_slot!(RequestsView);

/// SkylineRequestMarqueeRegionStyle / SkylineRequestMarqueeStyle: the marquee's bottom, left, width and spacing.
const MARQUEE_BOTTOM: f32 = 266.0;
const MARQUEE_LEFT: f32 = 48.0;
const MARQUEE_WIDTH: f32 = 440.0;
const MARQUEE_GAP: f32 = 6.0;
/// SkylineMarqueeTitleSize/Line (Black, two lines), SkylineRequestFactsStyle (height 18), SkylineSynopsisSize/Line
/// (two lines, 390 wide, SkylineSecondary).
const TITLE: (f32, f32) = (37.8, 43.5);
const FACTS_HEIGHT: f32 = 18.0;
const OVERVIEW: (f32, f32, f32) = (13.8, 18.6, 390.0);
const SECONDARY: u32 = 0xBFED_EDED;
/// SkylineRequestSecondaryStyle: 12.04 / 15.48 at white 70 %.
const SMALL: (f32, f32) = (12.04, 15.48);
const SMALL_INK: u32 = 0xB3FF_FFFF;
/// RequestStatusView: the dot and its gap; the track's height, column gap, rest and complete fills; the preview
/// track's width.
const DOT: f32 = 6.0;
const DOT_GAP: f32 = 6.0;
const TRACK: (f32, f32) = (3.0, 3.0);
const TRACK_REST: u32 = 0x24FF_FFFF;
const TRACK_COMPLETE: u32 = 0xD1ED_EDED;
const PREVIEW_TRACK: f32 = 120.0;
/// SkylineRequestRowsScrollerStyle: the rows' band starts here.
const ROWS_TOP: f32 = 270.0;
/// The rows: header inset, item pitch (88 + SkylineCardItemGap 20), rail inset 13, header gap 2; the eyebrow (8.5
/// Bold on the secondary line, 94 character spacing, 2 under it) and the title (15 SemiBold, 18.92).
const ROW_LEFT: f32 = 48.0;
const ITEM_GAP: f32 = 20.0;
const RAIL_INSET: f32 = 13.0;
const HEADER_GAP: f32 = 2.0;
const EYEBROW: (f32, f32) = (8.5, 0.094);
const EYEBROW_INK: u32 = 0x8CFF_FFFF;
const EYEBROW_GAP: f32 = 2.0;
const ROW_TITLE: (f32, f32) = (15.0, 18.92);
/// RequestPoster: 88 x 132, radius 6, the placeholder; the badge (18, 5 from the corner, its glyph 10.8); the
/// caption 11 under the art, title (12 Medium, 15) 2 over the status or year (10 / 13).
const CARD: (f32, f32, f32) = (88.0, 132.0, 6.0);
const PLACEHOLDER: u32 = 0xFF1C_1E23;
const BADGE: (f32, f32, f32) = (18.0, 5.0, 10.8);
const CAPTION_GAP: f32 = 11.0;
const CAPTION_TITLE: (f32, f32) = (12.0, 15.0);
const CAPTION_LINE_GAP: f32 = 2.0;
const YEAR: (f32, f32) = (10.0, 13.0);
/// CardFocus: the title 45 % → 100 %, the year 32 % → 92 %, the art scaled 1.05; the ring (-3, radius 9, 2, white
/// 70 %) and the glow (-6,-5,-6,-8, radius 12, 3, black 40 %).
const TITLE_OPACITY: (f32, f32) = (0.45, 1.0);
const YEAR_OPACITY: (f32, f32) = (0.32, 0.92);
const ART_SCALE: f32 = 1.05;
const RING: (f32, f32, f32, u32) = (3.0, 9.0, 2.0, 0xB3FF_FFFF);
const GLOW: ([f32; 4], f32, f32, u32) = ([6.0, 5.0, 6.0, 8.0], 12.0, 3.0, 0x6600_0000);
/// The loading skeleton (SkylineRequestSkeleton*): the marquee block (spacing 10), the row at 270 (spacing 12, posters
/// 20 apart, eight of them).
const SKELETON: u32 = 0x1AFF_FFFF;
const SKELETON_TITLE: u32 = 0x24FF_FFFF;
const SKELETON_GAP: f32 = 10.0;
const SKELETON_POSTERS: usize = 8;
/// SkylineRequestEmpty*: icon 36 at white 62 %, spacing 12; title 18.92 / 24.08 SemiBold; copy at white 68 %.
const EMPTY_ICON: f32 = 36.0;
const EMPTY_GAP: f32 = 12.0;
const EMPTY_TITLE: (f32, f32) = (18.92, 24.08);
const EMPTY_COPY_INK: u32 = 0xADFF_FFFF;

/// The XAML glyphs (24 x 24 paths).
const CLOCK: &str = "M12,2 C6.48,2 2,6.48 2,12 C2,17.52 6.48,22 12,22 C17.52,22 22,17.52 22,12 C22,6.48 17.52,2 12,2 Z M12,20 C7.58,20 4,16.42 4,12 C4,7.58 7.58,4 12,4 C16.42,4 20,7.58 20,12 C20,16.42 16.42,20 12,20 Z M12.5,7 H11 V13 L16.25,16.15 L17,14.92 L12.5,12.25 Z";
const DOWNLOAD: &str = "M20,12 L18.59,10.59 L13,16.17 V4 H11 V16.17 L5.41,10.59 L4,12 L12,20 Z";
const CHECK: &str = "M9,16.17 L4.83,12 L3.41,13.41 L9,19 L21,7 L19.59,5.59 Z";
const ATTENTION: &str = "M11,7 H13 V15 H11 Z M11,17 H13 V19 H11 Z";
const INBOX: &str = "M19,3 H4.99 C3.88,3 3.01,3.9 3.01,5 L3,19 C3,20.1 3.88,21 4.99,21 H19 C20.1,21 21,20.1 21,19 V5 C21,3.9 20.1,3 19,3 Z M19,15 H15 C15,16.66 13.65,18 12,18 C10.35,18 9,16.66 9,15 H5 V5 H19 Z";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Badge {
    #[default]
    None,
    Clock,
    Download,
    Check,
    Attention,
}

/// A status line: its label and the tint of its dot.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub label: String,
    pub tint: u32,
}

/// The four-stage track: the stages done, the current one (tinted) if any.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    pub done: usize,
    pub current: Option<usize>,
    pub tint: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marquee {
    pub title: String,
    pub facts: String,
    pub overview: String,
    pub status: Option<Status>,
    pub track: Option<Track>,
    /// Where the XAML marquee laid out its title, facts, overview, status and track (tops in epx from the page's
    /// top), when the host measured them: the parts go there. Otherwise the block grows up from the region's bottom.
    pub tops: Option<[f32; 5]>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    pub key: String,
    pub title: String,
    pub year: String,
    /// An own request's status, shown instead of the year.
    pub status: Option<Status>,
    pub badge: Badge,
    pub disc: u32,
    pub poster: Option<String>,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub key: String,
    pub eyebrow: String,
    pub title: String,
    /// The row's top in the rows' band before any scroll, and its art's top under that, in epx.
    pub top: f32,
    pub art: f32,
    pub cards: Vec<Card>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum State {
    #[default]
    Loading,
    Empty,
    Error,
    Rows,
}

/// The measured XAML art box and gradient raster sizes, plus the sampled colour and cached art file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Background {
    pub art_box: [f32; 4],
    pub mask_size: (u32, u32),
    pub wash_size: (u32, u32),
    pub tint: Option<u32>,
    /// True while the host is resolving the file, so the previous image stays visible.
    pub expects_art: bool,
    pub path: Option<PathBuf>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Content {
    pub background: Background,
    pub state: State,
    /// "Loading Requests"; the empty page's title and copy; the error and Retry's label.
    pub loading: String,
    pub empty: (String, String),
    pub error: (String, String),
    pub marquee: Option<Marquee>,
    pub rows: Vec<Row>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Focus moved: the row and card (-1 for none), what it is called.
    Focus(i32, i32, String),
    Retry,
    /// The pictures wanted, as a JSON array of keys.
    Want(String),
}

/// One card's visuals.
struct Placed {
    visual: ContainerVisual,
    lift: ContainerVisual,
    art: ContainerVisual,
    ring: ContainerVisual,
    title: Drawn,
    year: Option<Drawn>,
    _parts: Vec<Drawn>,
    picture: Option<Drawn>,
    request: Option<u64>,
}

struct PlacedRow {
    visual: ContainerVisual,
    track: ContainerVisual,
    cards: BTreeMap<usize, Placed>,
    _parts: Vec<Drawn>,
}

pub struct RequestsView {
    gfx: Graphics,
    motion: Motion,
    ui: UiThread,
    events: Arc<dyn Fn(Event) + Send + Sync>,
    root: ContainerVisual,
    marquee: ContainerVisual,
    art: Fading,
    wash: Fading,
    background_motion: Motion,
    art_request: Option<u64>,
    art_loaded: bool,
    band: ContainerVisual,
    scroll: ContainerVisual,
    state: ContainerVisual,
    window: (f32, f32),
    content: Content,
    model: Requests,
    rows: BTreeMap<usize, PlacedRow>,
    loader: Loader,
    files: HashMap<String, Option<PathBuf>>,
    asked: HashSet<String>,
    posters: HashMap<String, Vec<(usize, usize)>>,
    requests: HashMap<u64, (usize, usize)>,
    active: bool,
    rebuilding: bool,
    _drawn: Vec<Drawn>,
    _marquee_drawn: Vec<Drawn>,
    retry: Option<[f32; 4]>,
}

fn new_loader(ui: &UiThread) -> Result<Loader> {
    let notify = ui.clone();
    Loader::new(move || {
        notify.post_idle(|| {
            with("pictures", RequestsView::show_pictures);
        });
    })
    .map_err(|error| {
        windows_core::Error::new(windows::Win32::Foundation::E_FAIL, error.to_string())
    })
}

impl RequestsView {
    pub fn new(
        compositor: &Compositor,
        root: &ContainerVisual,
        window: (f32, f32),
        fonts: &std::path::Path,
        ui: UiThread,
        events: Arc<dyn Fn(Event) + Send + Sync>,
    ) -> Result<Self> {
        let gfx = Graphics::new(compositor, fonts)?;
        let loader = new_loader(&ui)?;
        let wash = Fading::new(compositor)?;
        let art = Fading::new(compositor)?;
        let background_motion = Motion::with_easing(
            compositor,
            Vector2 { X: 0.42, Y: 0.0 },
            Vector2 { X: 0.58, Y: 1.0 },
        )?;
        let marquee = compositor.CreateContainerVisual()?;
        let band = compositor.CreateContainerVisual()?;
        let scroll = compositor.CreateContainerVisual()?;
        let state = compositor.CreateContainerVisual()?;
        band.Children()?.InsertAtTop(&scroll)?;
        band.SetClip(&compositor.CreateInsetClip()?)?;
        for visual in [&wash.parent, &art.parent, &marquee, &band, &state] {
            root.Children()?.InsertAtTop(visual)?;
        }
        Ok(Self {
            gfx,
            motion: Motion::new(compositor)?,
            ui,
            events,
            root: root.clone(),
            marquee,
            art,
            wash,
            background_motion,
            art_request: None,
            art_loaded: false,
            band,
            scroll,
            state,
            window,
            content: Content::default(),
            model: Requests::default(),
            rows: BTreeMap::new(),
            loader,
            files: HashMap::new(),
            asked: HashSet::new(),
            posters: HashMap::new(),
            requests: HashMap::new(),
            active: true,
            rebuilding: false,
            _drawn: Vec::new(),
            _marquee_drawn: Vec::new(),
            retry: None,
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

    fn slots(&self) -> usize {
        let width = XBOX.width - 2.0 * ROW_LEFT + ITEM_GAP;
        ((width / (CARD.0 + ITEM_GAP)).floor() as usize).max(1)
    }

    fn focus_body(state: &State) -> FocusBody {
        match state {
            State::Rows => FocusBody::Rows,
            State::Error => FocusBody::Retry,
            _ => FocusBody::Nothing,
        }
    }

    /// The page as the host has it now. Rows the same as before keep their focus and scroll.
    pub fn set(&mut self, content: Content) -> Result<()> {
        if content == self.content {
            return Ok(());
        }
        let told = (self.model.focused(), self.focus_name());
        let old = std::mem::take(&mut self.content);
        self.content = content;
        self.update_background(&old.background)?;
        if old.marquee != self.content.marquee || old.state != self.content.state {
            self.draw_marquee()?;
        }
        let same_rows = old.state == self.content.state
            && old.rows.len() == self.content.rows.len()
            && old
                .rows
                .iter()
                .zip(&self.content.rows)
                .all(|(a, b)| a.key == b.key && a.cards.len() == b.cards.len());
        if !same_rows {
            let counts: Vec<usize> = self.content.rows.iter().map(|r| r.cards.len()).collect();
            let mut model =
                Requests::new(Self::focus_body(&self.content.state), &counts, self.slots());
            let keys = |rows: &[Row]| rows.iter().map(|r| r.key.clone()).collect::<Vec<_>>();
            model.keep(&self.model, (&keys(&self.content.rows), &keys(&old.rows)));
            self.model = model;
        }
        if old.rows != self.content.rows || old.state != self.content.state {
            self.draw_rows()?;
        }
        if old.state != self.content.state || old.error != self.content.error {
            self.draw_state()?;
        }
        if told != (self.model.focused(), self.focus_name()) {
            self.tell();
        }
        Ok(())
    }

    fn text(
        &self,
        text: &str,
        font: Font,
        size: (f32, f32),
        ink: u32,
        width: f32,
        lines: u32,
    ) -> Result<Drawn> {
        let scale = self.scale();
        self.gfx.text(&Text {
            text,
            font,
            size: size.0 * scale,
            line: self.px(size.1),
            color: ink,
            max_width: self.px(width).max(1.0),
            max_lines: lines,
            spacing: 0.0,
        })
    }

    fn lines(&self, drawn: &Drawn, line: f32) -> f32 {
        let height = drawn.height as f32 - 2.0 * drawn.inset as f32;
        (height / self.px(line)).round().max(1.0)
    }

    fn round_fill(
        &self,
        ink: u32,
        w: f32,
        h: f32,
        radius: f32,
    ) -> Result<windows::UI::Composition::SpriteVisual> {
        let fill = self.gfx.fill(ink, w, h)?;
        fill.SetClip(&self.gfx.rounded_clip(w, h, radius)?)?;
        Ok(fill)
    }

    /// A status line (RequestStatusView's label row): the tinted dot, then the label. Returns its visual.
    fn status_line(
        &self,
        status: &Status,
        width: f32,
        parts: &mut Vec<Drawn>,
    ) -> Result<ContainerVisual> {
        let visual = self.gfx.compositor.CreateContainerVisual()?;
        let line = self.px(SMALL.1);
        let dot = self.px(DOT);
        let fill = self.round_fill(status.tint, dot, dot, dot / 2.0)?;
        fill.SetOffset(point(0.0, ((line - dot) / 2.0).round()))?;
        visual.Children()?.InsertAtTop(&fill)?;
        let label = self.text(
            &status.label,
            Font::Regular,
            SMALL,
            SMALL_INK,
            width - DOT - DOT_GAP,
            1,
        )?;
        label.place(dot + self.px(DOT_GAP), 0.0)?;
        visual.Children()?.InsertAtTop(&label.visual)?;
        parts.push(label);
        Ok(visual)
    }

    fn draw_marquee(&mut self) -> Result<()> {
        self.marquee.Children()?.RemoveAll()?;
        self._marquee_drawn.clear();
        let Some(marquee) = self
            .content
            .marquee
            .clone()
            .filter(|_| self.content.state == State::Rows)
        else {
            return Ok(());
        };
        let children = self.marquee.Children()?;
        let mut parts = Vec::new();
        // The block grows up from the region's bottom: measure first.
        let title = self.text(
            &marquee.title,
            Font::Title,
            TITLE,
            color::PRIMARY,
            MARQUEE_WIDTH,
            2,
        )?;
        let title_h = self.lines(&title, TITLE.1) * self.px(TITLE.1);
        let facts = self.text(
            &marquee.facts,
            Font::Regular,
            SMALL,
            SMALL_INK,
            MARQUEE_WIDTH,
            1,
        )?;
        let overview = self.text(
            &marquee.overview,
            Font::Regular,
            (OVERVIEW.0, OVERVIEW.1),
            SECONDARY,
            OVERVIEW.2,
            2,
        )?;
        let overview_h = self.lines(&overview, OVERVIEW.1) * self.px(OVERVIEW.1);
        let gap = self.px(MARQUEE_GAP);
        let mut heights = vec![title_h, self.px(FACTS_HEIGHT), overview_h];
        if marquee.status.is_some() {
            heights.push(self.px(SMALL.1));
        }
        if marquee.track.is_some() {
            heights.push(self.px(TRACK.0));
        }
        let total: f32 = heights.iter().sum::<f32>() + gap * (heights.len() - 1) as f32;
        let left = self.px(MARQUEE_LEFT);
        let mut y = self.px(MARQUEE_BOTTOM) - total;
        let tops = marquee.tops.map(|tops| tops.map(|top| self.px(top)));
        for (k, (drawn, h)) in [
            (title, title_h),
            (facts, self.px(FACTS_HEIGHT)),
            (overview, overview_h),
        ]
        .into_iter()
        .enumerate()
        {
            if let Some(tops) = tops {
                y = tops[k];
            }
            drawn.place(left, y)?;
            children.InsertAtTop(&drawn.visual)?;
            parts.push(drawn);
            y += h + gap;
        }
        if let Some(status) = &marquee.status {
            if let Some(tops) = tops {
                y = tops[3];
            }
            let line = self.status_line(status, MARQUEE_WIDTH, &mut parts)?;
            line.SetOffset(point(left, y))?;
            children.InsertAtTop(&line)?;
            y += self.px(SMALL.1) + gap;
        }
        if let Some(track) = &marquee.track {
            if let Some(tops) = tops {
                y = tops[4];
            }
            let visual = self.track(track, PREVIEW_TRACK)?;
            visual.SetOffset(point(left, y))?;
            children.InsertAtTop(&visual)?;
        }
        self._marquee_drawn = parts;
        Ok(())
    }

    /// The four-stage track, `width` epx wide.
    fn track(&self, track: &Track, width: f32) -> Result<ContainerVisual> {
        let visual = self.gfx.compositor.CreateContainerVisual()?;
        let (h, gap) = (self.px(TRACK.0), self.px(TRACK.1));
        let total = self.px(width);
        let step = (total - 3.0 * gap) / 4.0;
        for k in 0..4 {
            let ink = if track.current == Some(k) {
                track.tint
            } else if k < track.done {
                TRACK_COMPLETE
            } else {
                TRACK_REST
            };
            let x0 = (k as f32 * (step + gap)).round();
            let x1 = (k as f32 * (step + gap) + step).round();
            let fill = self.round_fill(ink, x1 - x0, h, h / 2.0)?;
            fill.SetOffset(point(x0, 0.0))?;
            visual.Children()?.InsertAtTop(&fill)?;
        }
        Ok(visual)
    }

    fn svg(&self, path: &str, ink_alpha: f32, side: f32) -> Result<Drawn> {
        let svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\"><path fill=\"#ffffff\" fill-opacity=\"{ink_alpha}\" d=\"{path}\"/></svg>"
        );
        self.gfx.svg(svg.as_bytes(), side.max(1.0) as u32)
    }

    /// Where card `index` of a row sits in its track, in pixels.
    fn card_x(&self, index: usize) -> f32 {
        self.px(ROW_LEFT) + index as f32 * self.px(CARD.0 + ITEM_GAP)
    }

    fn track_x(&self, row: usize) -> f32 {
        let first = self.model.rail(row).map_or(0, |r| r.first());
        -(first as f32) * self.px(CARD.0 + ITEM_GAP)
    }

    fn scroll_y(&self) -> f32 {
        let top = self
            .content
            .rows
            .get(self.model.row())
            .map_or(0.0, |r| r.top);
        -self.px(top.max(0.0))
    }

    fn draw_rows(&mut self) -> Result<()> {
        for &id in self.requests.keys() {
            self.loader.cancel(id);
        }
        self.rows.clear();
        self.requests.clear();
        self.scroll.Children()?.RemoveAll()?;
        let (w, h) = self.window;
        self.band.SetOffset(point(0.0, self.px(ROWS_TOP)))?;
        self.band.SetSize(Vector2 {
            X: w,
            Y: (h - self.px(ROWS_TOP)).max(1.0),
        })?;
        self.scroll.SetOffset(point(0.0, self.scroll_y()))?;
        self.realise()?;
        self.show_focus()
    }

    fn discard(&mut self, card: Placed) {
        if let Some(id) = card.request {
            self.loader.cancel(id);
            self.requests.remove(&id);
        }
    }

    fn realise(&mut self) -> Result<()> {
        let height = self.window.1 / self.scale() - ROWS_TOP;
        let range = self
            .model
            .realised_rows(height, |r| self.content.rows[r].top);
        let mut old = std::mem::take(&mut self.rows);
        self.posters.clear();
        let mut wanted = Vec::new();
        for r in range {
            let mut row = if let Some(row) = old.remove(&r) {
                row
            } else {
                let row = self.draw_row(r, &self.content.rows[r])?;
                self.scroll.Children()?.InsertAtTop(&row.visual)?;
                row
            };
            let mut cards = std::mem::take(&mut row.cards);
            for i in self.model.rail(r).map_or(0..0, |rail| rail.realised()) {
                let card = &self.content.rows[r].cards[i];
                let placed = if let Some(placed) = cards.remove(&i) {
                    placed
                } else {
                    let placed = self.draw_card(card)?;
                    placed.visual.SetOffset(point(self.card_x(i), 0.0))?;
                    row.track.Children()?.InsertAtTop(&placed.visual)?;
                    placed
                };
                row.cards.insert(i, placed);
                if let Some(key) = &card.poster {
                    self.posters.entry(key.clone()).or_default().push((r, i));
                    if !self.files.contains_key(key) && self.asked.insert(key.clone()) {
                        wanted.push(key.clone());
                    }
                }
            }
            for card in cards.into_values() {
                row.track.Children()?.Remove(&card.visual)?;
                self.discard(card);
            }
            self.rows.insert(r, row);
        }
        for row in old.into_values() {
            self.scroll.Children()?.Remove(&row.visual)?;
            for card in row.cards.into_values() {
                self.discard(card);
            }
        }
        self.files.retain(|key, _| self.posters.contains_key(key));
        self.asked.retain(|key| self.posters.contains_key(key));
        for key in self.files.keys().cloned().collect::<Vec<_>>() {
            self.request_picture(&key);
        }
        if !wanted.is_empty() {
            self.send(Event::Want(super::calendar::json_keys(&wanted)));
        }
        Ok(())
    }

    fn draw_row(&self, r: usize, row: &Row) -> Result<PlacedRow> {
        let visual = self.gfx.compositor.CreateContainerVisual()?;
        visual.SetOffset(point(0.0, self.px(row.top)))?;
        let mut parts = Vec::new();
        let left = self.px(ROW_LEFT);
        let width = XBOX.width - 2.0 * ROW_LEFT;
        // The header sits on the rail: the title one header gap and the rail's inset above the art.
        let title_top = self.px(row.art - RAIL_INSET - HEADER_GAP - ROW_TITLE.1);
        let title = self.text(
            &row.title,
            Font::Semibold,
            ROW_TITLE,
            color::PRIMARY,
            width,
            1,
        )?;
        title.place(left, title_top)?;
        visual.Children()?.InsertAtTop(&title.visual)?;
        parts.push(title);
        if !row.eyebrow.is_empty() {
            let scale = self.scale();
            let eyebrow = self.gfx.text(&Text {
                text: &row.eyebrow,
                font: Font::Bold,
                size: EYEBROW.0 * scale,
                line: self.px(SMALL.1),
                color: EYEBROW_INK,
                max_width: self.px(width),
                max_lines: 1,
                spacing: EYEBROW.0 * EYEBROW.1 * scale,
            })?;
            eyebrow.place(left, title_top - self.px(EYEBROW_GAP + SMALL.1))?;
            visual.Children()?.InsertAtTop(&eyebrow.visual)?;
            parts.push(eyebrow);
        }
        let track = self.gfx.compositor.CreateContainerVisual()?;
        track.SetOffset(point(self.track_x(r), self.px(row.art)))?;
        visual.Children()?.InsertAtTop(&track)?;
        let cards = BTreeMap::new();
        Ok(PlacedRow {
            visual,
            track,
            cards,
            _parts: parts,
        })
    }

    fn draw_card(&self, card: &Card) -> Result<Placed> {
        let (w, h, radius) = (self.px(CARD.0), self.px(CARD.1), self.px(CARD.2));
        let compositor = &self.gfx.compositor;
        let visual = compositor.CreateContainerVisual()?;
        let lift = compositor.CreateContainerVisual()?;
        lift.SetSize(Vector2 { X: w, Y: h })?;
        lift.SetCenterPoint(Vector3 {
            X: w / 2.0,
            Y: h / 2.0,
            Z: 0.0,
        })?;
        let art = compositor.CreateContainerVisual()?;
        art.SetSize(Vector2 { X: w, Y: h })?;
        art.SetClip(&self.gfx.rounded_clip(w, h, radius)?)?;
        art.Children()?
            .InsertAtTop(&self.gfx.fill(PLACEHOLDER, w, h)?)?;
        let mut parts = Vec::new();
        if card.badge != Badge::None {
            let (side, margin, glyph) = (self.px(BADGE.0), self.px(BADGE.1), self.px(BADGE.2));
            let disc = self.round_fill(card.disc, side, side, side / 2.0)?;
            let (x, y) = (w - margin - side, h - margin - side);
            disc.SetOffset(point(x, y))?;
            art.Children()?.InsertAtTop(&disc)?;
            let path = match card.badge {
                Badge::Clock => CLOCK,
                Badge::Download => DOWNLOAD,
                Badge::Check => CHECK,
                _ => ATTENTION,
            };
            let icon = self.svg(path, 1.0, glyph)?;
            icon.place(
                x + ((side - glyph) / 2.0).round(),
                y + ((side - glyph) / 2.0).round(),
            )?;
            art.Children()?.InsertAtTop(&icon.visual)?;
            parts.push(icon);
        }
        lift.Children()?.InsertAtTop(&art)?;
        // The glow and the ring, inside the art's scale as in the XAML poster.
        let ring = compositor.CreateContainerVisual()?;
        ring.SetOpacity(0.0)?;
        let [gl, gt, gr, gb] = GLOW.0.map(|v| self.px(v));
        let glow = self.gfx.outline_in(
            GLOW.3,
            w + gl + gr,
            h + gt + gb,
            self.px(GLOW.1),
            self.px(GLOW.2),
        )?;
        glow.SetOffset(point(-gl, -gt))?;
        ring.Children()?.InsertAtTop(&glow)?;
        let reach = self.px(RING.0);
        let outline = self.gfx.outline_in(
            RING.3,
            w + 2.0 * reach,
            h + 2.0 * reach,
            self.px(RING.1),
            self.px(RING.2),
        )?;
        outline.SetOffset(point(-reach, -reach))?;
        ring.Children()?.InsertAtTop(&outline)?;
        lift.Children()?.InsertAtTop(&ring)?;
        visual.Children()?.InsertAtTop(&lift)?;

        let top = h + self.px(CAPTION_GAP);
        let title = self.text(
            &card.title,
            Font::Medium,
            CAPTION_TITLE,
            color::PRIMARY,
            CARD.0,
            1,
        )?;
        title.place(0.0, top)?;
        title.visual.SetOpacity(TITLE_OPACITY.0)?;
        visual.Children()?.InsertAtTop(&title.visual)?;
        let below = top + self.px(CAPTION_TITLE.1 + CAPTION_LINE_GAP);
        let mut year = None;
        if let Some(status) = &card.status {
            let line = self.status_line(status, CARD.0, &mut parts)?;
            line.SetOffset(point(0.0, below))?;
            visual.Children()?.InsertAtTop(&line)?;
        } else if !card.year.is_empty() {
            let drawn = self.text(&card.year, Font::Regular, YEAR, color::PRIMARY, CARD.0, 1)?;
            drawn.place(0.0, below)?;
            drawn.visual.SetOpacity(YEAR_OPACITY.0)?;
            visual.Children()?.InsertAtTop(&drawn.visual)?;
            year = Some(drawn);
        }
        Ok(Placed {
            visual,
            lift,
            art,
            ring,
            title,
            year,
            _parts: parts,
            picture: None,
            request: None,
        })
    }

    /// The focused card lifted with its ring and bright caption; the others at rest.
    fn show_focus(&self) -> Result<()> {
        let focused = self.active.then(|| self.model.focused()).flatten();
        for (&r, row) in &self.rows {
            for (&i, card) in &row.cards {
                let on = focused == Some((r, i));
                let pick = |pair: (f32, f32)| if on { pair.1 } else { pair.0 };
                self.motion.fade(
                    &card.ring.cast()?,
                    if on { 1.0 } else { 0.0 },
                    timing::FOCUS,
                )?;
                self.motion.scale_to(
                    &card.lift.cast()?,
                    if on { ART_SCALE } else { 1.0 },
                    timing::FOCUS,
                )?;
                self.motion.fade(
                    &card.title.visual.cast()?,
                    pick(TITLE_OPACITY),
                    timing::FOCUS,
                )?;
                if let Some(year) = &card.year {
                    self.motion
                        .fade(&year.visual.cast()?, pick(YEAR_OPACITY), timing::FOCUS)?;
                }
            }
        }
        Ok(())
    }

    fn draw_state(&mut self) -> Result<()> {
        self.state.Children()?.RemoveAll()?;
        self._drawn.clear();
        self.retry = None;
        let layout = Layout::new(XBOX);
        let scale = self.scale();
        let (width, height) = self.window;
        let children = self.state.Children()?;
        let mut drawn = Vec::new();
        match self.content.state.clone() {
            State::Rows => {}
            State::Loading => {
                // The marquee block, grown up from the region's bottom, then the row at the band's top.
                let block = [36.0, 11.0, 9.0, 9.0, SMALL.1];
                let total = block.iter().sum::<f32>() + SKELETON_GAP * (block.len() - 1) as f32;
                let left = self.px(MARQUEE_LEFT);
                let mut y = MARQUEE_BOTTOM - total;
                let bar = |x: f32, y: f32, w: f32, h: f32, r: f32, ink: u32| -> Result<()> {
                    let fill = self.round_fill(ink, self.px(w), self.px(h), self.px(r))?;
                    fill.SetOffset(point(self.px(x), self.px(y)))?;
                    children.InsertAtTop(&fill)
                };
                bar(MARQUEE_LEFT, y, 260.0, 36.0, 6.0, SKELETON_TITLE)?;
                y += 36.0 + SKELETON_GAP;
                let mut x = MARQUEE_LEFT;
                for w in [59.0, 41.0, 75.0] {
                    bar(x, y, w, 11.0, 3.0, SKELETON)?;
                    x += w + 7.0;
                }
                y += 11.0 + SKELETON_GAP;
                bar(MARQUEE_LEFT, y, 360.0, 9.0, 3.0, SKELETON)?;
                y += 9.0 + SKELETON_GAP;
                bar(MARQUEE_LEFT, y, 305.0, 9.0, 3.0, SKELETON)?;
                y += 9.0 + SKELETON_GAP;
                let label = self.text(
                    &self.content.loading,
                    Font::Regular,
                    SMALL,
                    SMALL_INK,
                    MARQUEE_WIDTH,
                    1,
                )?;
                label.place(left, self.px(y))?;
                children.InsertAtTop(&label.visual)?;
                drawn.push(label);
                bar(MARQUEE_LEFT, ROWS_TOP, 140.0, 18.0, 3.0, SKELETON)?;
                for k in 0..SKELETON_POSTERS {
                    bar(
                        MARQUEE_LEFT + k as f32 * (CARD.0 + ITEM_GAP),
                        ROWS_TOP + 18.0 + 12.0,
                        CARD.0,
                        CARD.1,
                        8.0,
                        SKELETON,
                    )?;
                }
            }
            State::Empty => {
                let (title, copy) = self.content.empty.clone();
                let total = EMPTY_ICON + EMPTY_GAP + EMPTY_TITLE.1 + EMPTY_GAP + SMALL.1;
                let mut y = ((height - self.px(total)) / 2.0).round();
                let icon = self.svg(INBOX, f32::from(0x9E_u8) / 255.0, self.px(EMPTY_ICON))?;
                icon.place(((width - self.px(EMPTY_ICON)) / 2.0).round(), y)?;
                children.InsertAtTop(&icon.visual)?;
                drawn.push(icon);
                y += self.px(EMPTY_ICON + EMPTY_GAP);
                let heading = self.text(
                    &title,
                    Font::Semibold,
                    EMPTY_TITLE,
                    color::PRIMARY,
                    layout.content_right - layout.content_left,
                    1,
                )?;
                centre(&heading, width, y)?;
                children.InsertAtTop(&heading.visual)?;
                drawn.push(heading);
                y += self.px(EMPTY_TITLE.1 + EMPTY_GAP);
                let hint = self.text(
                    &copy,
                    Font::Regular,
                    SMALL,
                    EMPTY_COPY_INK,
                    layout.content_right - layout.content_left,
                    1,
                )?;
                centre(&hint, width, y)?;
                children.InsertAtTop(&hint.visual)?;
                drawn.push(hint);
            }
            State::Error => {
                // LayoutV2.CentreError: the message centred on the screen, Retry one M under it.
                let (message, retry) = self.content.error.clone();
                let heading = message_line(&self.gfx, &layout, scale, &message, true)?;
                let y = ((height - self.px(layout.heading.line)) / 2.0).round();
                centre(&heading, width, y)?;
                children.InsertAtTop(&heading.visual)?;
                drawn.push(heading);
                let (visual, label) = pill(&self.gfx, &layout, scale, &retry, self.active)?;
                let size = visual.Size()?;
                let at = (
                    ((width - size.X) / 2.0).round(),
                    y + self.px(layout.heading.line + layout.gap_m),
                );
                visual.SetOffset(point(at.0, at.1))?;
                children.InsertAtTop(&visual)?;
                drawn.push(label);
                self.retry = Some([at.0, at.1, size.X, size.Y]);
            }
        }
        self._drawn = drawn;
        Ok(())
    }

    fn update_background(&mut self, old: &Background) -> Result<()> {
        let background = &self.content.background;
        let wash_changed = old.wash_size != background.wash_size || old.tint != background.tint;
        let art_changed = old.art_box != background.art_box
            || old.mask_size != background.mask_size
            || old.path != background.path
            || old.expects_art != background.expects_art;
        if wash_changed {
            self.draw_wash()?;
        }
        if art_changed {
            self.request_art()?;
        }
        Ok(())
    }

    fn draw_wash(&mut self) -> Result<()> {
        let background = &self.content.background;
        if background.tint.is_none() && self.wash.len() == 0 {
            return Ok(());
        }
        let size = background.wash_size;
        let tint = background.tint.unwrap_or(color::PAGE);
        // AmbientTint.WashAnimation's stops, with the same rounded byte coverage.
        let stops = [
            (0.00, 255),
            (0.12, 232),
            (0.26, 194),
            (0.45, 128),
            (0.62, 98),
            (0.80, 72),
            (1.00, 46),
        ]
        .map(|(offset, alpha)| gradient_stop(offset, tint, alpha));
        let page = [gradient_stop(0.0, color::PAGE, 255)];
        let Some(pixels) = gradient_pixels(
            size,
            false,
            ([1.0, 0.0], [0.0, 1.0], &stops),
            ([0.0, 0.0], [1.0, 1.0], &page),
        ) else {
            return Ok(());
        };
        let drawn = self.gfx.picture(&pixels)?;
        stretch(&drawn, self.window)?;
        let ui = self.ui.clone();
        self.wash.show(
            &self.gfx,
            &self.background_motion,
            vec![drawn],
            false,
            500,
            move |id| {
                ui.post(move || {
                    with("wash fade", |view| view.wash.ended(id));
                });
            },
        )
    }

    fn request_art(&mut self) -> Result<()> {
        if let Some(id) = self.art_request.take() {
            self.loader.cancel(id);
        }
        let background = &self.content.background;
        if !background.expects_art {
            if self.art_loaded {
                let ui = self.ui.clone();
                self.art.show(
                    &self.gfx,
                    &self.background_motion,
                    Vec::new(),
                    true,
                    500,
                    move |id| {
                        ui.post(move || {
                            with("art fade", |view| view.art.ended(id));
                        });
                    },
                )?;
                self.art_loaded = false;
            }
            return Ok(());
        }
        if let Some(path) = &background.path {
            let [_, _, w, h] = background.art_box.map(|v| self.px(v));
            if w >= 1.0 && h >= 1.0 {
                self.art_request =
                    Some(
                        self.loader
                            .request(path, (w as u32, h as u32), Fit::CentreQuarter, 0),
                    );
            }
        }
        Ok(())
    }

    fn paint_art(&mut self, pixels: &Pixels) -> Result<()> {
        let background = &self.content.background;
        let [x, y, w, h] = background.art_box.map(|v| self.px(v));
        // MaskedArt.LeftFade and MarqueeFade, rendered at the XAML mask's bitmap size.
        let horizontal = [
            gradient_stop(0.0, 0xFFFF_FFFF, 0),
            gradient_stop(0.68, 0xFFFF_FFFF, 255),
        ];
        let vertical = [
            gradient_stop(0.58, 0xFFFF_FFFF, 255),
            gradient_stop(1.0, 0xFFFF_FFFF, 0),
        ];
        let Some(mask_pixels) = gradient_pixels(
            background.mask_size,
            true,
            ([0.0, 0.0], [1.0, 0.0], &horizontal),
            ([0.0, 0.0], [0.0, 1.0], &vertical),
        ) else {
            return Ok(());
        };
        let mask = self.gfx.picture(&mask_pixels)?;
        let image = self.gfx.picture(pixels)?;
        let brush = self.gfx.compositor.CreateMaskBrush()?;
        let mask_brush = mask
            .visual
            .Brush()?
            .cast::<windows::UI::Composition::CompositionSurfaceBrush>()?;
        mask_brush.SetStretch(windows::UI::Composition::CompositionStretch::Fill)?;
        brush.SetMask(&mask_brush)?;
        brush.SetSource(&image.visual.Brush()?)?;
        image.visual.SetBrush(&brush)?;
        image.visual.SetSize(Vector2 { X: w, Y: h })?;
        image.place(x, y)?;
        mask.visual.SetIsVisible(false)?;
        let ui = self.ui.clone();
        self.art.show(
            &self.gfx,
            &self.background_motion,
            vec![image, mask],
            true,
            500,
            move |id| {
                ui.post(move || {
                    with("art fade", |view| view.art.ended(id));
                });
            },
        )?;
        self.art_loaded = true;
        Ok(())
    }

    pub fn background_loaded(&self) -> (bool, bool) {
        (
            self.art_loaded,
            self.content.background.tint.is_some() && self.wash.len() > 0,
        )
    }

    /// Ignore late files for cards already scrolled out of the window.
    pub fn picture(&mut self, key: &str, path: Option<PathBuf>) -> Result<()> {
        if self.asked.remove(key) {
            self.files.insert(key.to_owned(), path);
            self.request_picture(key);
        }
        Ok(())
    }

    fn request_picture(&mut self, key: &str) {
        let (Some(Some(path)), Some(cards)) = (self.files.get(key), self.posters.get(key)) else {
            return;
        };
        let size = (self.px(CARD.0) as u32, self.px(CARD.1) as u32);
        for &(r, i) in cards {
            let Some(placed) = self.rows.get_mut(&r).and_then(|row| row.cards.get_mut(&i)) else {
                continue;
            };
            if placed.picture.is_some() || placed.request.is_some() {
                continue;
            }
            let first = self.model.rail(r).map_or(0, |rail| rail.first());
            let priority = (r.abs_diff(self.model.row()) * 16 + i.abs_diff(first)) as u32;
            let id = self.loader.request(path, size, Fit::Centre, priority);
            placed.request = Some(id);
            self.requests.insert(id, (r, i));
        }
    }

    fn show_picture(&mut self, id: u64, pixels: &Pixels) -> Result<()> {
        let Some((r, i)) = self.requests.remove(&id) else {
            return Ok(());
        };
        let Some(placed) = self
            .rows
            .get_mut(&r)
            .and_then(|row| row.cards.get_mut(&i))
            .filter(|p| p.request == Some(id))
        else {
            return Ok(());
        };
        placed.request = None;
        let drawn = self.gfx.picture(pixels)?;
        let children = placed.art.Children()?;
        let fill = children.First()?.Current()?;
        drawn.visual.SetOpacity(0.0)?;
        children.InsertAbove(&drawn.visual, &fill)?;
        self.motion
            .fade(&drawn.visual.cast()?, 1.0, timing::FOCUS)?;
        placed.picture = Some(drawn);
        Ok(())
    }

    /// Uploads decoded pictures, a few milliseconds at a time.
    fn show_pictures(&mut self) -> Result<()> {
        let budget = UploadBudget::start();
        while let Some((id, picture)) = self.loader.take_finished() {
            if self.art_request == Some(id) {
                self.art_request = None;
                match picture {
                    Ok(pixels) => self.paint_art(&pixels)?,
                    Err(error) => log::write(&format!("requests background: {error}")),
                }
            } else {
                match picture {
                    Ok(pixels) => self.show_picture(id, &pixels)?,
                    Err(error) => {
                        if let Some((r, i)) = self.requests.remove(&id) {
                            if let Some(placed) =
                                self.rows.get_mut(&r).and_then(|row| row.cards.get_mut(&i))
                            {
                                placed.request = None;
                            }
                            log::write(&format!("requests card {r}/{i}: {error}"));
                        }
                    }
                }
            }
            if budget.spent() {
                self.ui.post_idle(|| {
                    with("pictures", RequestsView::show_pictures);
                });
                break;
            }
        }
        Ok(())
    }

    /// Focus on `card` of `row` (the first card of the first row after the menu: `row` -1).
    pub fn focus(&mut self, row: i32, card: i32) -> Result<()> {
        let before = self.model.row();
        if row < 0 {
            self.model.reset();
        } else {
            self.model.focus(row as usize, card.max(0) as usize);
        }
        self.after_move(before)?;
        self.tell();
        Ok(())
    }

    fn after_move(&mut self, before: usize) -> Result<()> {
        self.realise()?;
        if self.model.row() != before {
            self.motion
                .slide_y(&self.scroll.cast()?, self.scroll_y(), timing::SCROLL)?;
        }
        for (&r, row) in &self.rows {
            let x = self.track_x(r);
            self.motion.slide_x(&row.track.cast()?, x, timing::SCROLL)?;
        }
        self.show_focus()
    }

    pub fn input(&mut self, action: Action) -> Result<Move> {
        let before = self.model.row();
        let moved = self.model.apply(action);
        match moved {
            Move::Moved => {
                self.after_move(before)?;
                self.tell();
            }
            Move::Retry => self.send(Event::Retry),
            _ => {}
        }
        Ok(moved)
    }

    fn tell(&self) {
        let (row, card) = self
            .model
            .focused()
            .map_or((-1, -1), |(r, c)| (int(r), int(c)));
        self.send(Event::Focus(row, card, self.focus_name()));
    }

    /// What focus is on, by name.
    pub fn focus_name(&self) -> String {
        match (&self.content.state, self.model.focused()) {
            (State::Rows, Some((r, c))) => self.content.rows[r].cards[c].name.clone(),
            (State::Error, _) => self.content.error.1.clone(),
            _ => String::new(),
        }
    }

    pub fn focused(&self) -> Option<(usize, usize)> {
        self.model.focused()
    }

    /// The state shown, the rows, the cards made and those with their picture.
    pub fn stats(&self) -> (&'static str, usize, usize, usize) {
        let state = match self.content.state {
            State::Loading => "loading",
            State::Empty => "empty",
            State::Error => "error",
            State::Rows => "rows",
        };
        let cards = self.rows.values().map(|r| r.cards.len()).sum();
        let shown = self
            .rows
            .values()
            .flat_map(|r| r.cards.values())
            .filter(|c| c.picture.is_some())
            .count();
        (state, self.rows.len(), cards, shown)
    }

    pub fn set_active(&mut self, active: bool) -> Result<()> {
        if active != self.active {
            self.active = active;
            self.show_focus()?;
            if self.content.state == State::Error {
                self.draw_state()?;
            }
        }
        Ok(())
    }

    pub fn resize(&mut self, window: (f32, f32)) -> Result<()> {
        if window != self.window {
            self.window = window;
            self.draw_wash()?;
            self.request_art()?;
            self.redraw()?;
        }
        Ok(())
    }

    fn redraw(&mut self) -> Result<()> {
        self.draw_marquee()?;
        self.draw_rows()?;
        self.draw_state()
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
            log::write("graphics device lost: rebuilding the requests page");
            self.rebuilding = true;
            self.ui.post_idle(|| {
                with("rebuild", RequestsView::rebuild);
            });
        }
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

    pub fn rebuild(&mut self) -> Result<()> {
        self.rebuilding = false;
        self.gfx.recreate_device()?;
        self.loader = new_loader(&self.ui)?;
        self.art_request = None;
        self.art_loaded = false;
        self.art.clear()?;
        self.wash.clear()?;
        self.draw_wash()?;
        self.request_art()?;
        self.requests.clear();
        for row in self.rows.values_mut() {
            for card in row.cards.values_mut() {
                card.request = None;
            }
        }
        let _ = &self.root;
        self.redraw()
    }

    pub fn trueline(&self) -> Option<String> {
        let layout = Layout::new(XBOX);
        let scale = self.scale();
        let size = (self.window.0 / scale, self.window.1 / scale);
        let mut screen = Screen::new("Rust requests", &layout, size, false);
        let band = self.px(ROWS_TOP);
        let scroll = self.scroll_y();
        for &r in self.rows.keys() {
            let row = &self.content.rows[r];
            let y = band + scroll + self.px(row.top) + self.px(row.art);
            if y < band || y > self.window.1 {
                continue;
            }
            let rail = self.model.rail(r);
            let range = rail.map_or(0..0, |rail| rail.on_screen());
            for i in range {
                let x = self.card_x(i) + self.track_x(r);
                let px = [x, y, self.px(CARD.0), self.px(CARD.1)];
                let name = &row.cards[i].name;
                let part = Part::new(
                    format!("card{r}.{i}"),
                    "button",
                    name,
                    Rect::from_px(px, scale, (0.0, 0.0)),
                )
                .with("spaced", format!("row{r}"));
                screen.push(part);
            }
        }
        if let Some(px) = self.retry {
            screen.push(Part::new(
                "retry",
                "button",
                &self.content.error.1,
                Rect::from_px(px, scale, (0.0, 0.0)),
            ));
        }
        Some(screen.to_json())
    }
}

fn int(value: usize) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

fn gradient_stop(offset: f32, rgb: u32, alpha: u8) -> Stop {
    let [b, g, r, _] = rgb.to_le_bytes();
    Stop {
        offset,
        bgra: [b.into(), g.into(), r.into(), alpha.into()],
    }
}

type Ramp<'a> = ([f32; 2], [f32; 2], &'a [Stop]);

fn gradient_pixels(
    (width, height): (u32, u32),
    mask: bool,
    top: Ramp<'_>,
    under: Ramp<'_>,
) -> Option<Pixels> {
    if !(1..=960).contains(&width) || !(1..=540).contains(&height) {
        return None;
    }
    let mut data = vec![0; (width * height * 4) as usize];
    if !bale_gradient::render_pair((width, height), mask, top, under, &mut data) {
        return None;
    }
    if mask {
        for pixel in data.chunks_exact_mut(4) {
            let alpha = pixel[3];
            pixel[..3].fill(alpha);
        }
    }
    Some(Pixels {
        width,
        height,
        data,
    })
}

fn stretch(drawn: &Drawn, (width, height): (f32, f32)) -> Result<()> {
    let brush = drawn
        .visual
        .Brush()?
        .cast::<windows::UI::Composition::CompositionSurfaceBrush>()?;
    brush.SetStretch(windows::UI::Composition::CompositionStretch::Fill)?;
    drawn.visual.SetSize(Vector2 {
        X: width,
        Y: height,
    })
}
