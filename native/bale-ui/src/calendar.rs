//! The Calendar's header focus model (ui-pages.md B.2 item 6; behavior-spec PM-Cal-1 to PM-Cal-3): the button line
//! (the month button, then the filter) over the day strip. The strip keeps its selected day in the middle slot, so
//! Left and Right on it ask the page for the day before or after, LB and RB for the day a week away; Down or Select enter
//! the day's grid. Up from the strip goes to the month button; Down from the button line returns to the strip; Up from the
//! button line leaves (the top bar). The day grid under the strip is the view's: the header only knows focus is there.

use crate::calendar_content::PickerInput;
use crate::input::{Action, Press};

const BACKSPACE: i32 = 8;
const ENTER: i32 = 13;
const ESCAPE: i32 = 27;
const SPACE: i32 = 32;
const GAMEPAD_A: i32 = 195;
const GAMEPAD_B: i32 = 196;
const RIGHT_SHOULDER: i32 = 199;
const LEFT_SHOULDER: i32 = 200;
/// How far LB and RB move the selection.
const WEEK: i32 = 7;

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
    /// The selection moves this many days: one or a week, either way.
    Step(i32),
    /// Down or Select on the strip: the page loads the day now if it waits and focuses its first card.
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

/// The way LB (-1) or RB (1) goes; None for any other key.
pub fn shoulder(key: i32) -> Option<i32> {
    match key {
        LEFT_SHOULDER => Some(-1),
        RIGHT_SHOULDER => Some(1),
        _ => None,
    }
}

/// The days LB or RB moves the selection by, held down too; None for any other key and for its release.
pub fn week_step(press: Press) -> Option<i32> {
    shoulder(press.key)
        .filter(|_| press.is_down)
        .map(|way| way * WEEK)
}

/// The month picker's keys. Select chooses and B goes back when they are let go, so a press that began before the picker
/// was open does nothing in it.
#[derive(Debug, Default)]
pub struct PickerKeys {
    select: Option<i32>,
    back: bool,
}

impl PickerKeys {
    /// What the page does for this key: `Some(None)` for a key that is the picker's but does nothing now, None for one
    /// that isn't the picker's.
    pub fn take(&mut self, press: Press) -> Option<Option<PickerInput>> {
        let Press {
            key,
            is_down,
            is_repeat,
        } = press;
        let is_first = is_down && !is_repeat;
        Some(match key {
            ENTER | SPACE | GAMEPAD_A => {
                if is_first {
                    self.select = Some(key);
                }
                let is_chosen = !is_down && self.select.take_if(|armed| *armed == key).is_some();
                is_chosen.then_some(PickerInput::Choose)
            }
            GAMEPAD_B => {
                self.back |= is_first;
                let is_back = !is_down && std::mem::take(&mut self.back);
                is_back.then_some(PickerInput::Back)
            }
            // Keyboards and remotes go back as they do everywhere: on the press.
            ESCAPE | BACKSPACE => is_first.then_some(PickerInput::Back),
            _ => {
                let page = shoulder(key).map(PickerInput::Page);
                let input = page.or_else(|| Action::from_key(key).map(PickerInput::Move))?;
                is_down.then_some(input)
            }
        })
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

    fn down(key: i32) -> Press {
        Press {
            key,
            is_down: true,
            is_repeat: false,
        }
    }

    fn held(key: i32) -> Press {
        Press {
            is_repeat: true,
            ..down(key)
        }
    }

    fn up(key: i32) -> Press {
        Press {
            is_down: false,
            ..down(key)
        }
    }

    #[test]
    fn the_bumpers_move_a_week_also_while_held() {
        assert_eq!(week_step(down(LEFT_SHOULDER)), Some(-7));
        assert_eq!(week_step(held(RIGHT_SHOULDER)), Some(7));
        assert_eq!(week_step(up(RIGHT_SHOULDER)), None);
        assert_eq!(week_step(down(ENTER)), None);
    }

    #[test]
    fn the_picker_chooses_and_goes_back_on_the_release() {
        for (key, input) in [
            (ENTER, PickerInput::Choose),
            (SPACE, PickerInput::Choose),
            (GAMEPAD_A, PickerInput::Choose),
            (GAMEPAD_B, PickerInput::Back),
        ] {
            let mut keys = PickerKeys::default();
            assert_eq!(keys.take(down(key)), Some(None));
            assert_eq!(keys.take(held(key)), Some(None));
            assert_eq!(keys.take(up(key)), Some(Some(input)));
            assert_eq!(keys.take(up(key)), Some(None), "one press, once");
        }
    }

    #[test]
    fn a_press_from_before_the_picker_does_nothing_in_it() {
        for key in [ENTER, SPACE, GAMEPAD_A, GAMEPAD_B] {
            let mut keys = PickerKeys::default();
            assert_eq!(keys.take(held(key)), Some(None));
            assert_eq!(keys.take(up(key)), Some(None));
        }
        // Another key's release doesn't end the press.
        let mut keys = PickerKeys::default();
        keys.take(down(ENTER));
        assert_eq!(keys.take(up(GAMEPAD_A)), Some(None));
        assert_eq!(keys.take(up(ENTER)), Some(Some(PickerInput::Choose)));
    }

    #[test]
    fn a_keyboards_back_works_on_the_press_and_does_not_repeat() {
        for key in [ESCAPE, BACKSPACE] {
            let mut keys = PickerKeys::default();
            assert_eq!(keys.take(down(key)), Some(Some(PickerInput::Back)));
            assert_eq!(keys.take(held(key)), Some(None));
            assert_eq!(keys.take(up(key)), Some(None));
        }
    }

    #[test]
    fn the_pickers_directions_and_bumpers_repeat() {
        let mut keys = PickerKeys::default();
        for press in [down(204), held(204)] {
            let input = PickerInput::Move(Action::Down);
            assert_eq!(keys.take(press), Some(Some(input)));
        }
        for press in [down(LEFT_SHOULDER), held(LEFT_SHOULDER)] {
            assert_eq!(keys.take(press), Some(Some(PickerInput::Page(-1))));
        }
        assert_eq!(keys.take(up(204)), Some(None));
        // A key that means nothing here, and a remote's Back, which comes as the system's.
        assert_eq!(keys.take(down(65)), None);
        assert_eq!(keys.take(down(166)), None);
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

/// What the picker shows. The page keeps its selection and navigation; it is laid out by the B.2 picker geometry.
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
