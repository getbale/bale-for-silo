//! The grid page's focus and scroll model (ui-pages.md B.2 item 2; behavior-spec PM-Grid, SC-1..3): cards in rows of
//! the rail's slots, under a fixed header. Everything the view draws comes from here, so one focus move has one target
//! and nothing is read back from the screen.
//!
//! Rows rest on two lines (the first two rows' art tops) and scroll by whole pitches: the focused row is always one of
//! the two resting rows. The resting row is a row number, so a new target is computed from the previous target and
//! never from an offset sampled in the middle of a slide (SC-3).

use std::ops::Range;

use crate::input::Action;
use crate::layout::Layout;

/// The grid's lines on the page, in epx (ui-pages.md B.2 item 2, ui-tokens `pages.grid`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridLines {
    /// The header's title line: its top and its bottom, which is the landing's logo-slot bottom.
    pub title_top: f32,
    pub title_bottom: f32,
    /// The first resting row's art top: one L gap under the title line.
    pub first_art: f32,
    /// The second resting row's art top: on the landing row's art top.
    pub second_art: f32,
    /// From one row's art top to the next.
    pub pitch: f32,
    /// Between a row's caption line and the next row's art.
    pub row_gap: f32,
    /// The page title's size and line (12u on 14u).
    pub title_size: f32,
    pub title_line: f32,
}

impl GridLines {
    pub fn new(l: &Layout) -> Self {
        let unit = l.platform.height / 270.0;
        let title_line = l.logo.bottom;
        let line = (14.0 * unit / l.platform.step + 0.001).floor() * l.platform.step;
        let size = (12.0 * unit / l.platform.step + 0.001).floor() * l.platform.step;
        let first_art = title_line + l.gap_l;
        let second_art = l.first_row_line + l.heading_to_art;
        let pitch = second_art - first_art;
        Self {
            title_top: title_line - line,
            title_bottom: title_line,
            first_art,
            second_art,
            pitch,
            row_gap: pitch - (l.poster.height + l.gap_s + l.caption.line),
            title_size: size,
            title_line: line,
        }
    }
}

/// What an input did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    /// An edge, or nothing to do: nothing on screen changes.
    Nothing,
    /// Focus moved to another card.
    Moved,
    /// The focused card was activated.
    Selected,
    /// Up from the first row: the host's top bar may take focus.
    LeaveUp,
    /// Back: the host goes back (BK-1.3, a pushed page).
    Back,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid {
    columns: usize,
    count: usize,
    focus: usize,
    /// The row resting on the first line, once any scroll has ended.
    top: usize,
    /// A footer under the last row takes focus (a failed next page's Retry).
    footer: bool,
    on_footer: bool,
}

impl Grid {
    pub fn new(columns: usize, count: usize) -> Self {
        Self {
            columns: columns.max(1),
            count,
            focus: 0,
            top: 0,
            footer: false,
            on_footer: false,
        }
    }

    pub fn columns(&self) -> usize {
        self.columns
    }

    pub fn count(&self) -> usize {
        self.count
    }

    pub fn focus(&self) -> usize {
        self.focus
    }

    pub fn row(&self) -> usize {
        self.focus / self.columns
    }

    /// The row resting on the first line.
    pub fn top(&self) -> usize {
        self.top
    }

    pub fn rows(&self) -> usize {
        self.count.div_ceil(self.columns)
    }

    /// More cards came (a next page): focus and scroll stay where they are.
    pub fn grow(&mut self, count: usize) {
        self.count = self.count.max(count);
    }

    /// New cards replace the old ones: focus starts on the first, unscrolled.
    pub fn reset(&mut self, count: usize) {
        *self = Self::new(self.columns, count);
    }

    /// Shows or takes away the footer under the last row. Focus on a footer that goes returns to its card.
    pub fn set_footer(&mut self, footer: bool) {
        self.footer = footer;
        if !footer && self.on_footer {
            self.on_footer = false;
            self.rest();
        }
    }

    /// Whether the footer has focus rather than a card.
    pub fn on_footer(&self) -> bool {
        self.on_footer
    }

    /// The page scroll target, in epx: the resting row on the first line.
    pub fn offset(&self, pitch: f32) -> f32 {
        self.top as f32 * pitch
    }

    /// Puts focus on a card, as a return to the page or a screen reader does, with the row on the nearest resting
    /// line. False when there is no such card.
    pub fn focus_card(&mut self, index: usize) -> bool {
        if index >= self.count {
            return false;
        }
        self.on_footer = false;
        self.focus = index;
        self.rest();
        true
    }

    pub fn apply(&mut self, action: Action) -> Move {
        if self.count == 0 {
            return match action {
                Action::Up => Move::LeaveUp,
                Action::Back => Move::Back,
                _ => Move::Nothing,
            };
        }
        if self.on_footer {
            return match action {
                Action::Select => Move::Selected,
                Action::Back => Move::Back,
                Action::Up => {
                    self.on_footer = false;
                    self.rest();
                    Move::Moved
                }
                _ => Move::Nothing,
            };
        }
        let column = self.focus % self.columns;
        let target = match action {
            Action::Select => return Move::Selected,
            Action::Back => return Move::Back,
            Action::Up if self.row() == 0 => return Move::LeaveUp,
            Action::Up => Some(self.focus - self.columns),
            // The footer is below every card of the last row.
            Action::Down if self.footer && self.row() + 1 == self.rows() => {
                self.on_footer = true;
                // The last row on the first line, the footer on the second.
                self.top = self.row();
                return Move::Moved;
            }
            // Nothing directly below stays put: never sideways onto a short last row.
            Action::Down => Some(self.focus + self.columns).filter(|&i| i < self.count),
            Action::Left => (column > 0).then(|| self.focus - 1),
            Action::Right => {
                Some(self.focus + 1).filter(|&i| column + 1 < self.columns && i < self.count)
            }
        };
        match target {
            Some(index) => {
                self.focus = index;
                self.rest();
                Move::Moved
            }
            None => Move::Nothing,
        }
    }

    /// Keeps the focused row on one of the two resting lines, moving the scroll as little as possible from the last
    /// target (as Bale.Core's `CatalogGridLayout.RestingOffset`).
    fn rest(&mut self) {
        let row = self.row();
        let last_row = self.rows().saturating_sub(1);
        let first = row.saturating_sub(1);
        let last = row.min(last_row.saturating_sub(1));
        self.top = self.top.clamp(first, last.max(first));
    }

    /// The rows on screen at rest: the two resting rows and the one starting in the bottom margin under the fade.
    pub fn on_screen_rows(&self) -> Range<usize> {
        self.top..(self.top + 3).min(self.rows())
    }

    /// The rows that hold visuals: those on screen and one more on each side, ready for the next step.
    pub fn realised_rows(&self) -> Range<usize> {
        self.top.saturating_sub(1)..(self.top + 4).min(self.rows())
    }

    /// The cards of `rows`.
    pub fn cards(&self, rows: Range<usize>) -> Range<usize> {
        (rows.start * self.columns).min(self.count)..(rows.end * self.columns).min(self.count)
    }

    /// The last card on screen at rest.
    pub fn last_visible(&self) -> Option<usize> {
        self.cards(self.on_screen_rows()).last()
    }

    /// The cards whose pictures are wanted: those realised, and `prefetch` rows further in each direction.
    pub fn wanted(&self, prefetch: usize) -> Range<usize> {
        let rows = self.realised_rows();
        let rows = rows.start.saturating_sub(prefetch)..(rows.end + prefetch).min(self.rows());
        self.cards(rows)
    }

    /// Whether focus is within `rows` rows of the last loaded row: time to load the next page.
    pub fn near_end(&self, rows: usize) -> bool {
        self.count > 0 && self.rows() - 1 - self.row() <= rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::XBOX;
    use Action::*;

    fn run(grid: &mut Grid, actions: &[Action]) -> Move {
        actions
            .iter()
            .fold(Move::Nothing, |_, &action| grid.apply(action))
    }

    #[test]
    fn lines_match_the_committed_tokens() {
        let lines = GridLines::new(&Layout::new(XBOX));
        assert_eq!((lines.title_top, lines.title_bottom), (110.5, 138.5));
        assert_eq!((lines.first_art, lines.second_art), (162.5, 350.5));
        assert_eq!((lines.pitch, lines.row_gap), (188.0, 25.5));
        assert_eq!((lines.title_size, lines.title_line), (24.0, 28.0));
    }

    #[test]
    fn left_and_right_stop_at_the_row_ends() {
        let mut grid = Grid::new(8, 20);
        assert_eq!(grid.apply(Left), Move::Nothing);
        assert_eq!(run(&mut grid, &[Right; 7]), Move::Moved);
        assert_eq!(grid.focus(), 7);
        assert_eq!(grid.apply(Right), Move::Nothing);
        assert_eq!(grid.focus(), 7);
        run(&mut grid, &[Down, Left]);
        assert_eq!(grid.focus(), 14);
        // The short last row ends at its last card.
        let mut grid = Grid::new(8, 19);
        grid.focus_card(16);
        assert_eq!(run(&mut grid, &[Right, Right, Right]), Move::Nothing);
        assert_eq!(grid.focus(), 18);
    }

    #[test]
    fn up_and_down_never_move_sideways() {
        let mut grid = Grid::new(8, 19);
        grid.focus_card(13);
        let before = grid;
        // Nothing directly below column 5 of the second row.
        assert_eq!(grid.apply(Down), Move::Nothing);
        assert_eq!(grid, before);
        grid.focus_card(18);
        assert_eq!(grid.apply(Down), Move::Nothing);
        assert_eq!(grid.apply(Up), Move::Moved);
        assert_eq!(grid.focus(), 10);
    }

    #[test]
    fn up_from_the_first_row_leaves_and_back_goes_back() {
        let mut grid = Grid::new(8, 20);
        grid.apply(Right);
        assert_eq!(grid.apply(Up), Move::LeaveUp);
        assert_eq!(grid.focus(), 1);
        assert_eq!(grid.apply(Back), Move::Back);
        assert_eq!(grid.apply(Select), Move::Selected);
        let mut empty = Grid::new(8, 0);
        assert_eq!(empty.apply(Up), Move::LeaveUp);
        assert_eq!(empty.apply(Back), Move::Back);
        for action in [Down, Left, Right, Select] {
            assert_eq!(empty.apply(action), Move::Nothing);
        }
    }

    #[test]
    fn rows_rest_on_two_lines_and_scroll_by_whole_pitches() {
        let mut grid = Grid::new(8, 80);
        // The second row is on the second line: no scroll.
        grid.apply(Down);
        assert_eq!((grid.row(), grid.top(), grid.offset(188.0)), (1, 0, 0.0));
        // The third row scrolls one pitch and rests on the second line.
        grid.apply(Down);
        assert_eq!((grid.row(), grid.top()), (2, 1));
        grid.apply(Down);
        assert_eq!((grid.top(), grid.offset(188.0)), (2, 376.0));
        // Going back up first walks to the first line without scrolling, then scrolls.
        grid.apply(Up);
        assert_eq!((grid.row(), grid.top()), (2, 2));
        grid.apply(Up);
        assert_eq!((grid.row(), grid.top()), (1, 1));
        // Sideways moves never scroll.
        let before = grid.top();
        run(&mut grid, &[Right, Right, Left]);
        assert_eq!(grid.top(), before);
    }

    #[test]
    fn the_last_row_rests_on_the_second_line() {
        let mut grid = Grid::new(8, 40);
        run(&mut grid, &[Down; 10]);
        assert_eq!((grid.row(), grid.top()), (4, 3));
        // One row only: nothing scrolls.
        let mut grid = Grid::new(8, 5);
        assert_eq!(run(&mut grid, &[Down, Down]), Move::Nothing);
        assert_eq!(grid.top(), 0);
    }

    #[test]
    fn a_target_follows_the_previous_target() {
        let mut grid = Grid::new(8, 80);
        // Three quick Downs: each target is one pitch past the last one, whatever the slide shows meanwhile.
        let tops: Vec<_> = (0..4)
            .map(|_| {
                grid.apply(Down);
                grid.top()
            })
            .collect();
        assert_eq!(tops, [0, 1, 2, 3]);
    }

    #[test]
    fn a_return_rests_the_card_on_the_nearest_line() {
        let mut grid = Grid::new(8, 80);
        assert!(grid.focus_card(45));
        assert_eq!((grid.row(), grid.top()), (5, 4));
        assert!(grid.focus_card(3));
        assert_eq!(grid.top(), 0);
        assert!(!grid.focus_card(80));
    }

    #[test]
    fn windows_follow_the_resting_rows() {
        let mut grid = Grid::new(8, 80);
        assert_eq!(grid.on_screen_rows(), 0..3);
        assert_eq!(grid.realised_rows(), 0..4);
        assert_eq!(grid.last_visible(), Some(23));
        assert_eq!(grid.wanted(1), 0..40);
        grid.focus_card(40);
        assert_eq!((grid.top(), grid.realised_rows()), (4, 3..8));
        assert_eq!(grid.wanted(1), 16..72);
        let grid = Grid::new(8, 10);
        assert_eq!((grid.realised_rows(), grid.wanted(2)), (0..2, 0..10));
        assert_eq!(Grid::new(8, 0).last_visible(), None);
    }

    #[test]
    fn paging_triggers_near_the_last_row() {
        let mut grid = Grid::new(8, 48);
        assert!(!grid.near_end(4));
        grid.apply(Down);
        assert!(grid.near_end(4));
        assert!(!Grid::new(8, 0).near_end(4));
    }

    #[test]
    fn down_from_the_last_row_reaches_a_footer_and_up_returns() {
        let mut grid = Grid::new(8, 20);
        grid.set_footer(true);
        grid.focus_card(13);
        // Nothing below the second row's sixth card, and it is not the last row: no footer either.
        assert_eq!(grid.apply(Down), Move::Nothing);
        run(&mut grid, &[Left; 4]);
        assert_eq!(grid.apply(Down), Move::Moved);
        assert_eq!((grid.focus(), grid.row()), (17, 2));
        assert_eq!(grid.apply(Down), Move::Moved);
        assert!(grid.on_footer());
        assert_eq!(grid.top(), 2);
        for action in [Left, Right, Down] {
            assert_eq!(grid.apply(action), Move::Nothing);
        }
        assert_eq!(grid.apply(Select), Move::Selected);
        assert_eq!(grid.apply(Up), Move::Moved);
        assert_eq!((grid.on_footer(), grid.focus(), grid.top()), (false, 17, 1));
        grid.apply(Down);
        grid.set_footer(false);
        assert_eq!((grid.on_footer(), grid.top()), (false, 1));
    }

    #[test]
    fn more_cards_keep_focus_and_new_ones_reset_it() {
        let mut grid = Grid::new(8, 24);
        run(&mut grid, &[Down, Down, Right]);
        let (focus, top) = (grid.focus(), grid.top());
        grid.grow(48);
        assert_eq!((grid.focus(), grid.top(), grid.count()), (focus, top, 48));
        grid.reset(3);
        assert_eq!((grid.focus(), grid.top(), grid.count()), (0, 0, 3));
    }
}
