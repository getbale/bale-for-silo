//! The landing pages' focus model (ui-pages.md B.1; Home, a library's Recommended, For You): a stack of rails under
//! the host's top bar, each remembering its own card and scroll position (FR-*), or one button in the page's empty or
//! error state. Up from the first row and Back belong to the host (TB-2, BK-1): the model says so and changes nothing.

use std::ops::Range;

use crate::input::Action;
use crate::rail::Rail;

/// What can take focus on the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Body {
    /// The rows.
    Rows,
    /// The empty or error state's one button (Refresh, Retry).
    Button,
    /// Nothing: the skeleton, or an empty state without a button.
    Nothing,
}

/// What an input did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    /// An edge, or nothing to do: nothing on screen changes.
    Nothing,
    /// Focus moved.
    Moved,
    /// The focused card or button was activated.
    Selected,
    /// Up from the top of the page: the host's top bar takes focus.
    LeaveUp,
    /// Back: the host's (its Back chain, BK-1).
    Back,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Landing {
    rails: Vec<Rail>,
    /// Each row's height and the gap after it: how far it travels when it swaps out.
    steps: Vec<f32>,
    row: usize,
    body: Body,
}

impl Default for Landing {
    fn default() -> Self {
        Self::new(&[])
    }
}

impl Landing {
    /// `rows`: each row's visible slots, card count and height (the gap to the next row included).
    pub fn new(rows: &[(usize, usize, f32)]) -> Self {
        let mut landing = Self {
            rails: Vec::new(),
            steps: Vec::new(),
            row: 0,
            body: Body::Nothing,
        };
        landing.set_rows(rows);
        landing
    }

    /// New rows: every rail starts on its first card, focus on the first row.
    pub fn set_rows(&mut self, rows: &[(usize, usize, f32)]) {
        self.steps = rows.iter().map(|&(_, _, height)| height).collect();
        self.rails = rows.iter().map(|&(s, n, _)| Rail::new(s, n)).collect();
        self.row = 0;
    }

    /// Restore all scroll positions before exposing a single hero or asking for pictures.
    pub fn restore(
        &mut self,
        positions: impl Iterator<Item = (usize, usize)>,
        focus: Option<(usize, usize)>,
    ) {
        for (rail, (column, slot)) in self.rails.iter_mut().zip(positions) {
            rail.place(column, slot.min(rail.slots() - 1));
        }
        if let Some((row, column)) = focus {
            self.focus_card(row, column);
        }
    }

    pub fn set_body(&mut self, body: Body) {
        self.body = body;
    }

    pub fn body(&self) -> Body {
        self.body
    }

    /// The focused row, or the one focus comes back to.
    pub fn row(&self) -> usize {
        self.row
    }

    pub fn rows(&self) -> usize {
        self.rails.len()
    }

    pub fn rail(&self, row: usize) -> &Rail {
        &self.rails[row]
    }

    /// The card under focus while the rows have it: (row, column).
    pub fn card(&self) -> Option<(usize, usize)> {
        self.hero().filter(|_| self.body == Body::Rows)
    }

    /// The card the hero describes: the focused one, or the one focus comes back to.
    pub fn hero(&self) -> Option<(usize, usize)> {
        self.rails
            .get(self.row)
            .filter(|rail| rail.count() > 0)
            .map(|rail| (self.row, rail.focus()))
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

    /// The rows that hold visuals: the one above (a scroll passes it), the focused one and the two below (one peeks
    /// at the bottom of the screen, the next is ready for the following step).
    pub fn realised_rows(&self) -> Range<usize> {
        self.row.saturating_sub(1)..(self.row + 3).min(self.rails.len())
    }

    /// Puts focus on a card without a slide, as a return to the page does. False when there is no such card.
    pub fn focus_card(&mut self, row: usize, column: usize) -> bool {
        let Some(rail) = self.rails.get_mut(row) else {
            return false;
        };
        if column >= rail.count() {
            return false;
        }
        while rail.focus() != column {
            rail.step(if rail.focus() < column { 1 } else { -1 });
        }
        self.row = row;
        true
    }

    pub fn apply(&mut self, action: Action) -> Move {
        match (self.body, action) {
            (_, Action::Back) => Move::Back,
            (Body::Rows, _) if self.rails.is_empty() => match action {
                Action::Up => Move::LeaveUp,
                _ => Move::Nothing,
            },
            (Body::Rows, Action::Select) => Move::Selected,
            (Body::Rows, Action::Left) => moved(self.rails[self.row].step(-1)),
            (Body::Rows, Action::Right) => moved(self.rails[self.row].step(1)),
            (Body::Rows, Action::Up) if self.row == 0 => Move::LeaveUp,
            (Body::Rows, Action::Up) => {
                self.row -= 1;
                Move::Moved
            }
            (Body::Rows, Action::Down) => {
                let next = self.row + 1;
                moved(
                    next < self.rails.len() && {
                        self.row = next;
                        true
                    },
                )
            }
            (Body::Button, Action::Select) => Move::Selected,
            (Body::Button | Body::Nothing, Action::Up) => Move::LeaveUp,
            _ => Move::Nothing,
        }
    }
}

fn moved(yes: bool) -> Move {
    if yes { Move::Moved } else { Move::Nothing }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Action::*;

    fn landing() -> Landing {
        let mut landing = Landing::new(&[(8, 20, 189.0), (4, 3, 214.5), (8, 12, 189.0)]);
        landing.set_body(Body::Rows);
        landing
    }

    #[test]
    fn each_row_remembers_its_card() {
        let mut page = landing();
        (0..5).for_each(|_| assert_eq!(page.apply(Right), Move::Moved));
        assert_eq!(page.apply(Down), Move::Moved);
        assert_eq!(page.card(), Some((1, 0)));
        page.apply(Right);
        assert_eq!(page.apply(Up), Move::Moved);
        assert_eq!(page.card(), Some((0, 5)));
        assert_eq!(page.apply(Down), Move::Moved);
        assert_eq!(page.card(), Some((1, 1)));
    }

    #[test]
    fn up_from_the_first_row_and_back_are_the_hosts() {
        let mut page = landing();
        page.apply(Right);
        let before = page.clone();
        assert_eq!(page.apply(Up), Move::LeaveUp);
        assert_eq!(page.apply(Back), Move::Back);
        assert_eq!(page, before);
        page.apply(Down);
        assert_eq!(page.apply(Back), Move::Back);
        assert_eq!(page.card(), Some((1, 0)));
    }

    #[test]
    fn edges_stay_put() {
        let mut page = landing();
        assert_eq!(page.apply(Left), Move::Nothing);
        page.apply(Down);
        page.apply(Down);
        assert_eq!(page.apply(Down), Move::Nothing);
        assert_eq!(page.row(), 2);
        (0..11).for_each(|_| assert_eq!(page.apply(Right), Move::Moved));
        assert_eq!(page.apply(Right), Move::Nothing);
    }

    #[test]
    fn the_realised_rows_follow_focus() {
        let mut page = landing();
        page.apply(Down);
        page.apply(Down);
        assert_eq!(page.realised_rows(), 1..3);
    }

    #[test]
    fn rails_swap_in_place_on_the_first_row_line() {
        let mut page = landing();
        let rests = |page: &Landing| (0..3).map(|r| page.rest(r)).collect::<Vec<_>>();
        assert_eq!((rests(&page)[0].y, rests(&page)[0].opacity), (0.0, 1.0));
        assert_eq!(rests(&page)[1].opacity, 0.0);
        page.apply(Down);
        let now = rests(&page);
        assert_eq!((now[1].y, now[1].opacity), (0.0, 1.0));
        assert!(now[0].y < 0.0 && now[0].opacity == 0.0);
        assert!(now[2].y > 0.0 && now[2].opacity == 0.0);
        // Fast repeats: the rests depend on the focused row alone.
        page.apply(Down);
        page.apply(Up);
        assert_eq!(rests(&page), now);
    }

    #[test]
    fn a_return_puts_focus_on_its_card() {
        let mut page = landing();
        assert!(page.focus_card(2, 9));
        assert_eq!(page.card(), Some((2, 9)));
        assert_eq!(page.rail(2).first(), 2);
        assert!(!page.focus_card(1, 3));
        assert!(!page.focus_card(5, 0));
        assert_eq!(page.card(), Some((2, 9)));
    }

    #[test]
    fn the_state_button_takes_select_and_leaves_up() {
        let mut page = Landing::new(&[]);
        page.set_body(Body::Button);
        assert_eq!(page.card(), None);
        assert_eq!(page.apply(Select), Move::Selected);
        assert_eq!(page.apply(Up), Move::LeaveUp);
        assert_eq!(page.apply(Down), Move::Nothing);
        page.set_body(Body::Nothing);
        assert_eq!(page.apply(Select), Move::Nothing);
        assert_eq!(page.apply(Up), Move::LeaveUp);
    }

    #[test]
    fn restore_places_every_rail_without_visiting_its_hero() {
        let mut page = Landing::new(&[(4, 12, 100.0); 3]);
        page.restore([(8, 1), (6, 2), (3, 3)].into_iter(), Some((1, 6)));
        assert_eq!(page.hero(), Some((1, 6)));
        assert_eq!(page.rail(0).first(), 7);
        assert_eq!(page.rail(1).first(), 4);
        assert_eq!(page.rail(2).first(), 0);
        page.restore([(0, 0); 3].into_iter(), Some((1, 99)));
        assert_eq!(page.hero(), Some((1, 0)));
    }

    #[test]
    fn new_rows_start_at_the_top() {
        let mut page = landing();
        page.focus_card(2, 4);
        page.set_rows(&[(8, 2, 189.0)]);
        assert_eq!(page.card(), Some((0, 0)));
        assert_eq!(page.hero(), Some((0, 0)));
    }
}
