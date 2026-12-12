//! The modal dialog's focus model (ui-components.md B.4; SkylineModalDialog): one row of buttons under the title and
//! the message. Left/Right move between the buttons and stop at the ends; Up/Down do nothing (the focus stays in the
//! dialog); Select chooses the focused button; Back is the host's (it dismisses on release). The host says which
//! button focus starts on: the safe one on a dialog that destroys something.

use crate::input::Action;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Nothing,
    Moved,
    Choose(usize),
    Back,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Buttons {
    count: usize,
    at: usize,
}

impl Buttons {
    /// `count` buttons, focus on `at` (clamped).
    pub fn set(&mut self, count: usize, at: usize) {
        self.count = count;
        self.at = at.min(count.saturating_sub(1));
    }

    pub fn at(&self) -> usize {
        self.at
    }

    pub fn apply(&mut self, action: Action) -> Move {
        match action {
            Action::Left if self.at > 0 => {
                self.at -= 1;
                Move::Moved
            }
            Action::Right if self.at + 1 < self.count => {
                self.at += 1;
                Move::Moved
            }
            Action::Select if self.count > 0 => Move::Choose(self.at),
            Action::Back => Move::Back,
            _ => Move::Nothing,
        }
    }
}

/// The PIN pad's keys (ProfilePinDialog): 1–9 in three rows, then an empty cell, 0 and Backspace. Focus starts on 5;
/// directions move one key and stop at the edges and at the empty cell, never diagonally; Select chooses the key
/// (0–9 a digit, [`BACKSPACE`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keypad {
    at: (usize, usize),
}

pub const BACKSPACE: usize = 10;

impl Default for Keypad {
    fn default() -> Self {
        Self { at: (1, 1) }
    }
}

impl Keypad {
    /// The key in row `row`, column `column`; none for the empty cell or outside.
    pub fn key(row: usize, column: usize) -> Option<usize> {
        match (row, column) {
            (0..=2, 0..=2) => Some(row * 3 + column + 1),
            (3, 1) => Some(0),
            (3, 2) => Some(BACKSPACE),
            _ => None,
        }
    }

    pub fn at(&self) -> (usize, usize) {
        self.at
    }

    pub fn focused(&self) -> usize {
        Self::key(self.at.0, self.at.1).unwrap_or(5)
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn apply(&mut self, action: Action) -> Move {
        let (row, column) = self.at;
        let target = match action {
            Action::Up => row.checked_sub(1).map(|r| (r, column)),
            Action::Down => Some((row + 1, column)),
            Action::Left => column.checked_sub(1).map(|c| (row, c)),
            Action::Right => Some((row, column + 1)),
            Action::Select => return Move::Choose(self.focused()),
            Action::Back => return Move::Back,
        };
        match target {
            Some((r, c)) if Self::key(r, c).is_some() => {
                self.at = (r, c);
                Move::Moved
            }
            _ => Move::Nothing,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keypad_starts_on_five_and_stops_at_edges_and_the_empty_cell() {
        let mut k = Keypad::default();
        assert_eq!(k.focused(), 5);
        assert_eq!(k.apply(Action::Down), Move::Moved);
        assert_eq!(k.apply(Action::Down), Move::Moved);
        assert_eq!(k.focused(), 0);
        assert_eq!(k.apply(Action::Left), Move::Nothing);
        assert_eq!(k.apply(Action::Down), Move::Nothing);
        assert_eq!(k.apply(Action::Right), Move::Moved);
        assert_eq!(k.focused(), BACKSPACE);
        assert_eq!(k.apply(Action::Right), Move::Nothing);
        assert_eq!(k.apply(Action::Select), Move::Choose(BACKSPACE));
        k.reset();
        assert_eq!(k.apply(Action::Up), Move::Moved);
        assert_eq!(k.apply(Action::Up), Move::Nothing);
        assert_eq!(k.focused(), 2);
        assert_eq!(k.apply(Action::Left), Move::Moved);
        assert_eq!(k.apply(Action::Left), Move::Nothing);
        assert_eq!(k.apply(Action::Select), Move::Choose(1));
    }

    #[test]
    fn moves_between_buttons_and_stops_at_the_ends() {
        let mut b = Buttons::default();
        b.set(2, 0);
        assert_eq!(b.apply(Action::Left), Move::Nothing);
        assert_eq!(b.apply(Action::Right), Move::Moved);
        assert_eq!(b.at(), 1);
        assert_eq!(b.apply(Action::Right), Move::Nothing);
        assert_eq!(b.apply(Action::Up), Move::Nothing);
        assert_eq!(b.apply(Action::Down), Move::Nothing);
        assert_eq!(b.at(), 1);
        assert_eq!(b.apply(Action::Select), Move::Choose(1));
        assert_eq!(b.apply(Action::Back), Move::Back);
    }

    #[test]
    fn starts_where_the_host_says_clamped() {
        let mut b = Buttons::default();
        b.set(3, 1);
        assert_eq!(b.at(), 1);
        b.set(1, 4);
        assert_eq!(b.at(), 0);
        b.set(0, 0);
        assert_eq!(b.apply(Action::Select), Move::Nothing);
    }
}
