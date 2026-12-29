//! Search's rail "Available to request" (ui-pages.md B.2 item 5): a landing's poster row with its heading and the row-end
//! fade, under the grid's last row of cards. It lies in the grid's scrolling visual, so the grid's one scroll brings it to
//! rest; Left and Right slide its strip by whole slots ([`crate::rail::Rail`]).

use std::ops::Range;

use windows::UI::Composition::{ContainerVisual, Visual};
use windows_core::{Interface, Result};
use windows_numerics::Vector2;

use super::card::CardView;
use super::gfx::{EdgeFade, Fade, Graphics, point};
use super::motion::Motion;
use super::rows::RowView;
use crate::grid_content::Item;
use crate::layout::{Layout, timing};
use crate::rail::Rail;
use crate::trueline::{Item as Part, Rect, Screen, push_card};

/// The heading over the posters.
pub const HEADING: &str = "Available to request";

pub struct RequestRail {
    /// In the grid's scrolling visual, its top at the heading's.
    pub visual: ContainerVisual,
    pub row: RowView,
    _edges: Vec<EdgeFade>,
}

impl RequestRail {
    /// The rail without cards, in `parent`; `width`: the window's, in pixels.
    pub fn new(
        gfx: &Graphics,
        layout: &Layout,
        scale: f32,
        width: f32,
        parent: &ContainerVisual,
    ) -> Result<Self> {
        let px = |epx: f32| (epx * scale).round();
        let compositor = &gfx.compositor;
        let visual = compositor.CreateContainerVisual()?;
        let row = RowView::new(gfx, layout, scale, HEADING, &layout.poster)?;
        // As a landing's rows: drawn directly between the safe edges, in the side margins a picture of them through the
        // edge fade. The picture's source has no transform or clip of its own.
        let host = compositor.CreateContainerVisual()?;
        host.Children()?.InsertAtTop(&row.visual)?;
        let height = px(layout.row_height(&layout.poster));
        let (left, right) = (px(layout.safe_left), px(layout.safe_right));
        let window = compositor.CreateContainerVisual()?;
        window.SetSize(Vector2 {
            X: width,
            Y: height,
        })?;
        window.SetClip(&compositor.CreateInsetClipWithInsets(left, 0.0, width - right, 0.0)?)?;
        window.Children()?.InsertAtTop(&host)?;
        visual.Children()?.InsertAtTop(&window)?;
        let mut edges = Vec::new();
        for (from, to, fade) in [(0.0, left, Fade::ToRight), (right, width, Fade::ToLeft)] {
            let size = Vector2 {
                X: to - from,
                Y: height,
            };
            let edge = gfx.edge_fade(&host.cast()?, point(from, 0.0), size, fade)?;
            visual.Children()?.InsertAtTop(&edge.visual)?;
            edges.push(edge);
        }
        parent.Children()?.InsertAtTop(&visual)?;
        Ok(Self {
            visual,
            row,
            _edges: edges,
        })
    }

    /// Adds the cards that `rail` shows or may show next.
    pub fn realise(
        &mut self,
        gfx: &Graphics,
        layout: &Layout,
        scale: f32,
        rail: &Rail,
        titles: &[Item],
    ) -> Result<()> {
        let slots = &layout.poster;
        for index in rail.realised() {
            if self.row.cards.contains_key(&index) {
                continue;
            }
            let card = CardView::new(gfx, layout, scale, slots, &titles[index].face, None)?;
            let x = ((slots.left + index as f32 * slots.pitch) * scale).round();
            card.visual.SetOffset(point(x, 0.0))?;
            self.row.strip.Children()?.InsertAtTop(&card.visual)?;
            self.row.cards.insert(index, card);
        }
        self.row.rings.raise(&self.row.strip)
    }

    /// The heading at `top` in the scrolling visual (epx), the strip on the rail's first visible title, the ring and the
    /// bright caption on `focused`.
    pub fn place(
        &mut self,
        (gfx, motion): (&Graphics, &Motion),
        (layout, scale): (&Layout, f32),
        top: f32,
        rail: &Rail,
        focused: Option<usize>,
        animate: bool,
    ) -> Result<()> {
        let px = |epx: f32| (epx * scale).round();
        self.visual.SetOffset(point(0.0, px(top)))?;
        let slots = &layout.poster;
        let x = -px(rail.first() as f32 * slots.pitch);
        if animate {
            motion.slide_x(&self.row.strip.cast::<Visual>()?, x, timing::SCROLL)?;
        } else {
            self.row
                .strip
                .SetOffset(point(x, px(layout.heading_to_art)))?;
        }
        self.row.set_focus(gfx, motion, slots, scale, focused)
    }

    /// Drops the cards outside `keep`: the decodes to end.
    pub fn trim(&mut self, keep: Range<usize>) -> Result<Vec<u64>> {
        let mut ended = Vec::new();
        let gone = self
            .row
            .cards
            .extract_if(.., |index, _| !keep.contains(index));
        for (_, card) in gone {
            self.row.strip.Children()?.Remove(&card.visual)?;
            ended.extend(card.request);
        }
        Ok(ended)
    }

    /// The rail's parts for Trueline at rest, `y` its heading's top on screen (epx), `first` its first visible title.
    pub fn trueline(
        &self,
        screen: &mut Screen,
        layout: &Layout,
        scale: f32,
        (y, first): (f32, usize),
        shown: (f32, f32, f32, f32),
    ) {
        let slots = &layout.poster;
        let row_box = Rect::new(0.0, y, layout.platform.width, layout.row_height(slots));
        if !row_box.meets(shown) {
            return;
        }
        let id = "requests";
        screen.push(Part::new(id, "row", HEADING, row_box));
        if let Ok(heading) = self.row.heading.rect() {
            let at = Rect::from_px(heading, scale, (0.0, y));
            screen.push(
                Part::new(format!("{id}-heading"), "heading", HEADING, at)
                    .with("in", id)
                    .with("edge", "left"),
            );
        }
        let ring = self.row.rings.at().map(|(x, _)| x);
        for (&index, card) in &self.row.cards {
            let x = slots.left + index as f32 * slots.pitch;
            let art_at = (x - first as f32 * slots.pitch, y + layout.heading_to_art);
            if !Rect::new(art_at.0, art_at.1, slots.width, slots.height).meets(shown) {
                continue;
            }
            let focused = ring == Some((x * scale).round());
            let reach = focused.then_some(layout.focus_reach);
            let Ok(mut parts) = card.trueline_parts(scale, art_at, slots, reach) else {
                continue;
            };
            parts.bleed = row_box.y + row_box.h > layout.safe_bottom;
            push_card(screen, &format!("{id}-card{index}"), id, &parts);
        }
    }
}
