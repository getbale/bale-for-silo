//! The sign-in pages' focus model (ui-pages.md B.2 item 9; MainPage.OnAuthPreviewKeyDown, FocusRows/Entry): rows of
//! controls top to bottom (a field, a button row, a nearby server). Up and Down move between rows and land on the
//! row's entry (the control last focused there, else its first); Left and Right move inside a row; Up from the first
//! row leaves (the host's Back bar). A side control (the profile editor's "Change picture") is Right from the end of
//! any row, at (row count, 0); Left from it returns to where focus was, Up from it leaves.

use crate::input::Action;

/// Where the column's top goes (in pixels) and the column's scroll offset after it, as the XAML form did it
/// (FieldKeyboard.RevealFocus in a scroller between the top bar and the safe bottom, `reach` of padding on each side):
/// a column that fits the space is centred in it; a taller one (the on-screen keyboard covers `occluded` of the
/// bottom) scrolls only as far as keeps the focused control's `(top, height)` in the column, `reach` clear of the
/// edges, and otherwise keeps its `offset`.
pub fn column_top(
    (bar_bottom, safe_bottom): (f32, f32),
    occluded: f32,
    reach: f32,
    height: f32,
    focus: Option<(f32, f32)>,
    offset: f32,
) -> (f32, f32) {
    let bottom = (safe_bottom - occluded.max(0.0)).max(bar_bottom);
    let view = bottom - bar_bottom;
    let extent = height + 2.0 * reach;
    if extent <= view {
        return (((bar_bottom + bottom - height) / 2.0).round(), 0.0);
    }
    let most = extent - view;
    let mut o = offset.clamp(0.0, most);
    if let Some((top, size)) = focus {
        let low = top + size + 2.0 * reach - view;
        if top < o {
            o = top;
        } else if low > o {
            o = low;
        }
    }
    let o = o.clamp(0.0, most);
    ((bar_bottom + reach - o).round(), o)
}

/// The profile editor's skeleton while it loads (ProfileEditorPage.DrawLoadingFields): from the loaded page's drawn
/// parts (`id`, `kind`, `[x, y, width, height]`), a placeholder over each field and row, the first button of each
/// button row and the side card's button, pill-round; and the side picture, round. Each `(rect, corner radius)`.
pub fn skeleton_shapes<'a>(
    parts: impl IntoIterator<Item = (&'a str, &'a str, [f32; 4])>,
    picture: Option<[f32; 4]>,
) -> Vec<([f32; 4], f32)> {
    let mut shapes = Vec::new();
    for (id, kind, r) in parts {
        let item = id.strip_prefix("item");
        let row_or_field =
            item.is_some_and(|rest| !rest.contains('-')) && (kind == "field" || kind == "button");
        let first_button = item
            .and_then(|rest| rest.split_once('-'))
            .is_some_and(|(_, j)| j == "0");
        if row_or_field || first_button || id == "card-button" {
            shapes.push((r, r[3] / 2.0));
        }
    }
    if let Some(p) = picture {
        shapes.push((p, p[2] / 2.0));
    }
    shapes
}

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
    fn the_skeleton_takes_the_loaded_controls_places() {
        // The editor as drawn: the title, Name, two rows, Save and Delete, the card, its button; the picture.
        let parts = [
            ("item0", "text", [10.0, 0.0, 200.0, 30.0]),
            ("item1", "field", [10.0, 40.0, 300.0, 24.0]),
            ("item2", "button", [10.0, 70.0, 300.0, 24.0]),
            ("item3", "button", [10.0, 100.0, 300.0, 24.0]),
            ("item4-0", "button", [10.0, 140.0, 60.0, 24.0]),
            ("item4-1", "button", [80.0, 140.0, 90.0, 24.0]),
            ("item1-button", "button", [320.0, 40.0, 24.0, 24.0]),
            ("card", "panel", [400.0, 20.0, 200.0, 200.0]),
            ("card-button", "button", [450.0, 180.0, 100.0, 24.0]),
            ("description", "text", [10.0, 250.0, 300.0, 12.0]),
        ];
        let shapes = skeleton_shapes(
            parts.iter().map(|(id, kind, r)| (*id, *kind, *r)),
            Some([460.0, 40.0, 80.0, 80.0]),
        );
        assert_eq!(
            shapes,
            vec![
                ([10.0, 40.0, 300.0, 24.0], 12.0),
                ([10.0, 70.0, 300.0, 24.0], 12.0),
                ([10.0, 100.0, 300.0, 24.0], 12.0),
                ([10.0, 140.0, 60.0, 24.0], 12.0),
                ([450.0, 180.0, 100.0, 24.0], 12.0),
                ([460.0, 40.0, 80.0, 80.0], 40.0),
            ]
        );
    }

    #[test]
    fn a_column_that_fits_is_centred_and_a_covered_one_keeps_the_focus_above_the_keyboard() {
        // The top bar ends at 60, the safe bottom at 500, the column is 200 high with a reach of 4.
        let (top, offset) = column_top((60.0, 500.0), 0.0, 4.0, 200.0, Some((0.0, 40.0)), 0.0);
        assert_eq!((top, offset), (180.0, 0.0));
        // The keyboard covers 300 of the bottom: 140 left, the column scrolls only when its focus would be covered.
        let (top, offset) = column_top((60.0, 500.0), 300.0, 4.0, 200.0, Some((0.0, 40.0)), 0.0);
        assert_eq!((top, offset), (64.0, 0.0));
        let (top, offset) = column_top(
            (60.0, 500.0),
            300.0,
            4.0,
            200.0,
            Some((150.0, 40.0)),
            offset,
        );
        assert_eq!(offset, 150.0 + 40.0 + 8.0 - 140.0);
        assert_eq!(top, (64.0 - offset).round());
        // The focused control's bottom stays reach clear of the keyboard's edge.
        assert!(top + 150.0 + 40.0 + 4.0 <= 500.0 - 300.0 + 0.5);
        // Back up to the first control: the column scrolls back to its top.
        let (top, offset) = column_top((60.0, 500.0), 300.0, 4.0, 200.0, Some((0.0, 40.0)), offset);
        assert_eq!((top, offset), (64.0, 0.0));
        // The keyboard closes: centred again.
        assert_eq!(
            column_top((60.0, 500.0), 0.0, 4.0, 200.0, Some((150.0, 40.0)), 58.0).0,
            180.0
        );
    }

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
