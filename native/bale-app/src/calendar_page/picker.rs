//! The month picker's navigation: days, months or years, with the title buttons over them and Today under them. It says
//! what a key does; the page draws it, reads the months its days are marked from and takes the day that is chosen.

use bale_core::calendar_view::{self as view, PickerCell};
use ui::calendar::{PickerFocus, PickerLevel};
use ui::calendar_content::PickerInput;
use ui::input::Action;

/// A title button over the cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Title {
    Month,
    Year,
}

/// What came of a key.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Nothing,
    /// Focus moved.
    Moved,
    /// Other cells.
    Turned,
    /// This day was chosen.
    Day(i32),
    /// Back out of the picker.
    Close,
}

pub struct Picker {
    pub level: PickerLevel,
    /// A day of the month, the year or the decade on show.
    pub shown: i32,
    /// Where this level was opened from: that month or year is marked.
    pub origin: i32,
    /// The levels to go back to.
    left: Vec<(PickerLevel, i32, i32)>,
    today: i32,
    is_year_first: bool,
    pub titles: Vec<Title>,
    pub cells: Vec<PickerCell>,
    pub focus: PickerFocus,
}

impl Picker {
    /// On the days of the month of `day`, with focus on that day.
    pub fn new(day: i32, today: i32, is_year_first: bool) -> Self {
        let mut picker = Self {
            level: PickerLevel::Days,
            shown: day,
            origin: day,
            left: Vec::new(),
            today,
            is_year_first,
            titles: Vec::new(),
            cells: Vec::new(),
            focus: PickerFocus::Today,
        };
        picker.turn(None);
        picker
    }

    pub fn take(&mut self, input: PickerInput) -> Outcome {
        match input {
            PickerInput::Move(Action::Left) => self.sideways(-1),
            PickerInput::Move(Action::Right) => self.sideways(1),
            PickerInput::Move(Action::Up) => self.up(),
            PickerInput::Move(Action::Down) => self.down(),
            PickerInput::Move(Action::Select) | PickerInput::Choose => self.choose(),
            PickerInput::Move(Action::Back) | PickerInput::Back => self.back(),
            PickerInput::Page(way) => self.page(way),
        }
    }

    pub fn is_origin(&self, cell: &PickerCell) -> bool {
        view::is_picker_origin(cell.day, self.origin, number(self.level))
    }

    /// The cells of what is shown now, with focus on the selectable one closest to `hint`, else to the shown day.
    fn turn(&mut self, hint: Option<usize>) -> Outcome {
        self.titles = match self.level {
            PickerLevel::Days => vec![Title::Month, Title::Year],
            PickerLevel::Months => vec![Title::Year],
            PickerLevel::Years => Vec::new(),
        };
        if self.is_year_first {
            self.titles.reverse();
        }
        let cells = view::picker(self.shown, number(self.level), self.today);
        self.cells = cells.unwrap_or_default();
        self.focus = self.closest(hint.unwrap_or_else(|| self.entry()));
        Outcome::Turned
    }

    fn days(&self) -> Vec<i32> {
        self.cells.iter().map(|cell| cell.day).collect()
    }

    fn columns(&self) -> usize {
        view::columns(number(self.level))
    }

    /// The cell of the shown day, month or year.
    fn entry(&self) -> usize {
        view::picker_entry(&self.days(), self.shown, number(self.level))
    }

    fn closest(&self, index: usize) -> PickerFocus {
        let found = view::closest_picker_cell(&self.days(), index as i32, self.columns() as i32);
        PickerFocus::Cell(found.unwrap_or_default())
    }

    fn go(&mut self, focus: PickerFocus) -> Outcome {
        self.focus = focus;
        Outcome::Moved
    }

    /// A day the Calendar can't select is not entered.
    fn go_to_cell(&mut self, index: usize) -> Outcome {
        match self.cells.get(index) {
            Some(cell) if view::contains(cell.day) => self.go(PickerFocus::Cell(index)),
            _ => Outcome::Nothing,
        }
    }

    fn sideways(&mut self, way: i32) -> Outcome {
        let next = |index: usize| index.checked_add_signed(way as isize);
        match self.focus {
            PickerFocus::Title(title) => match next(title) {
                Some(title) if title < self.titles.len() => self.go(PickerFocus::Title(title)),
                _ => Outcome::Nothing,
            },
            PickerFocus::Cell(index) => {
                let columns = self.columns();
                let row = |cell: usize| cell / columns;
                match next(index).filter(|cell| *cell < self.cells.len()) {
                    Some(cell) if row(cell) == row(index) => self.go_to_cell(cell),
                    // Past the end of a row: the month, year or decade before or after.
                    _ => self.page(way),
                }
            }
            PickerFocus::Today => Outcome::Nothing,
        }
    }

    fn up(&mut self) -> Outcome {
        let columns = self.columns();
        match self.focus {
            PickerFocus::Title(_) => Outcome::Nothing,
            PickerFocus::Today => {
                let below = self.cells.len().saturating_sub(columns);
                let cell = self.closest(below);
                self.go(cell)
            }
            PickerFocus::Cell(index) => match index.checked_sub(columns) {
                Some(cell) => self.go_to_cell(cell),
                // The title above: the last one from the right half of the row.
                None => match self.titles.len().checked_sub(1) {
                    Some(last) => {
                        let is_right = index * 2 > columns;
                        self.go(PickerFocus::Title(if is_right { last } else { 0 }))
                    }
                    None => Outcome::Nothing,
                },
            },
        }
    }

    fn down(&mut self) -> Outcome {
        let columns = self.columns();
        match self.focus {
            PickerFocus::Title(_) => {
                let cell = self.closest(self.entry() % columns);
                self.go(cell)
            }
            PickerFocus::Cell(index) if index + columns >= self.cells.len() => {
                self.go(PickerFocus::Today)
            }
            PickerFocus::Cell(index) => self.go_to_cell(index + columns),
            PickerFocus::Today => Outcome::Nothing,
        }
    }

    /// The month, year or ten years before or after. Focus keeps its cell; from a button it goes to the shown day's.
    fn page(&mut self, way: i32) -> Outcome {
        let next = view::page(self.shown, number(self.level), way);
        let Some(next) = next.filter(|next| *next != self.shown) else {
            return Outcome::Nothing;
        };
        self.shown = next;
        let hint = match self.focus {
            PickerFocus::Cell(index) => Some(index),
            _ => None,
        };
        self.turn(hint)
    }

    /// The focused title opens its level, a cell is chosen, Today is today.
    fn choose(&mut self) -> Outcome {
        match self.focus {
            PickerFocus::Title(title) => {
                let level = match self.titles[title] {
                    Title::Month => PickerLevel::Months,
                    Title::Year => PickerLevel::Years,
                };
                self.left.push((self.level, self.shown, self.origin));
                self.origin = self.shown;
                self.level = level;
                self.turn(None)
            }
            PickerFocus::Cell(index) => match self.cells.get(index).map(|cell| cell.day) {
                Some(day) if view::contains(day) => self.choose_cell(day),
                _ => Outcome::Nothing,
            },
            PickerFocus::Today => Outcome::Day(self.today),
        }
    }

    /// A day is what the viewer came for; a month or a year shows its days.
    fn choose_cell(&mut self, day: i32) -> Outcome {
        if self.level == PickerLevel::Days {
            return Outcome::Day(day);
        }
        self.left.clear();
        self.shown = day;
        self.origin = day;
        self.level = PickerLevel::Days;
        self.turn(None)
    }

    /// To the level this one was opened from; out of the picker from the days.
    fn back(&mut self) -> Outcome {
        if self.level == PickerLevel::Days {
            return Outcome::Close;
        }
        let Some(left) = self.left.pop() else {
            return Outcome::Close;
        };
        (self.level, self.shown, self.origin) = left;
        self.turn(None)
    }
}

/// bale-core's number of a level.
fn number(level: PickerLevel) -> i32 {
    match level {
        PickerLevel::Days => view::LEVEL_DAYS,
        PickerLevel::Months => view::LEVEL_MONTHS,
        PickerLevel::Years => view::LEVEL_YEARS,
    }
}
