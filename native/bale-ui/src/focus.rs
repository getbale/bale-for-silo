//! The Home page's focus model (behavior-spec PM-Home, FR-*, TB-2, TB-3, BK-1): a top bar over a stack of rails, each
//! remembering its own card and scroll position. Everything a view draws comes from here, so one focus move has one
//! target and nothing is read back from the screen.

use std::ops::Range;

use crate::input::Action;
use crate::rail::Rail;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    /// The top bar.
    Bar,
    /// The rows, on the page's current row.
    Rows,
}

/// What an input did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// An edge, or nothing to do: nothing on screen changes.
    Nothing,
    /// Focus moved.
    Moved,
    /// The focused thing was activated.
    Selected,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    rails: Vec<Rail>,
    /// Each row's heading line, as a page offset: the offset that puts the row on the first-row line.
    tops: Vec<f32>,
    /// Each row's height and the gap after it: how far it travels when it swaps out.
    steps: Vec<f32>,
    row: usize,
    zone: Zone,
    tab: usize,
    tabs: usize,
    selected_tab: usize,
}

impl Page {
    /// `rows`: each row's visible slots, card count and height (the gap to the next row included).
    pub fn new(rows: &[(usize, usize, f32)], tabs: usize, selected_tab: usize) -> Self {
        let tops = rows
            .iter()
            .scan(0.0, |top, &(_, _, height)| {
                let at = *top;
                *top += height;
                Some(at)
            })
            .collect();
        Self {
            rails: rows.iter().map(|&(s, n, _)| Rail::new(s, n)).collect(),
            tops,
            steps: rows.iter().map(|&(_, _, height)| height).collect(),
            row: 0,
            zone: Zone::Rows,
            tab: selected_tab,
            tabs,
            selected_tab,
        }
    }

    pub fn zone(&self) -> Zone {
        self.zone
    }

    /// The focused row, or the one focus returns to from the bar.
    pub fn row(&self) -> usize {
        self.row
    }

    pub fn rows(&self) -> usize {
        self.rails.len()
    }

    pub fn rail(&self, row: usize) -> &Rail {
        &self.rails[row]
    }

    /// The focused tab while the bar has focus.
    pub fn tab(&self) -> usize {
        self.tab
    }

    pub fn selected_tab(&self) -> usize {
        self.selected_tab
    }

    /// The card under focus: (row, column).
    pub fn card(&self) -> Option<(usize, usize)> {
        (self.zone == Zone::Rows).then(|| (self.row, self.rails[self.row].focus()))
    }

    /// The card the hero describes: the focused one, or the one focus returns to from the bar.
    pub fn hero(&self) -> (usize, usize) {
        (self.row, self.rails[self.row].focus())
    }

    /// Row `row`'s rest from the first-row line and its opacity: the rails swap in place around the focused one
    /// (B.1, [`crate::stack`]).
    pub fn rest(&self, row: usize) -> crate::stack::Rest {
        crate::stack::rest(
            row,
            self.row,
            self.steps.get(row).copied().unwrap_or(0.0),
            None,
        )
    }

    /// Row `row`'s heading line, in page coordinates.
    pub fn top(&self, row: usize) -> f32 {
        self.tops[row]
    }

    /// The page's scroll target: the current row on the first-row line (FR-8).
    pub fn offset(&self) -> f32 {
        self.tops[self.row]
    }

    /// The rows that hold visuals: the one above (a scroll passes it), the focused one and the two below (one peeks
    /// at the bottom of the screen, the next is ready for the following step).
    pub fn realised_rows(&self) -> Range<usize> {
        self.row.saturating_sub(1)..(self.row + 3).min(self.rails.len())
    }

    /// Puts focus on a card, as a screen reader does. False when there is no such card.
    pub fn focus_card(&mut self, row: usize, column: usize) -> bool {
        let Some(rail) = self.rails.get_mut(row) else {
            return false;
        };
        while rail.focus() != column {
            if !rail.step(if rail.focus() < column { 1 } else { -1 }) {
                return false;
            }
        }
        self.row = row;
        self.zone = Zone::Rows;
        true
    }

    /// Puts focus on a tab of the bar.
    pub fn focus_tab(&mut self, tab: usize) -> bool {
        if tab >= self.tabs {
            return false;
        }
        self.tab = tab;
        self.zone = Zone::Bar;
        true
    }

    pub fn apply(&mut self, action: Action) -> Outcome {
        if self.rails.is_empty() {
            return Outcome::Nothing;
        }
        let moved = match (self.zone, action) {
            (_, Action::Select) => return Outcome::Selected,
            (Zone::Rows, Action::Left) => self.rails[self.row].step(-1),
            (Zone::Rows, Action::Right) => self.rails[self.row].step(1),
            (Zone::Rows, Action::Up) if self.row == 0 => {
                // TB-2: always the selected tab, never the one above the card.
                self.tab = self.selected_tab;
                self.zone = Zone::Bar;
                self.tabs > 0
            }
            (Zone::Rows, Action::Up) => {
                self.row -= 1;
                true
            }
            (Zone::Rows, Action::Down) if self.row + 1 < self.rails.len() => {
                self.row += 1;
                true
            }
            (Zone::Rows, Action::Back) => {
                let before = (self.row, self.rails[0]);
                self.row = 0;
                self.rails[0].reset();
                before != (0, self.rails[0])
            }
            (Zone::Bar, Action::Left) if self.tab > 0 => {
                self.tab -= 1;
                true
            }
            (Zone::Bar, Action::Right) if self.tab + 1 < self.tabs => {
                self.tab += 1;
                true
            }
            (Zone::Bar, Action::Down | Action::Back) => {
                self.zone = Zone::Rows;
                true
            }
            _ => false,
        };
        if moved {
            Outcome::Moved
        } else {
            Outcome::Nothing
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Action::*;

    fn page() -> Page {
        Page::new(
            &[(4, 20, 189.0), (8, 20, 214.5), (8, 20, 214.5)],
            6,
            1, // Home
        )
    }

    fn run(page: &mut Page, actions: &[Action]) -> Outcome {
        actions
            .iter()
            .fold(Outcome::Nothing, |_, &action| page.apply(action))
    }

    #[test]
    fn starts_on_the_first_card() {
        let page = page();
        assert_eq!(page.card(), Some((0, 0)));
        assert_eq!(page.offset(), 0.0);
        assert_eq!(page.realised_rows(), 0..3);
    }

    #[test]
    fn rows_remember_their_column_and_scroll() {
        let mut page = page();
        run(&mut page, &[Right, Right, Right, Right, Right]);
        assert_eq!(page.rail(0).first(), 2);
        run(&mut page, &[Down, Right]);
        assert_eq!(page.card(), Some((1, 1)));
        run(&mut page, &[Up]);
        assert_eq!(page.card(), Some((0, 5)));
        assert_eq!(page.rail(0).first(), 2);
        run(&mut page, &[Down]);
        assert_eq!(page.card(), Some((1, 1)));
    }

    #[test]
    fn vertical_moves_never_move_sideways() {
        let mut page = page();
        run(&mut page, &[Right, Right, Down, Down]);
        let before = page.clone();
        assert_eq!(page.apply(Down), Outcome::Nothing);
        assert_eq!(page, before);
        assert_eq!(page.offset(), 403.5);
    }

    #[test]
    fn horizontal_stops_at_the_ends() {
        let mut page = page();
        assert_eq!(page.apply(Left), Outcome::Nothing);
        assert_eq!(run(&mut page, &[Right; 25]), Outcome::Nothing);
        assert_eq!(page.card(), Some((0, 19)));
        assert_eq!(page.rail(0).first(), 16);
    }

    #[test]
    fn the_bar_is_entered_on_the_selected_tab_and_returns_to_the_card() {
        let mut page = page();
        run(&mut page, &[Right, Right, Up]);
        assert_eq!((page.zone(), page.tab(), page.card()), (Zone::Bar, 1, None));
        assert_eq!(page.hero(), (0, 2));
        assert_eq!(page.apply(Up), Outcome::Nothing);
        run(&mut page, &[Right; 9]);
        assert_eq!(page.tab(), 5);
        assert_eq!(page.apply(Right), Outcome::Nothing);
        run(&mut page, &[Down, Up]);
        assert_eq!(page.tab(), 1);
        run(&mut page, &[Back]);
        assert_eq!(page.card(), Some((0, 2)));
    }

    #[test]
    fn back_goes_to_the_first_card_of_the_top_row() {
        let mut page = page();
        run(
            &mut page,
            &[Right, Right, Right, Right, Down, Right, Down, Back],
        );
        assert_eq!(page.card(), Some((0, 0)));
        assert_eq!((page.offset(), page.rail(0).first()), (0.0, 0));
        assert_eq!(page.rail(1).focus(), 1);
        assert_eq!(page.apply(Back), Outcome::Nothing);
    }

    #[test]
    fn realised_rows_follow_focus() {
        let mut page = page();
        run(&mut page, &[Down, Down]);
        assert_eq!(page.realised_rows(), 1..3);
    }

    #[test]
    fn an_empty_page_takes_no_input() {
        let mut page = Page::new(&[], 6, 1);
        for action in [Up, Down, Left, Right, Select, Back] {
            assert_eq!(page.apply(action), Outcome::Nothing);
        }
    }

    #[test]
    fn a_screen_reader_puts_focus_anywhere() {
        let mut page = Page::new(&[(4, 20, 100.0), (8, 3, 100.0)], 5, 1);
        assert!(page.focus_card(1, 2));
        assert_eq!(page.card(), Some((1, 2)));
        assert!(page.focus_tab(4));
        assert_eq!((page.card(), page.tab()), (None, 4));
        assert!(page.focus_card(0, 10) && page.focus_card(0, 0));
        assert_eq!((page.card(), page.rail(0).first()), (Some((0, 0)), 0));
        assert!(!page.focus_card(2, 0) && !page.focus_card(1, 3) && !page.focus_tab(5));
    }
}
