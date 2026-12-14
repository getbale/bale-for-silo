//! The Requests page's focus model (RequestsPage; TvRequestsPage.kt): rows of poster rails, each remembering its own
//! focused card. Up and Down move between rows and enter a row at the card it last focused; Up from the first row
//! leaves (the profile avatar). Left and Right walk the row's rail (crate::rail). On the error state only Retry takes
//! focus; while loading or on the empty page nothing on the page does, and Up still leaves. Select on a card belongs
//! to the host: a short press opens it and a held one (or Menu) opens the action dialog, so the model only reports it.

use crate::input::Action;
use crate::rail::Rail;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Nothing,
    Moved,
    /// Select on a card: the host times the press.
    Select,
    Retry,
    LeaveUp,
    Back,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Body {
    /// Loading or empty: nothing to focus.
    #[default]
    Nothing,
    Retry,
    Rows,
}

#[derive(Clone, Debug, Default)]
pub struct Requests {
    body: Body,
    rows: Vec<Rail>,
    row: usize,
}

impl Requests {
    /// The rows' card counts; each rail shows `slots` cards at rest.
    pub fn new(body: Body, counts: &[usize], slots: usize) -> Self {
        Self {
            body,
            rows: counts.iter().map(|&n| Rail::new(slots, n)).collect(),
            row: 0,
        }
    }

    /// The same rows again (a refresh): each keeps its focus and scroll where it still fits.
    pub fn keep(&mut self, old: &Requests, keys: (&[String], &[String])) {
        let (new_keys, old_keys) = keys;
        for (k, key) in new_keys.iter().enumerate() {
            if let Some(o) = old_keys.iter().position(|x| x == key)
                && let (Some(rail), Some(was)) = (self.rows.get_mut(k), old.rows.get(o))
            {
                let focus = was.focus().min(rail.count().saturating_sub(1));
                let slot = was.focus().saturating_sub(was.first());
                rail.place(focus, slot);
            }
        }
        if let Some(key) = old_keys.get(old.row)
            && let Some(k) = new_keys.iter().position(|x| x == key)
        {
            self.row = k;
        }
    }

    pub fn body(&self) -> Body {
        self.body
    }

    /// Keep one rail past each edge so the next vertical scroll has art ready.
    pub fn realised_rows(&self, height: f32, top: impl Fn(usize) -> f32) -> std::ops::Range<usize> {
        if self.body != Body::Rows || self.rows.is_empty() {
            return 0..0;
        }
        let bottom = top(self.row) + height;
        let mut end = self.row + 1;
        while end < self.rows.len() && top(end) < bottom {
            end += 1;
        }
        self.row.saturating_sub(1)..(end + 1).min(self.rows.len())
    }

    pub fn row(&self) -> usize {
        self.row
    }

    pub fn rail(&self, row: usize) -> Option<&Rail> {
        self.rows.get(row)
    }

    /// The focused row and card, when focus is on a card.
    pub fn focused(&self) -> Option<(usize, usize)> {
        (self.body == Body::Rows)
            .then(|| self.rows.get(self.row))
            .flatten()
            .filter(|rail| rail.count() > 0)
            .map(|rail| (self.row, rail.focus()))
    }

    /// Focus on `card` of `row` (as far as they exist); the rail scrolls only as far as needed to show it.
    pub fn focus(&mut self, row: usize, card: usize) -> bool {
        let Some(rail) = self.rows.get_mut(row) else {
            return false;
        };
        if rail.count() == 0 {
            return false;
        }
        self.row = row;
        let card = card.min(rail.count() - 1);
        let slot = card.saturating_sub(rail.first());
        rail.place(card, slot.min(rail.slots() - 1));
        true
    }

    /// The first row at its first card (entered from the menu).
    pub fn reset(&mut self) {
        self.rows.iter_mut().for_each(Rail::reset);
        self.row = 0;
    }

    pub fn apply(&mut self, action: Action) -> Move {
        if action == Action::Back {
            return Move::Back;
        }
        match self.body {
            Body::Nothing => match action {
                Action::Up => Move::LeaveUp,
                _ => Move::Nothing,
            },
            Body::Retry => match action {
                Action::Up => Move::LeaveUp,
                Action::Select => Move::Retry,
                _ => Move::Nothing,
            },
            Body::Rows => match action {
                Action::Up if self.row == 0 => Move::LeaveUp,
                Action::Up => self.go(self.row - 1),
                Action::Down if self.row + 1 < self.rows.len() => self.go(self.row + 1),
                Action::Left | Action::Right => {
                    let step = if action == Action::Left { -1 } else { 1 };
                    if self
                        .rows
                        .get_mut(self.row)
                        .is_some_and(|rail| rail.step(step))
                    {
                        Move::Moved
                    } else {
                        Move::Nothing
                    }
                }
                Action::Select if self.focused().is_some() => Move::Select,
                _ => Move::Nothing,
            },
        }
    }

    fn go(&mut self, row: usize) -> Move {
        self.row = row;
        Move::Moved
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_lists_keep_only_the_viewport_and_neighbours() {
        let mut page = Requests::new(Body::Rows, &[500; 1000], 8);
        let top = |r| r as f32 * 100.0;
        assert_eq!(page.realised_rows(200.0, top), 0..3);
        assert!(page.focus(600, 250));
        assert_eq!(page.realised_rows(201.0, top), 599..604);
        let cards = page.rail(600).unwrap().realised();
        assert!(cards.contains(&250) && cards.len() <= 12);
        assert!(page.focus(999, 499));
        assert_eq!(page.realised_rows(200.0, top), 998..1000);
        assert!(Requests::default().realised_rows(200.0, top).is_empty());
    }

    #[test]
    fn rows_remember_their_card() {
        let mut model = Requests::new(Body::Rows, &[5, 3], 8);
        assert_eq!(model.apply(Action::Right), Move::Moved);
        assert_eq!(model.apply(Action::Right), Move::Moved);
        assert_eq!(model.apply(Action::Down), Move::Moved);
        assert_eq!(model.focused(), Some((1, 0)));
        assert_eq!(model.apply(Action::Down), Move::Nothing);
        assert_eq!(model.apply(Action::Up), Move::Moved);
        assert_eq!(model.focused(), Some((0, 2)));
        assert_eq!(model.apply(Action::Up), Move::LeaveUp);
        assert_eq!(model.apply(Action::Select), Move::Select);
        assert_eq!(model.apply(Action::Back), Move::Back);
    }

    #[test]
    fn states_without_cards() {
        let mut model = Requests::new(Body::Nothing, &[], 8);
        assert_eq!(model.apply(Action::Down), Move::Nothing);
        assert_eq!(model.apply(Action::Up), Move::LeaveUp);
        assert_eq!(model.focused(), None);
        let mut model = Requests::new(Body::Retry, &[], 8);
        assert_eq!(model.apply(Action::Select), Move::Retry);
        assert_eq!(model.apply(Action::Up), Move::LeaveUp);
    }

    #[test]
    fn refresh_keeps_focus_by_row_key() {
        let mut old = Requests::new(Body::Rows, &[4, 12], 8);
        old.focus(1, 10);
        let keys_old = vec!["a".to_owned(), "b".to_owned()];
        let keys_new = vec!["b".to_owned()];
        let mut new = Requests::new(Body::Rows, &[11], 8);
        new.keep(&old, (&keys_new, &keys_old));
        assert_eq!(new.focused(), Some((0, 10)));
        assert_eq!(new.rail(0).map(Rail::first), Some(3));
    }

    #[test]
    fn focus_clamps() {
        let mut model = Requests::new(Body::Rows, &[3, 0], 8);
        assert!(model.focus(0, 9));
        assert_eq!(model.focused(), Some((0, 2)));
        assert!(!model.focus(1, 0));
        assert!(!model.focus(4, 0));
    }
}
