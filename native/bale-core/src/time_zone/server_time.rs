//! A moment as a server writes it, read as .NET reads one from JSON (`Utf8JsonReader.TryGetDateTimeOffset`).

use super::{DAY, MINUTE, SECOND, TimeZone};
use crate::catalog::wire::Date;

const DATE: usize = "2026-01-31".len();
/// More digits of a second than these are no time.
const MOST_DIGITS: usize = 16;
/// A clock can be this many minutes from UTC.
const FARTHEST: i64 = 14 * 60;

impl TimeZone {
    /// In Unix milliseconds. A time that doesn't say how far it is from UTC is this zone's. None: it is no time.
    pub fn moment(&self, text: &str) -> Option<i64> {
        let text = text.trim();
        let (date, time) = text.split_at_checked(DATE)?;
        let day = Date::parse(date)?.0.days();
        let (time, offset) = if time.is_empty() {
            (0, None)
        } else {
            time_and_offset(time)?
        };
        let local = day * DAY + time;
        let moment = match offset {
            Some(minutes) => local - minutes * MINUTE,
            None => self.at_local(local),
        };
        let (first, last) = (year(1) * DAY, year(10_000) * DAY);
        (first..last)
            .contains(&local)
            .then_some(moment)
            .filter(|at| (first..last).contains(at))
    }
}

/// "T12:30", with seconds, a part of a second and an offset behind it or not. In milliseconds and minutes.
fn time_and_offset(text: &str) -> Option<(i64, Option<i64>)> {
    let (clock, rest) = text.strip_prefix('T')?.split_at_checked("12:30".len())?;
    let (hour, minute) = hours_and_minutes(clock)?;
    let (second, fraction, rest) = match rest.strip_prefix(':') {
        Some(rest) => seconds(rest)?,
        None => (0, "", rest),
    };
    // Ticks of 100 ns are the finest that .NET knows.
    let has_fraction = fraction.bytes().take(7).any(|digit| digit != b'0');
    // Hour 24 is the end of the day.
    let is_end = hour == 24 && minute == 0 && second == 0 && !has_fraction;
    if (hour > 23 && !is_end) || second > 59 {
        return None;
    }
    let milliseconds = number(&format!("{fraction:0<3}")[..3])?;
    let time = (hour * 60 + minute) * MINUTE + second * SECOND + milliseconds;
    Some((time, offset(rest)?))
}

/// "30.25Z": the seconds, the digits behind the point, and what follows.
fn seconds(text: &str) -> Option<(i64, &str, &str)> {
    let (second, rest) = text.split_at_checked(2)?;
    let second = number(second)?;
    let Some(fraction) = rest.strip_prefix('.').filter(|rest| !rest.is_empty()) else {
        return Some((second, "", rest));
    };
    let is_digit = |byte: &u8| byte.is_ascii_digit();
    let digits = fraction
        .bytes()
        .take(MOST_DIGITS)
        .take_while(is_digit)
        .count();
    let (digits, rest) = fraction.split_at(digits);
    Some((second, digits, rest))
}

/// "Z", "+02", "-05:30" or nothing. None: it is something else.
fn offset(text: &str) -> Option<Option<i64>> {
    if text.is_empty() {
        return Some(None);
    }
    if text == "Z" {
        return Some(Some(0));
    }
    let (sign, offset) = text.split_at_checked(1)?;
    let sign = match sign {
        "+" => 1,
        "-" => -1,
        _ => return None,
    };
    let minutes = match offset.len() {
        2 => number(offset)? * 60,
        _ => {
            let (hours, minutes) = hours_and_minutes(offset)?;
            hours * 60 + minutes
        }
    };
    (minutes <= FARTHEST).then_some(Some(sign * minutes))
}

/// "12:30". An hour can be any number here.
fn hours_and_minutes(text: &str) -> Option<(i64, i64)> {
    let (hours, minutes) = text.split_once(':')?;
    let are_two = hours.len() == 2 && minutes.len() == 2;
    let (hours, minutes) = (number(hours)?, number(minutes)?);
    (are_two && minutes < 60).then_some((hours, minutes))
}

/// Nothing but digits.
fn number(text: &str) -> Option<i64> {
    let is_number = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    is_number.then(|| text.parse().ok())?
}

fn year(year: i64) -> i64 {
    super::rules::first_of(year, 1)
}
