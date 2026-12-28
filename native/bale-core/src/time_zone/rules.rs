//! What a time zone does in the years that a rule is for.

use super::{DAY, MINUTE, SECOND};
use crate::catalog::wire::Date;

/// When daylight saving time begins or ends in any year, on the clock that counts until then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Switch {
    pub month: u8,
    pub on: On,
    /// Milliseconds since midnight.
    pub time: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum On {
    /// Of the month, or its last one if that is earlier.
    Day(u8),
    /// The first to the fourth of these days in the month, or the last one: 5.
    Weekday { week: u8, day: u8 },
}

impl Switch {
    /// In milliseconds since 1970, by the local clock.
    pub fn moment(&self, year: i64) -> i64 {
        let first = first_of(year, self.month);
        let length = month_length(year, self.month);
        let weekday = |days: i64| (days + 4).rem_euclid(7);
        let day = match self.on {
            On::Day(day) => first + i64::from(day).min(length) - 1,
            On::Weekday { week, day } if week <= 4 => {
                let to_first = (i64::from(day) - weekday(first)).rem_euclid(7);
                first + to_first + 7 * (i64::from(week) - 1)
            }
            On::Weekday { day, .. } => {
                let last = first + length - 1;
                last - (weekday(last) - i64::from(day)).rem_euclid(7)
            }
        };
        day * DAY + self.time
    }

    /// Windows' way to say that a year begins or ends in daylight saving time. A weekday in January counts as well.
    fn is_new_year(&self) -> bool {
        self.month == 1 && matches!(self.on, On::Day(1) | On::Weekday { .. }) && self.time < SECOND
    }
}

/// From the first day of one year to the last day of another.
#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub first_year: i64,
    pub last_year: i64,
    /// Beside the zone's own offset, in minutes.
    pub base_delta: i64,
    /// What daylight saving time adds to that.
    pub daylight_delta: i64,
    pub start: Switch,
    pub end: Switch,
}

impl Rule {
    pub fn is_for(&self, year: i64) -> bool {
        (self.first_year..=self.last_year).contains(&year)
    }

    pub fn starts_on(&self) -> bool {
        self.start.is_new_year()
    }

    pub fn ends_on(&self) -> bool {
        self.end.is_new_year()
    }

    /// When daylight saving time begins and ends in a year, by the local clock.
    pub fn start_of(&self, year: i64) -> i64 {
        if self.starts_on() {
            first_of(year, 1) * DAY
        } else {
            self.start.moment(year)
        }
    }

    pub fn end_of(&self, year: i64) -> i64 {
        if self.ends_on() {
            first_of(year + 1, 1) * DAY
        } else {
            self.end.moment(year)
        }
    }

    /// Beside the zone's own offset, while daylight saving time is on.
    pub fn full_delta(&self) -> i64 {
        self.base_delta + self.daylight_delta
    }

    /// It has daylight saving time, and isn't only there for another offset.
    pub fn has_daylight(&self) -> bool {
        self.daylight_delta != 0 || self.start.time != 0 || self.end.time != 1
    }

    /// `delta`: beside the zone's offset `base`.
    pub fn utc(base: i64, delta: i64, local: i64) -> i64 {
        local - (base + delta) * MINUTE
    }
}

/// Days since 1970.
pub fn first_of(year: i64, month: u8) -> i64 {
    let day = 1;
    Date { year, month, day }.days()
}

fn month_length(year: i64, month: u8) -> i64 {
    let next = if month == 12 {
        first_of(year + 1, 1)
    } else {
        first_of(year, month + 1)
    };
    next - first_of(year, month)
}
