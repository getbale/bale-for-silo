//! The player's Options shelf (ui-components.md §B.3 item 5, decision 33): the model the host sends and the shelf's
//! geometry. The host keeps focus, keys, actions and data; this only says where things go. Bottom-up from the timeline:
//! the open tab's content ends one M above it, and the tab line sits one tab height above the content.
//!
//! Sizes come from the layout tokens: M (`gap_m`), the tab height (14u), the caption and body text, 12u Stats rows and
//! 56u chapter thumbnails at 16:9.

use crate::layout::Layout;

/// What the host sends while the shelf is open.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shelf {
    /// The glyph of the transport button that opened the shelf.
    pub opener: String,
    /// The visible tabs' names as shown (capitals).
    pub tabs: Vec<String>,
    /// The open tab.
    pub tab: usize,
    /// Focus on the tab line; else in the content, on `item`.
    pub on_tab: bool,
    /// The focused item in the content (a pill, a thumbnail; 0 for the Stats grid).
    pub item: Option<usize>,
    pub content: Content,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Content {
    #[default]
    Empty,
    Info(Info),
    Stats(Stats),
    Pills(Pills),
    Chapters(Vec<Tile>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Info {
    pub eyebrow: String,
    pub title: String,
    pub facts: String,
    pub ends: String,
}

/// One page of the Stats readout: up to nine label/value pairs, row by row.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stats {
    pub rows: Vec<(String, String)>,
    pub page: usize,
    pub pages: usize,
    /// "‹ n / N ›".
    pub label: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pills {
    pub items: Vec<Pill>,
    /// A one-line caption beside the row (Video's auto-play pill).
    pub hint: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pill {
    pub label: String,
    pub selected: bool,
    pub enabled: bool,
}

/// A chapter thumbnail: its caption ("03 · 2:31") and its picture's key (empty: a plain tile).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tile {
    pub caption: String,
    pub key: String,
}

/// Stats cells a page.
pub const STATS_PAGE: usize = 9;
const STATS_COLUMNS: usize = 3;

/// The shelf's sizes in epx, from the layout tokens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub m: f32,
    pub s: f32,
    pub l: f32,
    pub tab_height: f32,
    pub stats_row: f32,
    pub tile_width: f32,
    pub tile_height: f32,
    pub tile_radius: f32,
    pub caption_size: f32,
    pub caption_line: f32,
    pub body_size: f32,
    pub body_line: f32,
    pub underline: f32,
    pub dot: f32,
    /// The focus ring's reach outside a card (a thumbnail's ring).
    pub reach: f32,
    pub left: f32,
    pub right: f32,
}

/// `n` units, snapped to the platform's step as the tokens are.
pub fn units(layout: &Layout, n: f32) -> f32 {
    let unit = layout.platform.height / 270.0;
    (n * unit / layout.platform.step + 0.001).floor() * layout.platform.step
}

impl Metrics {
    pub fn new(layout: &Layout) -> Self {
        let tile_width = units(layout, 56.0);
        Self {
            m: layout.gap_m,
            s: layout.gap_s,
            l: layout.gap_l,
            tab_height: units(layout, 14.0),
            stats_row: units(layout, 12.0),
            tile_width,
            tile_height: (tile_width * 9.0 / 16.0 / layout.platform.step).round()
                * layout.platform.step,
            tile_radius: layout.wide.radius,
            caption_size: layout.caption.size,
            caption_line: layout.caption.line,
            body_size: layout.body.size,
            body_line: layout.body.line,
            underline: layout.focus_line,
            dot: layout.focus_reach,
            reach: layout.focus_reach,
            // The player controls' side edges (the timeline's), not the page content edges.
            left: layout.safe_left,
            right: layout.safe_right,
        }
    }

    /// The content's height: Info's title block (`title_block`, the player's eyebrow and title) and its facts and
    /// "Ends at" lines, three Stats rows, a pill row, or a row of thumbnails.
    pub fn content_height(&self, content: &Content, title_block: f32) -> f32 {
        match content {
            Content::Empty => 0.0,
            Content::Info(_) => title_block + self.s + self.body_line + self.caption_line,
            Content::Stats(_) => self.stats_row * (STATS_PAGE / STATS_COLUMNS) as f32,
            Content::Pills(_) => self.tab_height,
            Content::Chapters(_) => self.tile_height,
        }
    }

    /// The tab labels' top and the content's top, bottom-up from the timeline's top `bar_top`: the tab line's
    /// underline ends one M above the content's top, plus the focus ring's reach when the content's items have one
    /// (`ring`: the thumbnails).
    pub fn place(&self, content_height: f32, bar_top: f32, ring: bool) -> (f32, f32) {
        let content_top = bar_top - self.m - content_height;
        let underline_bottom = content_top - self.m - if ring { self.reach } else { 0.0 };
        (
            underline_bottom - self.underline - self.caption_line,
            content_top,
        )
    }

    /// Stats cell `index` (row by row): its left, top (from the content's top) and width.
    pub fn stats_cell(&self, index: usize) -> [f32; 3] {
        let width =
            (self.right - self.left - self.m * (STATS_COLUMNS - 1) as f32) / STATS_COLUMNS as f32;
        let (row, column) = (index / STATS_COLUMNS, index % STATS_COLUMNS);
        [
            self.left + column as f32 * (width + self.m),
            row as f32 * self.stats_row,
            width,
        ]
    }

    /// The row's scroll that keeps `item` (its left and width from the row's start) whole inside the content edges,
    /// moved from the previous target `scroll` only as far as needed (the season tabs' rule).
    pub fn reveal(&self, scroll: f32, total: f32, item: Option<(f32, f32)>) -> f32 {
        crate::avatars::reveal(scroll, self.right - self.left, total, item)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::XBOX;

    #[test]
    fn sizes_come_from_the_tokens() {
        let layout = Layout::new(XBOX);
        let m = Metrics::new(&layout);
        // Xbox: 1u = 2 epx.
        assert_eq!((m.m, m.tab_height, m.stats_row), (16.0, 28.0, 24.0));
        assert_eq!((m.tile_width, m.tile_height), (112.0, 63.0));
        assert_eq!((m.left, m.right), (layout.safe_left, layout.safe_right));
    }

    #[test]
    fn content_ends_one_m_above_the_timeline_and_the_underline_one_m_above_the_content() {
        let m = Metrics::new(&Layout::new(XBOX));
        let stats = Content::Stats(Stats::default());
        let height = m.content_height(&stats, 0.0);
        assert_eq!(height, 72.0);
        let (labels, content) = m.place(height, 456.0, false);
        assert_eq!(content, 456.0 - 16.0 - 72.0);
        // Caption line 16, underline 2 (1u), then M.
        assert_eq!(labels, content - 16.0 - 2.0 - 16.0);
        let pills = Content::Pills(Pills::default());
        assert_eq!(
            m.place(m.content_height(&pills, 0.0), 456.0, false).1,
            456.0 - 16.0 - 28.0
        );
        // Thumbnails have a ring: the line clears its reach (3u) too.
        let tiles = m.content_height(&Content::Chapters(Vec::new()), 0.0);
        let (labels, content) = m.place(tiles, 456.0, true);
        assert_eq!(labels, content - 16.0 - 2.0 - 16.0 - 6.0);
    }

    #[test]
    fn the_shelf_uses_the_player_side_edges() {
        let layout = Layout::new(XBOX);
        let m = Metrics::new(&layout);
        assert_eq!((m.left, m.right), (48.0, layout.platform.width - 48.0));
    }

    #[test]
    fn stats_cells_fill_three_columns_row_by_row() {
        let m = Metrics::new(&Layout::new(XBOX));
        let [x0, y0, w] = m.stats_cell(0);
        let [x2, _, _] = m.stats_cell(2);
        let [x3, y3, _] = m.stats_cell(3);
        assert_eq!((x0, y0), (m.left, 0.0));
        assert_eq!(x3, m.left);
        assert_eq!(y3, m.stats_row);
        assert!((x2 + w - m.right).abs() < 0.01);
    }

    #[test]
    fn the_row_scrolls_only_as_far_as_the_focused_item_needs() {
        let m = Metrics::new(&Layout::new(XBOX));
        let width = m.right - m.left;
        // In view: stays.
        assert_eq!(m.reveal(0.0, 2.0 * width, Some((10.0, 50.0))), 0.0);
        // Past the right edge: just enough to show it whole.
        assert_eq!(m.reveal(0.0, 2.0 * width, Some((width, 50.0))), 50.0);
        // Back before the left edge: to its left.
        assert_eq!(m.reveal(100.0, 2.0 * width, Some((40.0, 50.0))), 40.0);
    }
}
