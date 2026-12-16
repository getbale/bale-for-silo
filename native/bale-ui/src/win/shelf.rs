//! The player's Options shelf drawn over the controls (ui-components.md §B.3 item 5): the tab line, then the open tab's
//! content, bottom-up from the timeline (`crate::shelf` has the model and the geometry). The host keeps focus, keys,
//! actions and data, and sends the model again on every change.
//!
//! The pills are the season tabs' pills and the thumbnails' focus ring the cards' rings; a row wider than the content
//! scrolls (one target per focus move, from the previous target) under an edge fade in the margins, as §2.3 rule 4.
//! Chapter pictures come from the host's artwork cache as files, decoded by the shared picture workers; a thumbnail
//! without one is a plain tile.
//!
//! Cost: nothing per frame; a change draws the shelf again (a few dozen visuals), the row only slides.

use std::collections::HashMap;
use std::path::Path;

use windows::UI::Composition::{CompositionClip, ContainerVisual, Visual};
use windows_core::{Interface, Result};
use windows_numerics::Vector2;

use super::card::Rings;
use super::detail::{TAB_REST, season_pill};
use super::gfx::{Drawn, EdgeFade, Fade, Graphics, point};
use super::motion::Motion;
use super::panel::DISABLED;
use super::pictures::{Fit, Loader, Pixels};
use super::text::{Font, Text};
use crate::detail_page::SeasonTab;
use crate::layout::{Layout, Slots, color, timing};
use crate::shelf::{Content, Metrics, STATS_PAGE, Shelf};

/// The player's title block as its controls draw it (eyebrow, title), in epx.
#[derive(Clone, Copy, Debug)]
pub struct TitleStyle {
    pub eyebrow_size: f32,
    pub eyebrow_line: f32,
    pub eyebrow_gap: f32,
    pub tracking: f32,
    pub title_size: f32,
    pub title_line: f32,
    pub eyebrow_ink: u32,
}

impl TitleStyle {
    fn height(&self, eyebrow: bool) -> f32 {
        self.title_line
            + if eyebrow {
                self.eyebrow_line + self.eyebrow_gap
            } else {
                0.0
            }
    }
}

/// The scrolling row (pills or thumbnails): a clip band, a still host the edge fades picture, the sliding row in it.
struct Row {
    clip: ContainerVisual,
    row: ContainerVisual,
    items: ContainerVisual,
    rings: Option<Rings>,
    edges: Vec<(EdgeFade, bool)>,
    /// The tab and the band (top, height in px) the row was made for.
    made_for: (usize, f32, f32),
    /// The scroll target, px.
    scroll: f32,
    /// Not drawn yet: the first target is set, not slid to.
    fresh: bool,
}

pub struct ShelfView {
    root: ContainerVisual,
    fixed: ContainerVisual,
    motion: Motion,
    row: Option<Row>,
    shelf: Shelf,
    drawn: Vec<Drawn>,
    /// Chapter pictures by key, uploaded, and the requests in flight by id. A tile without one stays plain.
    pictures: HashMap<String, Drawn>,
    asked: HashMap<u64, String>,
    scale: f32,
}

#[allow(clippy::too_many_arguments)]
fn text(
    gfx: &Graphics,
    s: &str,
    font: Font,
    size: f32,
    line: f32,
    ink: u32,
    max: f32,
    spacing: f32,
) -> Result<Drawn> {
    gfx.text(&Text {
        text: s,
        font,
        size,
        line,
        color: ink,
        max_width: max.max(1.0),
        max_lines: 1,
        spacing,
    })
}

fn ink_width(drawn: &Drawn) -> Result<f32> {
    Ok(drawn.rect()?[2])
}

/// A Stats page dot that is not the current page: white 35 % (the approved render), so the white one stands out.
const DOT_REST: u32 = 0x59FF_FFFF;

fn tertiary() -> u32 {
    color::with_alpha(color::PRIMARY, color::TERTIARY_OPACITY)
}

impl ShelfView {
    pub fn new(gfx: &Graphics, parent: &ContainerVisual) -> Result<Self> {
        let root = gfx.compositor.CreateContainerVisual()?;
        let fixed = gfx.compositor.CreateContainerVisual()?;
        root.Children()?.InsertAtTop(&fixed)?;
        parent.Children()?.InsertAtTop(&root)?;
        Ok(Self {
            root,
            fixed,
            motion: Motion::new(&gfx.compositor)?,
            row: None,
            shelf: Shelf::default(),
            drawn: Vec::new(),
            pictures: HashMap::new(),
            asked: HashMap::new(),
            scale: 0.0,
        })
    }

    /// Puts the shelf on top of `parent` again (the controls draw their visuals anew).
    pub fn attach(&self, parent: &ContainerVisual) -> Result<()> {
        if let Ok(old) = self.root.Parent() {
            let _ = old.Children()?.Remove(&self.root);
        }
        parent.Children()?.InsertAtTop(&self.root)
    }

    pub fn shelf(&self) -> &Shelf {
        &self.shelf
    }

    /// The row's scroll target in epx (0 without a row).
    pub fn scroll(&self) -> f32 {
        match (&self.row, self.scale) {
            (Some(row), scale) if scale > 0.0 => row.scroll / scale,
            _ => 0.0,
        }
    }

    /// Asks for the picture of `key` (its file, or none) unless it is here or asked for already.
    pub fn want(&mut self, loader: &mut Loader, key: &str, path: Option<&Path>, size: (u32, u32)) {
        if self.pictures.contains_key(key) || self.asked.values().any(|k| k == key) {
            return;
        }
        if let Some(path) = path {
            let id = loader.request(path, size, Fit::Centre, 0);
            self.asked.insert(id, key.to_owned());
        }
    }

    /// A finished decode: kept for its tile; true when the shelf shows it.
    pub fn picture(
        &mut self,
        gfx: &Graphics,
        id: u64,
        pixels: std::result::Result<Pixels, String>,
    ) -> Result<bool> {
        let Some(key) = self.asked.remove(&id) else {
            return Ok(false);
        };
        match pixels {
            Ok(pixels) => {
                self.pictures.insert(key.clone(), gfx.picture(&pixels)?);
            }
            Err(error) => crate::log::write(&format!("shelf picture {key}: {error}")),
        }
        Ok(
            matches!(&self.shelf.content, Content::Chapters(tiles) if tiles.iter().any(|t| t.key == key)),
        )
    }

    /// The model the next [`Self::draw`] shows.
    pub fn stage(&mut self, shelf: Shelf) {
        self.shelf = shelf;
    }

    /// Draws the model bottom-up from the timeline's top (`bar_top`, px) in a `window`-sized page at `scale`.
    pub fn draw(
        &mut self,
        gfx: &Graphics,
        layout: &Layout,
        scale: f32,
        window: (f32, f32),
        bar_top: f32,
        title: &TitleStyle,
    ) -> Result<()> {
        if scale != self.scale {
            self.drop_row()?;
            self.scale = scale;
        }
        let m = Metrics::new(layout);
        let px = |epx: f32| (epx * scale).round();
        let shelf = &self.shelf;
        let title_block = match &shelf.content {
            Content::Info(info) => title.height(!info.eyebrow.is_empty()),
            _ => 0.0,
        };
        let height = m.content_height(&shelf.content, title_block);
        let ring = matches!(shelf.content, Content::Chapters(_));
        let (labels_top, content_top) = m.place(height, bar_top / scale, ring);
        let (left, right) = (px(m.left), px(m.right));
        self.fixed.Children()?.RemoveAll()?;
        let fixed = self.fixed.Children()?;
        let mut drawn = Vec::new();

        // The tab line: caption, capitals, tracked; the open tab white with a 1u underline, the others tertiary.
        let (caption, caption_line) = (m.caption_size * scale, px(m.caption_line));
        let tracking = title.tracking * caption;
        let label_y = px(labels_top);
        let mut x = left;
        for (i, name) in shelf.tabs.iter().enumerate() {
            let open = i == shelf.tab;
            let ink = if open { color::PRIMARY } else { tertiary() };
            let label = text(
                gfx,
                name,
                Font::Semibold,
                caption,
                caption_line,
                ink,
                right - x,
                tracking,
            )?;
            label.place(x, label_y)?;
            fixed.InsertAtTop(&label.visual)?;
            let w = ink_width(&label)?;
            if open {
                let line = gfx.fill(color::PRIMARY, w, px(m.underline).max(1.0))?;
                line.SetOffset(point(x, label_y + caption_line))?;
                fixed.InsertAtTop(&line)?;
            }
            drawn.push(label);
            x += w + px(m.l);
        }

        let top = px(content_top);
        let body = (m.body_size * scale, px(m.body_line));
        let mut row_wanted = false;
        match &shelf.content {
            Content::Empty => {}
            Content::Info(info) => {
                let mut y = top;
                if !info.eyebrow.is_empty() {
                    let eyebrow = text(
                        gfx,
                        &info.eyebrow,
                        Font::Semibold,
                        title.eyebrow_size * scale,
                        px(title.eyebrow_line),
                        title.eyebrow_ink,
                        right - left,
                        title.tracking * title.eyebrow_size * scale,
                    )?;
                    eyebrow.place(left, y)?;
                    fixed.InsertAtTop(&eyebrow.visual)?;
                    y += px(title.eyebrow_line + title.eyebrow_gap);
                    drawn.push(eyebrow);
                }
                let name = text(
                    gfx,
                    &info.title,
                    Font::Bold,
                    title.title_size * scale,
                    px(title.title_line),
                    color::PRIMARY,
                    right - left,
                    0.0,
                )?;
                name.place(left, y)?;
                fixed.InsertAtTop(&name.visual)?;
                y += px(title.title_line + m.s);
                drawn.push(name);
                let facts = text(
                    gfx,
                    &info.facts,
                    Font::Regular,
                    body.0,
                    body.1,
                    color::PRIMARY,
                    right - left,
                    0.0,
                )?;
                facts.place(left, y)?;
                fixed.InsertAtTop(&facts.visual)?;
                y += body.1;
                drawn.push(facts);
                let ends = text(
                    gfx,
                    &info.ends,
                    Font::Regular,
                    caption,
                    caption_line,
                    tertiary(),
                    right - left,
                    0.0,
                )?;
                ends.place(left, y)?;
                fixed.InsertAtTop(&ends.visual)?;
                drawn.push(ends);
            }
            Content::Stats(stats) => {
                // Three columns of label (tertiary) and value (white, right-aligned), three rows of 12u.
                let row_h = px(m.stats_row);
                for (i, (label, value)) in stats.rows.iter().take(STATS_PAGE).enumerate() {
                    let [cx, cy, cw] = m.stats_cell(i);
                    let (cx, cw) = (px(cx), px(cw));
                    let y = top + px(cy) + ((row_h - body.1) / 2.0).round();
                    let label = text(
                        gfx,
                        label,
                        Font::Regular,
                        body.0,
                        body.1,
                        tertiary(),
                        cw,
                        0.0,
                    )?;
                    label.place(cx, y)?;
                    let room = cw - ink_width(&label)? - px(m.s);
                    let value = text(
                        gfx,
                        value,
                        Font::Regular,
                        body.0,
                        body.1,
                        color::PRIMARY,
                        room,
                        0.0,
                    )?;
                    value.place(cx + cw - ink_width(&value)?, y)?;
                    fixed.InsertAtTop(&label.visual)?;
                    fixed.InsertAtTop(&value.visual)?;
                    drawn.push(label);
                    drawn.push(value);
                }
                // At the tab line's right end: "‹ n / N ›" and one dot per page, the current one white.
                let dot = px(m.dot).max(1.0);
                let gap = px(m.s);
                let dots_w = stats.pages as f32 * dot + stats.pages.saturating_sub(1) as f32 * gap;
                let mut dx = right - dots_w;
                let dot_y = label_y + ((caption_line - dot) / 2.0).round();
                for page in 0..stats.pages {
                    let ink = if page == stats.page {
                        color::PRIMARY
                    } else {
                        DOT_REST
                    };
                    let disc = gfx.fill(ink, dot, dot)?;
                    disc.SetClip(&gfx.rounded_clip(dot, dot, dot / 2.0)?)?;
                    disc.SetOffset(point(dx, dot_y))?;
                    fixed.InsertAtTop(&disc)?;
                    dx += dot + gap;
                }
                // The grid has focus: its page label is white.
                let ink = if !shelf.on_tab && shelf.item.is_some() {
                    color::PRIMARY
                } else {
                    tertiary()
                };
                let pages = text(
                    gfx,
                    &stats.label,
                    Font::Regular,
                    caption,
                    caption_line,
                    ink,
                    right - left,
                    0.0,
                )?;
                pages.place(right - dots_w - px(m.m) - ink_width(&pages)?, label_y)?;
                fixed.InsertAtTop(&pages.visual)?;
                drawn.push(pages);
            }
            Content::Pills(_) | Content::Chapters(_) => row_wanted = true,
        }
        self.drawn = drawn;
        if row_wanted {
            self.draw_row(gfx, layout, &m, scale, window, top)?;
        } else {
            self.drop_row()?;
        }
        Ok(())
    }

    fn drop_row(&mut self) -> Result<()> {
        if let Some(row) = self.row.take() {
            let _ = self.root.Children()?.Remove(&row.clip);
            for (edge, _) in &row.edges {
                let _ = self.root.Children()?.Remove(&edge.visual);
            }
        }
        Ok(())
    }

    fn draw_row(
        &mut self,
        gfx: &Graphics,
        layout: &Layout,
        m: &Metrics,
        scale: f32,
        window: (f32, f32),
        top: f32,
    ) -> Result<()> {
        let px = |epx: f32| (epx * scale).round();
        let (left, right) = (px(m.left), px(m.right));
        let reach = px(layout.focus_reach);
        let chapters = matches!(self.shelf.content, Content::Chapters(_));
        let band_h = if chapters {
            px(m.tile_height)
        } else {
            px(m.tab_height)
        };
        let made_for = (self.shelf.tab, top, band_h);
        if self
            .row
            .as_ref()
            .is_some_and(|row| row.made_for != made_for)
        {
            self.drop_row()?;
        }
        if self.row.is_none() {
            let c = &gfx.compositor;
            let clip = c.CreateContainerVisual()?;
            clip.SetSize(Vector2 {
                X: window.0,
                Y: window.1,
            })?;
            // Room for the focus ring around a thumbnail; the margins show the row only through the edge fades.
            let inset: CompositionClip = c
                .CreateInsetClipWithInsets(
                    left - reach,
                    top - reach,
                    window.0 - right - reach,
                    window.1 - top - band_h - reach,
                )?
                .cast()?;
            clip.SetClip(&inset)?;
            let host = c.CreateContainerVisual()?;
            host.SetSize(Vector2 {
                X: window.0,
                Y: window.1,
            })?;
            let row = c.CreateContainerVisual()?;
            let items = c.CreateContainerVisual()?;
            row.Children()?.InsertAtTop(&items)?;
            host.Children()?.InsertAtTop(&row)?;
            clip.Children()?.InsertAtTop(&host)?;
            self.root.Children()?.InsertAtTop(&clip)?;
            let rings = if chapters {
                let slots = Slots {
                    count: 1,
                    width: m.tile_width,
                    height: m.tile_height,
                    pitch: m.tile_width + m.s,
                    left: m.left,
                    radius: m.tile_radius,
                };
                Some(Rings::new(gfx, &row, layout, scale, &slots)?)
            } else {
                None
            };
            let mut edges = Vec::new();
            let (band_top, band) = (top - reach, band_h + 2.0 * reach);
            for (from, to, fade) in [
                (0.0, left - reach, Fade::ToRight),
                (right + reach, window.0, Fade::ToLeft),
            ] {
                let edge = gfx.edge_fade(
                    &host.cast::<Visual>()?,
                    point(from, band_top),
                    Vector2 {
                        X: (to - from).max(1.0),
                        Y: band,
                    },
                    fade,
                )?;
                edge.visual.SetIsVisible(false)?;
                self.root.Children()?.InsertAtTop(&edge.visual)?;
                edges.push((edge, false));
            }
            self.row = Some(Row {
                clip,
                row,
                items,
                rings,
                edges,
                made_for,
                scroll: 0.0,
                fresh: true,
            });
        }
        let row = self.row.as_mut().ok_or_else(windows_core::Error::empty)?;
        let items = row.items.Children()?;
        // Pictures stay ours across redraws: take them out of the tiles about to go.
        for picture in self.pictures.values() {
            if let Ok(parent) = picture.visual.Parent() {
                let _ = parent.Children()?.Remove(&picture.visual);
            }
        }
        items.RemoveAll()?;
        let focused = (!self.shelf.on_tab).then_some(self.shelf.item).flatten();
        let mut boxes = Vec::new();
        let mut drawn = Vec::new();
        let mut x = left;
        match &self.shelf.content {
            Content::Pills(pills) => {
                for (i, pill) in pills.items.iter().enumerate() {
                    let tab = SeasonTab {
                        name: pill.label.clone(),
                        count: String::new(),
                        watched: 0.0,
                    };
                    let (visual, w, parts) =
                        season_pill(gfx, layout, scale, &tab, focused == Some(i), pill.selected)?;
                    visual.SetOffset(point(x, top))?;
                    if !pill.enabled {
                        visual.SetOpacity(DISABLED)?;
                    }
                    items.InsertAtTop(&visual)?;
                    drawn.extend(parts);
                    boxes.push((x - left, w));
                    x += w + px(m.s);
                }
                if !pills.hint.is_empty() {
                    // The one-line hint beside the row (Video's auto-play pill), caption tertiary.
                    let caption_line = px(m.caption_line);
                    let hint = text(
                        gfx,
                        &pills.hint,
                        Font::Regular,
                        m.caption_size * scale,
                        caption_line,
                        tertiary(),
                        (right - x - px(m.s)).max(1.0),
                        0.0,
                    )?;
                    hint.place(
                        x - px(m.s) + px(m.m),
                        top + ((band_h - caption_line) / 2.0).round(),
                    )?;
                    items.InsertAtTop(&hint.visual)?;
                    drawn.push(hint);
                }
            }
            Content::Chapters(tiles) => {
                let (w, h) = (px(m.tile_width), px(m.tile_height));
                let radius = px(m.tile_radius);
                for tile in tiles {
                    let visual = gfx.compositor.CreateContainerVisual()?;
                    visual.SetSize(Vector2 { X: w, Y: h })?;
                    visual.SetOffset(point(x, top))?;
                    let body = gfx.compositor.CreateContainerVisual()?;
                    body.SetSize(Vector2 { X: w, Y: h })?;
                    body.SetClip(&gfx.rounded_clip(w, h, radius)?)?;
                    body.Children()?.InsertAtTop(&gfx.fill(
                        color::with_alpha(color::PRIMARY, TAB_REST),
                        w,
                        h,
                    )?)?;
                    if let Some(picture) = self.pictures.get(&tile.key) {
                        picture.place(0.0, 0.0)?;
                        body.Children()?.InsertAtTop(&picture.visual)?;
                    }
                    // Number and start time on a gradient at the bottom of the art.
                    let shade = gfx.gradient(
                        &[
                            (0.0, color::with_alpha(color::ARTWORK_SHADOW, 0.0)),
                            (
                                1.0,
                                color::with_alpha(color::ARTWORK_SHADOW, color::SCRIM_ROW),
                            ),
                        ],
                        true,
                        w,
                        (h / 2.0).round(),
                    )?;
                    shade.SetOffset(point(0.0, h - (h / 2.0).round()))?;
                    body.Children()?.InsertAtTop(&shade)?;
                    visual.Children()?.InsertAtTop(&body)?;
                    let caption_line = px(m.caption_line);
                    let label = text(
                        gfx,
                        &tile.caption,
                        Font::Semibold,
                        m.caption_size * scale,
                        caption_line,
                        color::PRIMARY,
                        w - 2.0 * px(m.s),
                        0.0,
                    )?;
                    label.place(px(m.s), h - px(m.s) - caption_line)?;
                    visual.Children()?.InsertAtTop(&label.visual)?;
                    drawn.push(label);
                    items.InsertAtTop(&visual)?;
                    boxes.push((x - left, w));
                    x += w + px(m.s);
                }
            }
            _ => {}
        }
        let total = x - left - px(m.s);
        // One target per change, from the previous target (SC-1..3); the first draw of a row does not slide.
        let first = std::mem::take(&mut row.fresh);
        let target = m.reveal(
            row.scroll / scale,
            total / scale,
            focused
                .and_then(|i| boxes.get(i))
                .map(|&(bx, bw)| (bx / scale, bw / scale)),
        );
        let target = (target * scale).round();
        if target != row.scroll || first {
            if first {
                row.row.SetOffset(point(-target, 0.0))?;
            } else {
                self.motion
                    .slide_x(&row.row.cast()?, -target, timing::SCROLL)?;
            }
            row.scroll = target;
        }
        // Fades where more of the row lies beyond an edge.
        let more = [target > 0.0, total - target > right - left];
        for ((edge, shown), more) in row.edges.iter_mut().zip(more) {
            if *shown != more {
                edge.visual.SetIsVisible(more)?;
                *shown = more;
            }
        }
        if let Some(rings) = &mut row.rings {
            rings.show(
                &self.motion,
                focused
                    .and_then(|i| boxes.get(i))
                    .map(|&(bx, _)| (left + bx, top)),
            )?;
        }
        self.drawn.extend(drawn);
        Ok(())
    }

    /// Takes the shelf off the page.
    pub fn remove(&mut self) -> Result<()> {
        if let Ok(parent) = self.root.Parent() {
            let _ = parent.Children()?.Remove(&self.root);
        }
        Ok(())
    }
}
