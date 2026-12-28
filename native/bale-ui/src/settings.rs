//! Settings' focus and scroll model (ui-pages.md B.2 item 8; behavior-spec PM-Settings-1): the category column and
//! the focused category's rows. Right enters the rows on the one last focused there (else the first), Left returns to
//! the category, Up and Down stop at the ends; Up from the first category leaves (the host's Back bar).
//!
//! The list scrolls as Bale.Core's `SettingsFocusScroll` and `VerticalListFade` say: the focused row's top settles 30 %
//! down the viewport, within the list's range, and its focus ring stays clear of the fades at the list's edges.

use crate::input::Action;

/// Where the sample's cue sits (subtitle-appearance.json position).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Position {
    #[default]
    Bottom,
    LowerThird,
    Top,
}

/// The caption sample's look: epx size, ARGB colours.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    pub font: String,
    pub size: f32,
    pub color: u32,
    /// The outline (four diagonal copies), when it shows.
    pub outline: Option<u32>,
    pub shadow: Option<u32>,
    /// Outline width or shadow depth, in preview epx.
    pub effect_size: f32,
    /// The box behind the text, when the background style is Box.
    pub fill: Option<u32>,
    pub position: Position,
}

/// What an input did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Nothing,
    Moved,
    /// The focused row was chosen.
    Selected {
        category: usize,
        row: usize,
    },
    /// Up from the first category.
    LeaveUp,
    /// Back from the categories: the host leaves Settings.
    Back,
    /// Select on a category with no rows (Change account's "Add a server").
    SelectedCategory(usize),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    /// Each category's focusable rows.
    rows: Vec<usize>,
    category: usize,
    /// The focused row, while focus is in the rows.
    row: Option<usize>,
    /// The row last focused in each category.
    remembered: Vec<Option<usize>>,
    /// One column (Accounts): focus stays in the rows, Up from the first leaves, Left does nothing.
    single: bool,
    /// Change account: Up from the first row leaves too, and Select on a category with no rows is a choice.
    up_leaves: bool,
}

impl Settings {
    /// The categories and their row counts. Focus keeps its category and row as far as they still exist.
    pub fn set_rows(&mut self, rows: Vec<usize>) {
        self.remembered.resize(rows.len(), None);
        for (remembered, &count) in self.remembered.iter_mut().zip(&rows) {
            *remembered = remembered.filter(|&row| row < count);
        }
        self.rows = rows;
        self.category = self.category.min(self.rows.len().saturating_sub(1));
        let count = self.rows.get(self.category).copied().unwrap_or(0);
        self.row = match self.row {
            Some(_) if count == 0 => None,
            Some(row) => Some(row.min(count - 1)),
            None => None,
        };
    }

    /// One column: focus goes into the first category's rows and stays there.
    pub fn set_single(&mut self, single: bool) {
        self.single = single;
        if single && self.row.is_none() && self.rows.first().is_some_and(|&n| n > 0) {
            self.category = 0;
            let row = self.remembered[0].unwrap_or(0);
            self.enter(row);
        }
    }

    /// Change account's way: Up from a first row leaves, Select on an empty category chooses it.
    pub fn set_up_leaves(&mut self, up_leaves: bool) {
        self.up_leaves = up_leaves;
    }

    /// Where Right enters `category` while nothing there was focused yet (the open account).
    pub fn entry(&mut self, category: usize, row: usize) {
        if let Some(remembered) = self.remembered.get_mut(category)
            && remembered.is_none()
            && self.rows.get(category).is_some_and(|&n| row < n)
        {
            *remembered = Some(row);
        }
    }

    pub fn category(&self) -> usize {
        self.category
    }

    /// The focused row, if focus is in the rows.
    pub fn row(&self) -> Option<usize> {
        self.row
    }

    /// Puts focus on a category (`row` None) or one of its rows, as a closed panel returns it.
    pub fn focus(&mut self, category: usize, row: Option<usize>) -> bool {
        let Some(&count) = self.rows.get(category) else {
            return false;
        };
        if row.is_some_and(|row| row >= count) {
            return false;
        }
        self.category = category;
        self.row = row;
        if row.is_some() {
            self.remembered[category] = row;
        }
        true
    }

    pub fn apply(&mut self, action: Action) -> Move {
        let count = self.rows.get(self.category).copied().unwrap_or(0);
        if self.single {
            return match (self.row, action) {
                (Some(row), Action::Select) => Move::Selected { category: 0, row },
                (Some(row), Action::Up) if row > 0 => self.enter(row - 1),
                (Some(_), Action::Up) => Move::LeaveUp,
                (Some(row), Action::Down) if row + 1 < count => self.enter(row + 1),
                (None, Action::Up) => Move::LeaveUp,
                (None, Action::Down | Action::Right) if count > 0 => self.enter(0),
                (_, Action::Back) => Move::Back,
                _ => Move::Nothing,
            };
        }
        match (self.row, action) {
            (Some(row), Action::Select) => Move::Selected {
                category: self.category,
                row,
            },
            (Some(row), Action::Up) if row > 0 => self.enter(row - 1),
            (Some(_), Action::Up) if self.up_leaves => Move::LeaveUp,
            (Some(row), Action::Down) if row + 1 < count => self.enter(row + 1),
            (Some(_), Action::Left | Action::Back) => {
                self.row = None;
                Move::Moved
            }
            (Some(_), _) => Move::Nothing,
            (None, Action::Up) if self.category == 0 => Move::LeaveUp,
            (None, Action::Up) => {
                self.category -= 1;
                Move::Moved
            }
            (None, Action::Down) if self.category + 1 < self.rows.len() => {
                self.category += 1;
                Move::Moved
            }
            (None, Action::Right | Action::Select) if count > 0 => {
                let row = self.remembered[self.category].unwrap_or(0);
                self.enter(row)
            }
            (None, Action::Select) if self.up_leaves && count == 0 => {
                Move::SelectedCategory(self.category)
            }
            (None, Action::Back) => Move::Back,
            (None, _) => Move::Nothing,
        }
    }

    fn enter(&mut self, row: usize) -> Move {
        self.row = Some(row);
        self.remembered[self.category] = Some(row);
        Move::Moved
    }
}

#[cfg(test)]
mod single_tests {
    use super::*;

    #[test]
    fn change_account_enters_the_open_account_and_leaves_up_from_either_column() {
        let mut s = Settings::default();
        s.set_rows(vec![3, 0]);
        s.set_up_leaves(true);
        s.entry(0, 2);
        assert_eq!(s.apply(Action::Right), Move::Moved);
        assert_eq!(s.row(), Some(2));
        assert_eq!(s.apply(Action::Up), Move::Moved);
        assert_eq!(s.apply(Action::Up), Move::Moved);
        assert_eq!(s.apply(Action::Up), Move::LeaveUp);
        assert_eq!(s.apply(Action::Back), Move::Moved);
        assert_eq!(s.row(), None);
        assert_eq!(s.apply(Action::Down), Move::Moved);
        assert_eq!(s.apply(Action::Select), Move::SelectedCategory(1));
        assert_eq!(s.apply(Action::Up), Move::Moved);
        assert_eq!(s.apply(Action::Up), Move::LeaveUp);
    }

    #[test]
    fn one_column_stays_in_its_rows_and_leaves_up_from_the_first() {
        let mut s = Settings::default();
        s.set_rows(vec![3]);
        s.set_single(true);
        assert_eq!(s.row(), Some(0));
        assert_eq!(s.apply(Action::Left), Move::Nothing);
        assert_eq!(s.apply(Action::Down), Move::Moved);
        assert_eq!(s.apply(Action::Down), Move::Moved);
        assert_eq!(s.apply(Action::Down), Move::Nothing);
        assert_eq!(s.row(), Some(2));
        assert_eq!(
            s.apply(Action::Select),
            Move::Selected {
                category: 0,
                row: 2
            }
        );
        assert_eq!(s.apply(Action::Back), Move::Back);
        s.focus(0, Some(0));
        assert_eq!(s.apply(Action::Up), Move::LeaveUp);
    }
}

/// `SettingsFocusScroll.PivotFraction`.
pub const PIVOT: f32 = 0.3;

/// The offset that keeps a focused row in view, from the current offset: Bale.Core's `SettingsFocusScroll.Target` (the
/// pivot) through `VerticalListFade.FocusOffset` (the ring clear of the fades). `top`/`height`: the row in the list's
/// content; `reach`: the focus ring's reach; `pitch`: a row's pitch (the fade's depth is ¾ of it).
pub fn scroll_to(
    (top, height): (f32, f32),
    reach: f32,
    (viewport, extent): (f32, f32),
    pitch: f32,
    current: f32,
) -> f32 {
    let max = (extent - viewport).max(0.0);
    if viewport <= 0.0 || height <= 0.0 {
        return current.clamp(0.0, max);
    }
    let pivot = PIVOT * viewport;
    let leading = if height <= viewport && viewport - pivot < height {
        viewport - height
    } else {
        pivot
    };
    let preferred = (top - leading).clamp(0.0, max);
    focus_offset(
        preferred,
        (top - reach, top + height + reach),
        viewport,
        max,
        (0.75 * pitch).min(viewport / 2.0),
    )
}

/// `VerticalListFade.FocusOffset`: keeps the ring (`top`..`bottom`) inside the opaque part, keeping `preferred` when it
/// fits.
pub fn focus_offset(
    preferred: f32,
    (top, bottom): (f32, f32),
    viewport: f32,
    max: f32,
    depth: f32,
) -> f32 {
    let preferred = preferred.clamp(0.0, max);
    if max == 0.0 {
        return 0.0;
    }
    let first_opaque = bottom - viewport + depth;
    let last_opaque = top - depth;
    let start_fits = top >= 0.0 && first_opaque <= 0.0;
    let end_fits = bottom <= max + viewport && last_opaque >= max;
    if (preferred == 0.0 && start_fits) || (preferred == max && end_fits) {
        return preferred;
    }
    let lower = first_opaque.max(0.0);
    let upper = max.min(last_opaque);
    if lower <= upper {
        let inside = preferred.clamp(lower, upper);
        let distance = (inside - preferred).abs();
        if start_fits && preferred <= distance {
            return 0.0;
        }
        if end_fits && max - preferred <= distance {
            return max;
        }
        return inside;
    }
    if start_fits && (!end_fits || preferred <= max - preferred) {
        return 0.0;
    }
    if end_fits {
        return max;
    }
    let visible = (bottom - viewport).clamp(0.0, max);
    preferred.clamp(visible, visible.max(max.min(top)))
}

/// The one thing drawn focused (the page's one-focus rule): the open choice panel's option, else the page's row or
/// category while the host's focus is on the page, else nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    Category(usize),
    Row { category: usize, row: usize },
    Option(usize),
}

impl Settings {
    /// What shows focus now: with a panel open (a choice, the accent swatches) only its item does, the row behind it
    /// is drawn at rest.
    pub fn shown(&self, active: bool, panel: Option<usize>) -> Option<Shown> {
        match (panel, active, self.row) {
            (Some(index), _, _) => Some(Shown::Option(index)),
            (None, false, _) => None,
            (None, true, Some(row)) => Some(Shown::Row {
                category: self.category,
                row,
            }),
            (None, true, None) => Some(Shown::Category(self.category)),
        }
    }
}

/// What a key did in the choice panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChoiceMove {
    Nothing,
    Moved,
    /// Select on an option: store it and close.
    Chosen(usize),
    /// Back: close with nothing changed.
    Closed,
}

/// The choice panel's focus (PM-Settings-2): it opens on the current value, Up and Down stop at the ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    pub count: usize,
    pub index: usize,
}

impl Choice {
    /// `count` options, focus on `current` (the first when there is none).
    pub fn new(count: usize, current: Option<usize>) -> Self {
        Self {
            count,
            index: current.filter(|&i| i < count).unwrap_or(0),
        }
    }

    pub fn apply(&mut self, action: Action) -> ChoiceMove {
        match action {
            Action::Up if self.index > 0 => {
                self.index -= 1;
                ChoiceMove::Moved
            }
            Action::Down if self.index + 1 < self.count => {
                self.index += 1;
                ChoiceMove::Moved
            }
            Action::Select if self.count > 0 => ChoiceMove::Chosen(self.index),
            Action::Back => ChoiceMove::Closed,
            _ => ChoiceMove::Nothing,
        }
    }
}

/// The accent swatches (ui-pages.md B.2 item 8, Accent colour): a grid of `columns` × `rows`, numbered down each
/// column (the custom panel's hue by shade, C#'s SettingsAccent.MoveCustom); the strip is one row. Left and Right
/// move along a row, Up and Down along a column; nothing wraps, and vertical never shifts sideways.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Swatches {
    pub columns: usize,
    pub rows: usize,
    pub index: usize,
}

impl Swatches {
    pub fn new(columns: usize, rows: usize, focus: usize) -> Self {
        Self {
            columns,
            rows,
            index: focus.min((columns * rows).saturating_sub(1)),
        }
    }

    pub fn apply(&mut self, action: Action) -> ChoiceMove {
        let (column, row) = (self.index / self.rows.max(1), self.index % self.rows.max(1));
        let to = match action {
            Action::Left if column > 0 => Some((column - 1, row)),
            Action::Right if column + 1 < self.columns => Some((column + 1, row)),
            Action::Up if row > 0 => Some((column, row - 1)),
            Action::Down if row + 1 < self.rows => Some((column, row + 1)),
            Action::Select => return ChoiceMove::Chosen(self.index),
            Action::Back => return ChoiceMove::Closed,
            _ => None,
        };
        match to {
            Some((column, row)) => {
                self.index = column * self.rows + row;
                ChoiceMove::Moved
            }
            None => ChoiceMove::Nothing,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Action::*;

    #[test]
    fn one_thing_shows_focus_and_an_open_choice_takes_it_from_the_row() {
        let mut s = Settings::default();
        s.set_rows(vec![3, 2]);
        assert_eq!(s.shown(true, None), Some(Shown::Category(0)));
        assert_eq!(s.shown(false, None), None);
        s.apply(Right);
        s.apply(Down);
        assert_eq!(
            s.shown(true, None),
            Some(Shown::Row {
                category: 0,
                row: 1
            })
        );
        let choice = Choice::new(4, Some(2));
        // The row behind the panel is drawn at rest; the panel's option alone is focused, page focused or not.
        assert_eq!(s.shown(true, Some(choice.index)), Some(Shown::Option(2)));
        assert_eq!(s.shown(false, Some(choice.index)), Some(Shown::Option(2)));
        // Closed again: focus shows on the same row.
        assert_eq!(
            s.shown(true, None),
            Some(Shown::Row {
                category: 0,
                row: 1
            })
        );
    }

    #[test]
    fn swatches_move_by_hue_and_shade_and_never_wrap() {
        // The custom panel: 12 hues × 3 shades, focus on the first hue's 500.
        let mut g = Swatches::new(12, 3, 1);
        assert_eq!(g.apply(Up), ChoiceMove::Moved);
        assert_eq!(g.index, 0);
        assert_eq!(g.apply(Up), ChoiceMove::Nothing);
        assert_eq!(g.apply(Left), ChoiceMove::Nothing);
        assert_eq!(g.apply(Right), ChoiceMove::Moved);
        assert_eq!(g.index, 3);
        g.apply(Down);
        g.apply(Down);
        assert_eq!(g.apply(Down), ChoiceMove::Nothing);
        assert_eq!(g.index, 5);
        assert_eq!(g.apply(Select), ChoiceMove::Chosen(5));
        // The strip: one row; Up and Down do nothing, the ends stay put.
        let mut strip = Swatches::new(10, 1, 9);
        assert_eq!(strip.apply(Right), ChoiceMove::Nothing);
        assert_eq!(strip.apply(Down), ChoiceMove::Nothing);
        assert_eq!(strip.apply(Left), ChoiceMove::Moved);
        assert_eq!(strip.index, 8);
        assert_eq!(strip.apply(Back), ChoiceMove::Closed);
    }

    #[test]
    fn a_choice_opens_on_the_current_value_and_stops_at_its_ends() {
        let mut c = Choice::new(3, Some(1));
        assert_eq!(c.index, 1);
        assert_eq!(c.apply(Up), ChoiceMove::Moved);
        assert_eq!(c.apply(Up), ChoiceMove::Nothing);
        assert_eq!(c.apply(Left), ChoiceMove::Nothing);
        c.apply(Down);
        c.apply(Down);
        assert_eq!(c.apply(Down), ChoiceMove::Nothing);
        assert_eq!(c.apply(Select), ChoiceMove::Chosen(2));
        assert_eq!(c.apply(Back), ChoiceMove::Closed);
        assert_eq!(Choice::new(2, Some(7)).index, 0);
        assert_eq!(Choice::new(2, None).index, 0);
    }

    #[test]
    fn categories_and_rows_move_as_pm_settings_1() {
        let mut s = Settings::default();
        s.set_rows(vec![5, 0, 3]);
        assert_eq!(s.apply(Up), Move::LeaveUp);
        // Right enters the first row; Down stops at the last.
        assert_eq!(s.apply(Right), Move::Moved);
        assert_eq!(s.row(), Some(0));
        for _ in 0..6 {
            s.apply(Down);
        }
        assert_eq!(s.row(), Some(4));
        assert_eq!(
            s.apply(Select),
            Move::Selected {
                category: 0,
                row: 4
            }
        );
        // Left (or Back) to the category; Right again: the remembered row.
        s.apply(Left);
        assert_eq!((s.row(), s.category()), (None, 0));
        s.apply(Right);
        assert_eq!(s.row(), Some(4));
        assert_eq!(s.apply(Back), Move::Moved);
        assert_eq!(s.apply(Back), Move::Back);
        // A category without rows can't be entered.
        s.apply(Down);
        assert_eq!(s.apply(Right), Move::Nothing);
        s.apply(Down);
        assert_eq!(s.category(), 2);
        assert_eq!(s.apply(Down), Move::Nothing);
        // Rows that go keep focus on the last one there.
        s.apply(Right);
        s.apply(Down);
        s.apply(Down);
        s.set_rows(vec![5, 0, 1]);
        assert_eq!(s.row(), Some(0));
        assert!(s.focus(0, Some(2)));
        assert!(!s.focus(1, Some(0)));
    }

    #[test]
    fn the_list_settles_the_focused_row_at_the_pivot_within_its_range() {
        // A 300 viewport over 1000 of rows 40 high at a 48 pitch, ring reach 6.
        let at =
            |top: f32, current: f32| scroll_to((top, 40.0), 6.0, (300.0, 1000.0), 48.0, current);
        // Near the top the list stays.
        assert_eq!(at(0.0, 0.0), 0.0);
        assert_eq!(at(48.0, 0.0), 0.0);
        // Further down, the row's top 90 (30 %) down the viewport.
        assert_eq!(at(480.0, 0.0), 390.0);
        // At the end, the end of the range.
        assert_eq!(at(960.0, 0.0), 700.0);
        // Nothing to scroll: 0.
        assert_eq!(
            scroll_to((100.0, 40.0), 6.0, (300.0, 200.0), 48.0, 0.0),
            0.0
        );
    }

    #[test]
    fn a_scroll_keeps_the_whole_ring_in_the_opaque_part() {
        let (viewport, max, depth) = (200.0, 320.0, 36.0);
        for (preferred, top, bottom, expected) in [
            (0.0, 2.0, 54.0, 0.0),
            (16.0, 50.0, 102.0, 14.0),
            (80.0, 222.0, 274.0, 110.0),
            (320.0, 446.0, 498.0, 320.0),
            (313.0, 446.0, 498.0, 320.0),
            (160.0, 215.0, 267.0, 160.0),
        ] {
            let offset = focus_offset(preferred, (top, bottom), viewport, max, depth);
            assert_eq!(offset, expected, "{preferred} {top}");
            // An edge fades only while there is more beyond it.
            assert!(top - offset >= if offset > 0.0 { depth } else { 0.0 });
            assert!(offset + viewport - bottom >= if offset < max { depth } else { 0.0 });
        }
        assert_eq!(focus_offset(50.0, (0.0, 40.0), 200.0, 0.0, depth), 0.0);
    }
}
