//! The sign-in pages' focus model (ui-pages.md B.2 item 9; MainPage.OnAuthPreviewKeyDown, FocusRows/Entry): rows of
//! controls top to bottom (a field, a button row, a nearby server). Up and Down move between rows and land on the
//! row's entry (the control last focused there, else its first); Left and Right move inside a row; Up from the first
//! row leaves (the host's Back bar). A side control (the profile editor's "Change picture") is Right from the end of
//! any row, at (row count, 0); Left from it returns to where focus was, Up from it leaves.

use crate::input::Action;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Nothing,
    Moved,
    /// Select on (row, index).
    Chosen(usize, usize),
    LeaveUp,
    Back,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Column {
    /// Each row's control count.
    rows: Vec<usize>,
    row: usize,
    index: usize,
    remembered: Vec<usize>,
    /// A row's fixed entry (the password box, Sign in), else the remembered place.
    entries: Vec<Option<usize>>,
    side: bool,
    on_side: bool,
}

impl Column {
    /// The rows as they are now; focus keeps its row and place as far as they still exist.
    pub fn set(&mut self, rows: Vec<usize>) {
        self.remembered.resize(rows.len(), 0);
        self.rows = rows;
        self.row = self.row.min(self.rows.len().saturating_sub(1));
        self.index = self.index.min(
            self.rows
                .get(self.row)
                .copied()
                .unwrap_or(1)
                .saturating_sub(1),
        );
    }

    /// Rows whose entry is always the same control (MainPage.Entry).
    pub fn set_entries(&mut self, entries: Vec<Option<usize>>) {
        self.entries = entries;
    }

    /// Whether there is a side control.
    pub fn set_side(&mut self, side: bool) {
        self.side = side;
        self.on_side &= side;
    }

    pub fn at(&self) -> (usize, usize) {
        if self.on_side {
            (self.rows.len(), 0)
        } else {
            (self.row, self.index)
        }
    }

    pub fn focus(&mut self, row: usize, index: usize) -> bool {
        if self.side && row == self.rows.len() && index == 0 {
            self.on_side = true;
            return true;
        }
        if self.rows.get(row).is_none_or(|&n| index >= n) {
            return false;
        }
        self.on_side = false;
        self.row = row;
        self.index = index;
        self.remembered[row] = index;
        true
    }

    pub fn apply(&mut self, action: Action) -> Move {
        if self.rows.is_empty() {
            return if action == Action::Back {
                Move::Back
            } else {
                Move::Nothing
            };
        }
        if self.on_side {
            return match action {
                Action::Select => Move::Chosen(self.rows.len(), 0),
                Action::Back => Move::Back,
                Action::Left => {
                    self.on_side = false;
                    Move::Moved
                }
                Action::Up => Move::LeaveUp,
                _ => Move::Nothing,
            };
        }
        let count = self.rows[self.row];
        match action {
            Action::Select => Move::Chosen(self.row, self.index),
            Action::Back => Move::Back,
            Action::Left if self.index > 0 => {
                self.focus(self.row, self.index - 1);
                Move::Moved
            }
            Action::Right if self.index + 1 < count => {
                self.focus(self.row, self.index + 1);
                Move::Moved
            }
            Action::Right if self.side => {
                self.on_side = true;
                Move::Moved
            }
            Action::Up if self.row == 0 => Move::LeaveUp,
            Action::Up | Action::Down => {
                let to = if action == Action::Up {
                    self.row - 1
                } else {
                    self.row + 1
                };
                if to >= self.rows.len() {
                    return Move::Nothing;
                }
                self.remembered[self.row] = self.index;
                let entry = self
                    .entries
                    .get(to)
                    .copied()
                    .flatten()
                    .unwrap_or(self.remembered[to])
                    .min(self.rows[to] - 1);
                self.focus(to, entry);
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
    fn rows_remember_their_place_and_up_from_the_first_leaves() {
        let mut c = Column::default();
        // The address field, Connect and Advanced, two nearby servers.
        c.set(vec![1, 2, 1, 1]);
        assert_eq!(c.apply(Action::Up), Move::LeaveUp);
        assert_eq!(c.apply(Action::Down), Move::Moved);
        assert_eq!(c.at(), (1, 0));
        assert_eq!(c.apply(Action::Right), Move::Moved);
        assert_eq!(c.apply(Action::Right), Move::Nothing);
        assert_eq!(c.apply(Action::Down), Move::Moved);
        assert_eq!(c.apply(Action::Down), Move::Moved);
        assert_eq!(c.apply(Action::Down), Move::Nothing);
        assert_eq!(c.apply(Action::Up), Move::Moved);
        assert_eq!(c.apply(Action::Up), Move::Moved);
        // Back on the button row lands on Advanced, where it was left.
        assert_eq!(c.at(), (1, 1));
        assert_eq!(c.apply(Action::Select), Move::Chosen(1, 1));
        assert_eq!(c.apply(Action::Back), Move::Back);
    }

    #[test]
    fn the_side_control_is_right_of_every_row() {
        let mut c = Column::default();
        // Name; PIN; Kids; Save and Delete; "Change picture" beside.
        c.set(vec![1, 1, 1, 2]);
        c.set_entries(vec![Some(0); 4]);
        c.set_side(true);
        assert_eq!(c.apply(Action::Down), Move::Moved);
        assert_eq!(c.apply(Action::Right), Move::Moved);
        assert_eq!(c.at(), (4, 0));
        assert_eq!(c.apply(Action::Down), Move::Nothing);
        assert_eq!(c.apply(Action::Select), Move::Chosen(4, 0));
        assert_eq!(c.apply(Action::Left), Move::Moved);
        assert_eq!(c.at(), (1, 0));
        assert_eq!(c.apply(Action::Right), Move::Moved);
        assert_eq!(c.apply(Action::Up), Move::LeaveUp);
        assert!(c.focus(3, 1));
        assert_eq!(c.apply(Action::Right), Move::Moved);
        assert_eq!(c.apply(Action::Left), Move::Moved);
        assert_eq!(c.at(), (3, 1));
    }

    #[test]
    fn a_fixed_entry_wins_over_the_remembered_place() {
        let mut c = Column::default();
        // Username; password and reveal; Show a new code, Sign in, Change server.
        c.set(vec![1, 2, 3]);
        c.set_entries(vec![None, Some(0), Some(1)]);
        assert_eq!(c.apply(Action::Down), Move::Moved);
        assert_eq!(c.apply(Action::Right), Move::Moved);
        assert_eq!(c.apply(Action::Down), Move::Moved);
        assert_eq!(c.at(), (2, 1));
        assert_eq!(c.apply(Action::Up), Move::Moved);
        assert_eq!(c.at(), (1, 0));
    }
}
