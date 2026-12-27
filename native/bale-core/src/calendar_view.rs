//! Selection, month windows and picker cells of the Calendar day view (slice 23, docs/rust-port.md).
//! Dates are .NET day numbers (`DateOnly.DayNumber`: 0 is 0001-01-01, a Monday). A result outside
//! `DateOnly`'s years is `None`, where the C# original threw.

use crate::catalog::wire::Date;

pub const STRIP_COUNT: usize = 7;
const STRIP_CENTER: i32 = STRIP_COUNT as i32 / 2;
const PICKER_WEEKS: usize = 6;
/// Of a day that is far off in the strip, or that belongs to another month.
pub const DIM_OPACITY: f64 = 0.35;

/// The first and last day the Calendar can select.
pub const FIRST: i32 = days_before_year(1900);
pub const LAST: i32 = days_before_year(2101) - 1;
/// 9999-12-31, `DateOnly.MaxValue`.
pub const MAX_DAY: i32 = days_before_year(10_000) - 1;

pub const LEVEL_DAYS: i32 = 0;
pub const LEVEL_MONTHS: i32 = 1;
pub const LEVEL_YEARS: i32 = 2;

/// A day of the strip.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StripCell {
    pub opacity: f64,
    pub day: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MonthRange {
    pub start: i32,
    pub end: i32,
}

/// A picker cell without its release mark, which the page has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PickerCell {
    pub day: i32,
    /// Of another month or decade.
    pub dim: bool,
    pub today: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Civil {
    pub year: i32,
    pub month: i32,
    pub day: i32,
}

const fn days_before_year(year: i32) -> i32 {
    let y = year - 1;
    365 * y + y / 4 - y / 100 + y / 400
}

fn days_in_month(year: i32, month: i32) -> i32 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// The date of a day number in `0..=MAX_DAY` (Howard Hinnant's algorithm, years counted from March).
pub fn civil(day_number: i32) -> Civil {
    // 0000-03-01 is 306 days before 0001-01-01.
    let shifted = day_number + 306;
    let era = shifted / 146_097;
    let of_era = shifted % 146_097;
    let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let from_march = (5 * of_year + 2) / 153;
    let month = if from_march < 10 {
        from_march + 3
    } else {
        from_march - 9
    };
    Civil {
        year: year_of_era + era * 400 + i32::from(month <= 2),
        month,
        day: of_year - (153 * from_march + 2) / 5 + 1,
    }
}

/// The day number of the first of a month; `None` outside years 1 to 9999.
fn first_of_month(year: i32, month: i32) -> Option<i32> {
    if !(1..=9999).contains(&year) {
        return None;
    }
    Some(days_before_year(year) + (1..month).map(|m| days_in_month(year, m)).sum::<i32>())
}

/// The number of a date; `None` outside years 1 to 9999.
pub fn day_number(date: Date) -> Option<i32> {
    let first = first_of_month(i32::try_from(date.year).ok()?, date.month.into())?;
    Some(first + i32::from(date.day) - 1)
}

/// The date this many days later; the date itself beyond year 9999.
pub fn date_after(date: Date, days: i64) -> Date {
    let later = || add_days(day_number(date)?, i32::try_from(days).ok()?);
    later().map_or(date, |day| {
        let Civil { year, month, day } = civil(day);
        Date {
            year: i64::from(year),
            month: month as u8,
            day: day as u8,
        }
    })
}

fn add_days(day: i32, count: i32) -> Option<i32> {
    day.checked_add(count)
        .filter(|day| (0..=MAX_DAY).contains(day))
}

/// `DateOnly.AddMonths`: the same day, or the month's last when it is shorter.
fn add_months(day: i32, count: i32) -> Option<i32> {
    let date = civil(day);
    let index = date.year * 12 + date.month - 1 + count;
    let (year, month) = (index.div_euclid(12), index.rem_euclid(12) + 1);
    Some(first_of_month(year, month)? + date.day.min(days_in_month(year, month)) - 1)
}

/// Whether the Calendar can select this day.
pub fn contains(day: i32) -> bool {
    (FIRST..=LAST).contains(&day)
}

pub fn step(day: i32, direction: i32, week: bool) -> Option<i32> {
    let days = if week { STRIP_COUNT as i32 } else { 1 };
    let candidate = add_days(day, direction.signum() * days)?;
    Some(if contains(candidate) { candidate } else { day })
}

/// The days around the selected one, fading towards both ends. Days outside the Calendar's range are included.
pub fn strip(selected: i32) -> Option<[StripCell; STRIP_COUNT]> {
    let mut cells = [StripCell::default(); STRIP_COUNT];
    for (cell, offset) in cells.iter_mut().zip(-STRIP_CENTER..) {
        cell.day = add_days(selected, offset)?;
        cell.opacity = match offset.abs() {
            3 => DIM_OPACITY,
            2 => 0.70,
            _ => 1.0,
        };
    }
    Some(cells)
}

pub fn month(day: i32) -> Option<MonthRange> {
    let start = month_start(day);
    let end = add_months(start, 1)? - 1;
    Some(MonthRange { start, end })
}

fn month_start(day: i32) -> i32 {
    day - civil(day).day + 1
}

/// The selected day's month, then the other months the strip reaches into.
pub fn request_months(selected: i32) -> Option<Vec<i32>> {
    let mut months = vec![month(selected)?.start];
    for cell in strip(selected)? {
        let start = month_start(cell.day);
        if contains(cell.day) && !months.contains(&start) {
            months.push(start);
        }
    }
    Some(months)
}

/// The months to keep loaded: the selected day's and its two neighbours.
pub fn cache_months(selected: i32) -> Option<Vec<i32>> {
    let start = month(selected)?.start;
    let mut months = Vec::with_capacity(3);
    for offset in -1..=1 {
        let neighbour = add_months(start, offset)?;
        if contains(neighbour) {
            months.push(neighbour);
        }
    }
    Some(months)
}

pub fn is_picker_origin(day: i32, origin: i32, level: i32) -> bool {
    let (date, origin) = (civil(day), civil(origin));
    match level {
        LEVEL_MONTHS => date.year == origin.year && date.month == origin.month,
        LEVEL_YEARS => date.year == origin.year,
        _ => false,
    }
}

/// The cell the picker enters on: the one holding the shown date, or the first.
pub fn picker_entry(days: &[i32], shown: i32, level: i32) -> usize {
    let target = civil(shown);
    days.iter()
        .position(|&day| match level {
            LEVEL_DAYS => day == shown,
            LEVEL_MONTHS => civil(day).month == target.month,
            _ => civil(day).year == target.year,
        })
        .unwrap_or(0)
}

/// The selectable cell nearest to `index`, the same column first; `None` when no cell is selectable.
pub fn closest_picker_cell(days: &[i32], index: i32, columns: i32) -> Option<usize> {
    let (index, columns) = (i64::from(index), i64::from(columns));
    let column = index.checked_rem(columns)?;
    (0i64..)
        .zip(days)
        .filter(|&(_, &day)| contains(day))
        .map(|(cell, _)| cell)
        .min_by_key(|&cell| (cell % columns != column, (cell - index).abs()))
        .and_then(|cell| usize::try_from(cell).ok())
}

/// How many cells a picker level has in a row.
pub fn columns(level: i32) -> usize {
    match level {
        LEVEL_DAYS => STRIP_COUNT,
        _ => 3,
    }
}

/// The shown date one picker page on: a month, a year or ten years.
pub fn page(shown: i32, level: i32, direction: i32) -> Option<i32> {
    let months = match level {
        LEVEL_DAYS => 1,
        LEVEL_MONTHS => 12,
        _ => 120,
    };
    let candidate = add_months(shown, direction.signum() * months)?;
    Some(if contains(candidate) {
        candidate
    } else {
        shown
    })
}

pub fn picker(shown: i32, level: i32, today: i32) -> Option<Vec<PickerCell>> {
    let start = month(shown)?.start;
    let date = civil(shown);
    if level == LEVEL_DAYS {
        // Weeks start on Monday, and so do day numbers.
        let monday = start - start % STRIP_COUNT as i32;
        return (0..(PICKER_WEEKS * STRIP_COUNT) as i32)
            .map(|offset| {
                let day = add_days(monday, offset)?;
                Some(PickerCell {
                    day,
                    dim: civil(day).month != date.month,
                    today: day == today,
                })
            })
            .collect();
    }
    if level == LEVEL_MONTHS {
        return (1..=12)
            .map(|month| {
                Some(PickerCell {
                    day: first_of_month(date.year, month)?,
                    dim: false,
                    today: false,
                })
            })
            .collect();
    }
    // The decade with one dimmed year on either side.
    let decade = date.year / 10 * 10;
    (decade - 1..decade + 11)
        .map(|year| {
            Some(PickerCell {
                day: first_of_month(year, date.month)?,
                dim: year < decade || year >= decade + 10,
                today: false,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;

    fn day(year: i32, month: i32, day: i32) -> i32 {
        first_of_month(year, month).unwrap() + day - 1
    }

    #[test]
    fn day_numbers_round_trip_over_every_date() {
        let mut number = 0;
        for year in 1..=9999 {
            for month in 1..=12 {
                assert_eq!(first_of_month(year, month), Some(number));
                for day in [1, days_in_month(year, month)] {
                    assert_eq!(civil(number + day - 1), Civil { year, month, day });
                    let date = Date {
                        year: year.into(),
                        month: month as u8,
                        day: day as u8,
                    };
                    assert_eq!(day_number(date), Some(number + day - 1));
                }
                number += days_in_month(year, month);
            }
        }
        assert_eq!(number - 1, MAX_DAY);
        assert_eq!(MAX_DAY, 3_652_058);
    }

    #[test]
    fn range_ends_stop_selection_but_not_the_strip() {
        assert_eq!((FIRST, LAST), (day(1900, 1, 1), day(2100, 12, 31)));
        assert_eq!(step(FIRST, -1, false), Some(FIRST));
        assert_eq!(step(LAST, 5, true), Some(LAST));
        assert_eq!(step(LAST - 7, 1, true), Some(LAST));
        assert_eq!(strip(FIRST).unwrap()[0].day, day(1899, 12, 29));
        assert_eq!(strip(LAST).unwrap()[6].day, day(2101, 1, 3));
        assert_eq!(request_months(LAST), Some(vec![day(2100, 12, 1)]));
        assert_eq!(
            cache_months(FIRST),
            Some(vec![day(1900, 1, 1), day(1900, 2, 1)])
        );
    }

    #[test]
    fn paging_clamps_to_the_months_last_day() {
        assert_eq!(
            page(day(2028, 1, 31), LEVEL_DAYS, 1),
            Some(day(2028, 2, 29))
        );
        assert_eq!(
            page(day(2028, 2, 29), LEVEL_MONTHS, 1),
            Some(day(2029, 2, 28))
        );
        assert_eq!(
            page(day(2028, 2, 29), LEVEL_YEARS, -1),
            Some(day(2018, 2, 28))
        );
        assert_eq!(page(LAST, LEVEL_DAYS, 1), Some(LAST));
    }

    #[test]
    fn a_date_some_days_later_goes_over_months_and_years() {
        let date = |year, month, day| Date { year, month, day };
        let start = date(2026, 12, 26);
        for (days, later) in [
            (0, start),
            (1, date(2026, 12, 27)),
            (6, date(2027, 1, 1)),
            (429, date(2028, 2, 28)),
            (430, date(2028, 2, 29)),
        ] {
            assert_eq!(date_after(start, days), later, "{days}");
        }
        let last = date(9999, 12, 31);
        for days in [1, i64::MAX] {
            assert_eq!(date_after(last, days), last);
        }
    }

    #[test]
    fn dates_beyond_dotnets_years_are_refused() {
        assert_eq!(step(0, -1, false), None);
        assert_eq!(strip(MAX_DAY), None);
        assert_eq!(month(MAX_DAY), None);
        assert_eq!(page(0, LEVEL_YEARS, -1), None);
        assert_eq!(picker(day(5, 1, 1), LEVEL_YEARS, 0), None);
    }

    #[test]
    fn closest_cell_needs_a_selectable_one() {
        assert_eq!(closest_picker_cell(&[], 0, 7), None);
        assert_eq!(closest_picker_cell(&[LAST + 1], 0, 7), None);
        assert_eq!(closest_picker_cell(&[FIRST], 0, 0), None);
        // Two equally near cells in the column: the earlier one.
        let days = [
            FIRST,
            LAST + 1,
            LAST + 1,
            LAST + 1,
            LAST + 1,
            LAST + 1,
            FIRST,
        ];
        assert_eq!(closest_picker_cell(&days, 3, 3), Some(0));
    }

    /// What the C# this came from answered: around both ends of the Calendar, leap days and short months, and for days in
    /// between.
    #[test]
    fn every_answer_is_the_original_ones() {
        #[derive(Deserialize)]
        struct Case {
            day: i32,
            today: i32,
            /// A day back and on, a week back and on.
            steps: [i32; 4],
            strip: Vec<i32>,
            opacity: Vec<f64>,
            month: [i32; 2],
            request: Vec<i32>,
            cache: Vec<i32>,
            levels: Vec<Level>,
        }
        #[derive(Deserialize)]
        struct Level {
            pages: [i32; 2],
            /// Of the days, only the first.
            cells: Vec<i32>,
            dim: String,
            today: i32,
            origin: String,
            entry: usize,
            /// For the places from -1 to one past the last.
            closest: Vec<usize>,
        }
        let cases = include_str!("../tests/fixtures/calendar-view.json");
        let cases: Vec<Case> = serde_json::from_str(cases).unwrap();
        assert!(cases.len() > 100);
        for case in cases {
            let day = case.day;
            let steps = [(-1, false), (1, false), (-1, true), (1, true)];
            let steps = steps.map(|(way, week)| step(day, way, week).unwrap());
            assert_eq!(steps, case.steps, "{day}");
            let strip = strip(day).unwrap();
            assert_eq!(strip.map(|cell| cell.day)[..], case.strip, "{day}");
            assert_eq!(strip.map(|cell| cell.opacity)[..], case.opacity, "{day}");
            let range = month(day).unwrap();
            assert_eq!([range.start, range.end], case.month, "{day}");
            assert_eq!(request_months(day).unwrap(), case.request, "{day}");
            assert_eq!(cache_months(day).unwrap(), case.cache, "{day}");
            for (number, level) in (LEVEL_DAYS..).zip(case.levels) {
                let at = format!("{day}, level {number}");
                let pages = [-1, 1].map(|way| page(day, number, way).unwrap());
                assert_eq!(pages, level.pages, "{at}");
                let cells = picker(day, number, case.today).unwrap();
                let marks = |mark: fn(&PickerCell) -> bool| -> String {
                    let marks = cells.iter().map(|cell| if mark(cell) { '1' } else { '0' });
                    marks.collect()
                };
                let days: Vec<_> = cells.iter().map(|cell| cell.day).collect();
                let expected = match level.cells[..] {
                    [first] => (first..first + 42).collect(),
                    _ => level.cells,
                };
                assert_eq!(days, expected, "{at}");
                assert_eq!(marks(|cell| cell.dim), level.dim, "{at}");
                let today = cells.iter().position(|cell| cell.today);
                assert_eq!(today, usize::try_from(level.today).ok(), "{at}");
                let origin = days.iter().map(|cell| is_picker_origin(*cell, day, number));
                let origin: String = origin.map(|is| if is { '1' } else { '0' }).collect();
                assert_eq!(origin, level.origin, "{at}");
                assert_eq!(picker_entry(&days, day, number), level.entry, "{at}");
                let closest = |place| closest_picker_cell(&days, place, columns(number) as i32);
                let closest: Vec<_> = (-1..=days.len() as i32).filter_map(closest).collect();
                assert_eq!(closest, level.closest, "{at}");
            }
        }
    }
}
