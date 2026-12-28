//! The viewer's time zone, by the rules that Windows has for it. .NET did this until Bale's pages asked Windows themselves,
//! and everybody is to see the same times as before, so what follows from the rules is worked out as .NET 11 does it, year by
//! year ([`years`]).

mod rules;
mod server_time;
#[cfg(test)]
mod tests;
mod windows;
mod years;

use self::rules::Rule;
pub use self::windows::{LocalZone, Registry, SwitchDate, YearRules, ZoneEntry, ZoneRule};
use crate::calendar_calls::Offsets;
use crate::catalog::wire::Date;

const SECOND: i64 = 1000;
const MINUTE: i64 = 60 * SECOND;
const DAY: i64 = 24 * 60 * MINUTE;

/// The days that the Calendar has (`calendar_view`).
const FIRST_DAY: Date = Date {
    year: 1900,
    month: 1,
    day: 1,
};
const LAST_DAY: Date = Date {
    year: 2100,
    month: 12,
    day: 31,
};

#[derive(Clone, Debug, PartialEq)]
pub struct TimeZone {
    /// Windows' name of it, which is no text for the viewer.
    pub id: String,
    /// How far it is ahead of UTC without any rule, in minutes.
    base: i64,
    /// In the order of their years.
    rules: Vec<Rule>,
}

impl TimeZone {
    /// How far it is ahead of UTC, in minutes, at a moment in Unix milliseconds.
    pub fn offset_at(&self, moment: i64) -> i64 {
        let spans = self.spans(years::year_of(moment));
        self.offset_in(&spans, moment)
    }

    fn offset_in(&self, spans: &[years::Span], moment: i64) -> i64 {
        let span = spans.iter().find(|span| span.has(moment));
        self.base + span.map_or(0, |span| span.offset)
    }

    /// The day it is there at a moment in Unix milliseconds, counted from 1970-01-01.
    pub fn day_at(&self, moment: i64) -> i64 {
        (moment + self.offset_at(moment) * MINUTE).div_euclid(DAY)
    }

    /// The moment in Unix milliseconds at which a day begins there. When its first hour comes twice, the second one counts;
    /// when it is left out, the time that would have been.
    pub fn midnight(&self, day: i64) -> i64 {
        self.at_local(day * DAY)
    }

    /// The same for any time that the clock shows there, in milliseconds since 1970.
    fn at_local(&self, local: i64) -> i64 {
        let year = years::year_of(local);
        let spans = self.spans(year);
        let is_in = |span: &years::Span| span.has(local - (self.base + span.offset) * MINUTE);
        let offset = match spans.iter().position(is_in) {
            Some(at) => {
                let next = spans
                    .get(at + 1)
                    .filter(|next| spans[at].is_on && is_in(next));
                next.unwrap_or(&spans[at]).offset
            }
            None => self.rule_of(year).map_or(0, |rule| rule.base_delta),
        };
        local - (self.base + offset) * MINUTE
    }

    /// All its offsets from UTC for the days that the Calendar has, and some days on either side: a release belongs to a day of
    /// the viewer's, but its instant is in UTC.
    pub fn offsets(&self) -> Offsets {
        self.offsets_between(FIRST_DAY.days() - 2, LAST_DAY.days() + 3)
    }

    /// No time zone changes its offset twice in a week, so one look a week finds every change.
    fn offsets_between(&self, first: i64, last: i64) -> Offsets {
        const STEP: i64 = 7 * DAY / SECOND;
        let mut known = (i64::MIN, Vec::new());
        let mut at = |seconds: i64| {
            let moment = seconds * SECOND;
            let year = years::year_of(moment);
            if known.0 != year {
                known = (year, self.spans(year));
            }
            self.offset_in(&known.1, moment)
        };
        let (first, last) = (first * DAY / SECOND, last * DAY / SECOND);
        let mut offset = at(first);
        let mut from = first;
        let mut offsets = vec![(first, offset)];
        let mut week = first;
        while week < last {
            while at(week + STEP) != offset {
                let (mut before, mut after) = (week.max(from), week + STEP);
                while after - before > 1 {
                    let middle = (before + after) / 2;
                    if at(middle) == offset {
                        before = middle;
                    } else {
                        after = middle;
                    }
                }
                (from, offset) = (after, at(after));
                offsets.push((from, offset));
            }
            week += STEP;
        }
        Offsets::new(offsets)
    }
}
