//! The Calendar's header focus model (ui-pages.md B.2 item 6; behavior-spec PM-Cal-1 to PM-Cal-3): the button line
//! (the month button, then the filter) over the day strip. The strip keeps its selected day in the middle slot, so
//! Left and Right on it ask the host for the day before or after; Down or Select enter the day's grid, which the host
//! keeps. Up from the strip goes to the month button; Down from the button line returns to the strip; Up from the
//! button line leaves (the top bar). The day grid under the strip is the view's: the header only knows focus is there.

use crate::input::Action;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum At {
    Month,
    Filter,
    Strip,
    /// The day's grid (or its Retry): the view's grid model takes the keys.
    Grid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Nothing,
    Moved,
    /// The month button or the filter was chosen.
    Chosen(At),
    /// The selection moves this many days (-1 or 1).
    Step(i32),
    /// Down or Select on the strip: the host loads the day now if it waits and focuses its first card.
    Enter,
    LeaveUp,
    Back,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    at: At,
}

impl Default for Header {
    fn default() -> Self {
        Self { at: At::Strip }
    }
}

impl Header {
    pub fn at(&self) -> At {
        self.at
    }

    pub fn focus(&mut self, at: At) -> bool {
        let changed = at != self.at;
        self.at = at;
        changed
    }

    pub fn apply(&mut self, action: Action) -> Move {
        match (self.at, action) {
            (_, Action::Back) => Move::Back,
            (At::Strip, Action::Left) => Move::Step(-1),
            (At::Strip, Action::Right) => Move::Step(1),
            (At::Strip, Action::Down | Action::Select) => Move::Enter,
            (At::Strip, Action::Up) => self.go(At::Month),
            (At::Month, Action::Right) => self.go(At::Filter),
            (At::Filter, Action::Left) => self.go(At::Month),
            (At::Month | At::Filter, Action::Down) => self.go(At::Strip),
            (At::Month | At::Filter, Action::Up) => Move::LeaveUp,
            (at @ (At::Month | At::Filter), Action::Select) => Move::Chosen(at),
            _ => Move::Nothing,
        }
    }

    fn go(&mut self, at: At) -> Move {
        self.at = at;
        Move::Moved
    }
}

/// A day refreshed under focus may have gained or lost earlier releases.
pub fn release_index<'a>(
    index: usize,
    id: Option<&str>,
    mut ids: impl Iterator<Item = &'a str>,
) -> usize {
    id.and_then(|old| ids.position(|new| old == new))
        .unwrap_or(index)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follow_a_release_across_a_refresh_or_keep_the_slot_if_removed() {
        let ids = ["a", "b", "c"];
        assert_eq!(release_index(1, Some("c"), ids.into_iter()), 2);
        assert_eq!(release_index(1, Some("d"), ids.into_iter()), 1);
    }

    #[test]
    fn strip_steps_and_enters() {
        let mut header = Header::default();
        assert_eq!(header.apply(Action::Left), Move::Step(-1));
        assert_eq!(header.apply(Action::Right), Move::Step(1));
        assert_eq!(header.apply(Action::Down), Move::Enter);
        assert_eq!(header.apply(Action::Select), Move::Enter);
        assert_eq!(header.at(), At::Strip);
    }

    #[test]
    fn button_line_round_trip() {
        let mut header = Header::default();
        assert_eq!(header.apply(Action::Up), Move::Moved);
        assert_eq!(header.at(), At::Month);
        assert_eq!(header.apply(Action::Left), Move::Nothing);
        assert_eq!(header.apply(Action::Right), Move::Moved);
        assert_eq!(header.at(), At::Filter);
        assert_eq!(header.apply(Action::Right), Move::Nothing);
        assert_eq!(header.apply(Action::Select), Move::Chosen(At::Filter));
        assert_eq!(header.apply(Action::Up), Move::LeaveUp);
        assert_eq!(header.apply(Action::Down), Move::Moved);
        assert_eq!(header.at(), At::Strip);
        assert_eq!(header.apply(Action::Back), Move::Back);
    }
}

/// The C# picker owns selection and navigation. Rust lays out the selected level using the B.2 picker geometry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickerLevel {
    Days,
    Months,
    Years,
}

impl PickerLevel {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Days => "days",
            Self::Months => "months",
            Self::Years => "years",
        }
    }

    pub const fn shape(self) -> (usize, usize) {
        match self {
            Self::Days => (7, 6),
            Self::Months | Self::Years => (3, 4),
        }
    }

    pub const fn titles(self) -> usize {
        match self {
            Self::Days => 2,
            Self::Months => 1,
            Self::Years => 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickerFocus {
    Title(usize),
    Cell(usize),
    Today,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PickerMetrics {
    pub pad: f32,
    pub tab: f32,
    pub weekday_line: f32,
    pub day_width: f32,
    pub day_gap: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PickerLayout {
    pub width: f32,
    pub inner: f32,
    pub height: f32,
    pub weekday_top: f32,
    pub today_top: f32,
    pub cell_width: f32,
    pub cell_left: f32,
    pub cell_top: f32,
    pub column_pitch: f32,
    pub row_pitch: f32,
}

impl PickerMetrics {
    pub fn layout(self, level: PickerLevel) -> PickerLayout {
        let inner = 7.0 * self.day_width + 6.0 * self.day_gap;
        let weekday_top = self.pad + self.tab + self.day_gap;
        let days_top = weekday_top + self.weekday_line + self.pad;
        let today_top = days_top + 6.0 * self.tab + 5.0 * self.day_gap + self.pad;
        let (columns, _) = level.shape();
        let (gap, row_gap, cell_top) = if level == PickerLevel::Days {
            (self.day_gap, self.day_gap, days_top)
        } else {
            let row_gap = (6.0 * self.day_gap + self.weekday_line + 2.0 * self.tab) / 4.0;
            (self.pad, row_gap, 2.0 * self.pad + self.tab + row_gap / 2.0)
        };
        let cell_width = (inner - (columns - 1) as f32 * gap) / columns as f32;
        PickerLayout {
            width: inner + 2.0 * self.pad,
            inner,
            height: today_top + self.tab + self.pad,
            weekday_top,
            today_top,
            cell_width,
            cell_left: self.pad,
            cell_top,
            column_pitch: cell_width + gap,
            row_pitch: self.tab + row_gap,
        }
    }
}

#[cfg(test)]
mod picker_tests {
    use super::*;

    #[test]
    fn picker_levels_share_the_card_and_today_line() {
        let metrics = PickerMetrics {
            pad: 8.0,
            tab: 28.0,
            weekday_line: 16.0,
            day_width: 36.0,
            day_gap: 4.0,
        };
        let days = metrics.layout(PickerLevel::Days);
        assert_eq!(days.width, 292.0);
        assert_eq!(days.cell_width, 36.0);
        assert_eq!(
            days.cell_top + 5.0 * days.row_pitch + metrics.tab + metrics.pad,
            days.today_top
        );
        for level in [PickerLevel::Months, PickerLevel::Years] {
            let grid = metrics.layout(level);
            assert_eq!(grid.height, days.height);
            assert_eq!(grid.today_top, days.today_top);
            let inset = (grid.row_pitch - metrics.tab) / 2.0;
            assert_eq!(
                grid.cell_top + 3.0 * grid.row_pitch + metrics.tab + inset + metrics.pad,
                grid.today_top
            );
        }
    }
}
