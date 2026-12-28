//! What a time zone does in one year, as .NET 11 works it out (`TimeZoneInfo.CacheTransitionsForYear`, for the rules that
//! Windows has). A year of UTC has a bit of another local year at one end, which is why its neighbours count too.

use super::rules::{Rule, first_of};
use super::{DAY, TimeZone};
use crate::calendar_view::civil;

/// 1970-01-01 as a day number of `calendar_view`.
const UNIX_DAY: i64 = 719_162;

/// A stretch of time with one offset. In Unix milliseconds, without its end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    from: i64,
    until: i64,
    /// Beside the zone's own, in minutes.
    pub offset: i64,
    /// Daylight saving time is on.
    pub is_on: bool,
}

impl Span {
    pub fn has(&self, moment: i64) -> bool {
        (self.from..self.until).contains(&moment)
    }
}

/// Unix milliseconds. Before the year 1 and after the year 9999 it is one of these two.
pub fn year_of(moment: i64) -> i64 {
    let day = moment.div_euclid(DAY) + UNIX_DAY;
    let day = day.clamp(0, i64::from(crate::calendar_view::MAX_DAY));
    i32::try_from(day).map_or(1, |day| i64::from(civil(day).year))
}

/// The first moment of a year, by any clock.
fn new_year(year: i64) -> i64 {
    first_of(year, 1) * DAY
}

/// Stretches in the order of time. Two that are the same but for their time are one.
#[derive(Default)]
struct Spans(Vec<Span>);

impl Spans {
    fn add(&mut self, from: i64, until: i64, (offset, is_on): (i64, bool)) {
        match self.0.last_mut() {
            Some(last) if (last.offset, last.is_on) == (offset, is_on) => last.until = until,
            _ => self.0.push(Span {
                from,
                until,
                offset,
                is_on,
            }),
        }
    }

    /// The same, if there is anything between the two.
    fn fill(&mut self, from: i64, until: i64, what: (i64, bool)) {
        if from < until {
            self.add(from, until, what);
        }
    }
}

/// Without a rule: the zone's own offset.
const PLAIN: (i64, bool) = (0, false);

impl Rule {
    fn off(&self) -> (i64, bool) {
        (self.base_delta, false)
    }

    fn on(&self) -> (i64, bool) {
        (self.full_delta(), self.has_daylight())
    }
}

impl TimeZone {
    pub(super) fn rule_of(&self, year: i64) -> Option<&Rule> {
        self.rules.iter().find(|rule| rule.is_for(year))
    }

    /// Empty: nothing but the zone's own offset.
    pub(super) fn spans(&self, year: i64) -> Vec<Span> {
        let Some(rule) = self.rule_of(year) else {
            return Vec::new();
        };
        let mut spans = Spans::default();
        let (start, end) = (rule.start_of(year), rule.end_of(year));
        // South of the equator the year begins and ends in daylight saving time.
        let is_split = start >= end;
        let starts_on = is_split || rule.starts_on();
        let ends_on = is_split || rule.ends_on();
        let begins = self.utc(rule, starts_on, new_year(year));
        let ends = self.utc(rule, ends_on, new_year(year + 1));
        let on = self.utc(rule, rule.starts_on(), start);
        let off = self.utc(rule, true, end);

        if is_split {
            if begins > new_year(year) {
                self.year_before_split(&mut spans, year, begins);
            }
            spans.add(begins, off, rule.on());
            spans.add(off, on, rule.off());
            spans.add(on, ends, rule.on());
        } else {
            if on > new_year(year) || start > new_year(year) {
                self.year_before(&mut spans, year, begins);
                spans.fill(begins, on, rule.off());
            }
            spans.add(on, off, rule.on());
            spans.fill(off, ends, rule.off());
        }
        if ends < new_year(year + 1) {
            self.year_after(&mut spans, year, ends);
        }
        spans.0
    }

    fn utc(&self, rule: &Rule, is_on: bool, local: i64) -> i64 {
        let delta = if is_on {
            rule.full_delta()
        } else {
            rule.base_delta
        };
        Rule::utc(self.base, delta, local)
    }

    /// Up to `begins`, where the local year does.
    fn year_before(&self, spans: &mut Spans, year: i64, begins: i64) {
        let Some(rule) = self.rule_of(year - 1) else {
            return spans.fill(new_year(year - 1), begins, PLAIN);
        };
        let (start, end) = (rule.start_of(year - 1), rule.end_of(year - 1));
        let on = self.utc(rule, false, start);
        if start < end {
            let off = self.utc(rule, true, end);
            spans.add(on, off, rule.on());
            spans.fill(off, begins, rule.off());
        } else {
            spans.add(on, begins, rule.on());
        }
    }

    /// The same for a year that begins in daylight saving time.
    fn year_before_split(&self, spans: &mut Spans, year: i64, begins: i64) {
        let Some(rule) = self.rule_of(year - 1) else {
            return spans.fill(new_year(year), begins, PLAIN);
        };
        let (start, end) = (rule.start_of(year - 1), rule.end_of(year - 1));
        let on = self.utc(rule, rule.starts_on(), start);
        let off = self.utc(rule, true, end);
        if start >= end {
            spans.fill(on, begins, rule.on());
        } else if off < begins {
            spans.add(off, begins, rule.off());
        } else {
            spans.add(on, off, rule.on());
        }
    }

    /// From `ends` on, where the local year does.
    fn year_after(&self, spans: &mut Spans, year: i64, ends: i64) {
        let Some(rule) = self.rule_of(year + 1) else {
            return spans.add(ends, new_year(year + 1), PLAIN);
        };
        let (start, end) = (rule.start_of(year + 1), rule.end_of(year + 1));
        let on = self.utc(rule, rule.starts_on(), start);
        let off = self.utc(rule, true, end);
        if start < end {
            spans.fill(ends, on, rule.off());
            spans.add(on, off, rule.on());
        } else {
            spans.fill(ends, off, rule.on());
        }
    }
}
