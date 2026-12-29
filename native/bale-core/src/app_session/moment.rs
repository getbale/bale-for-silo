//! Moments as the saved list holds them: the text that .NET writes for a `DateTimeOffset`, in which
//! earlier versions of Bale left their lists.

use crate::calendar_view::{self, Civil};
use crate::catalog::wire::Date;

const DAY: i64 = 24 * 60 * 60 * 1000;

/// 1970-01-01 as a day number of calendar_view.rs.
fn first_day() -> Option<i64> {
    let day = Date {
        year: 1970,
        month: 1,
        day: 1,
    };
    calendar_view::day_number(day).map(i64::from)
}

/// The text of a moment in Unix milliseconds; None: it is outside the years that .NET knows.
pub fn text(milliseconds: i64) -> Option<String> {
    let day = i32::try_from(first_day()? + milliseconds.div_euclid(DAY)).ok()?;
    if !(0..=calendar_view::MAX_DAY).contains(&day) {
        return None;
    }
    let Civil { year, month, day } = calendar_view::civil(day);
    let of_day = milliseconds.rem_euclid(DAY);
    let (seconds, rest) = (of_day / 1000, of_day % 1000);
    let (hour, minute, second) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    // .NET leaves out the zeros at the end.
    let fraction = match rest {
        0 => String::new(),
        rest => format!(".{rest:03}").trim_end_matches('0').to_owned(),
    };
    Some(format!(
        "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}{fraction}+00:00"
    ))
}

/// The moment in Unix milliseconds, without what is finer. None: it isn't one that .NET wrote.
pub fn milliseconds(text: &str) -> Option<i64> {
    let (date, time) = text.split_once('T')?;
    let (time, offset) = split_offset(time)?;
    let (time, fraction) = time.split_once('.').unwrap_or((time, "0"));
    let [year, month, day] = numbers(date, '-')?;
    let [hour, minute, second] = numbers(time, ':')?;
    if !is_digits(fraction) || hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let day = date_of(year, month, day)?;
    let of_second = format!("{fraction:0<3}").get(..3)?.parse::<i64>().ok()?;
    let seconds = hour * 3600 + minute * 60 + second - offset * 60;
    Some((day - first_day()?) * DAY + seconds * 1000 + of_second)
}

/// The time, and how many minutes it is ahead of UTC.
fn split_offset(time: &str) -> Option<(&str, i64)> {
    if let Some(time) = time.strip_suffix('Z') {
        return Some((time, 0));
    }
    let at = time.rfind(['+', '-'])?;
    let (time, offset) = time.split_at(at);
    let (sign, offset) = offset.split_at(1);
    let [hours, minutes] = numbers(offset, ':')?;
    let ahead = hours * 60 + minutes;
    (hours <= 14 && minutes <= 59).then_some((time, if sign == "-" { -ahead } else { ahead }))
}

fn date_of(year: i64, month: i64, day: i64) -> Option<i64> {
    let date = Date {
        year,
        month: u8::try_from(month).ok().filter(|m| (1..=12).contains(m))?,
        day: u8::try_from(day).ok().filter(|d| (1..=31).contains(d))?,
    };
    let number = calendar_view::day_number(date)?;
    // A day that its month doesn't have is one of the next month.
    (i64::from(calendar_view::civil(number).month) == month).then_some(i64::from(number))
}

fn numbers<const N: usize>(text: &str, between: char) -> Option<[i64; N]> {
    let mut numbers = [0; N];
    let mut parts = text.split(between);
    for number in &mut numbers {
        *number = parts.next().filter(|part| is_digits(part))?.parse().ok()?;
    }
    parts.next().is_none().then_some(numbers)
}

fn is_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moment_is_written_as_dotnet_writes_it() {
        assert_eq!(text(0).as_deref(), Some("1970-01-01T00:00:00+00:00"));
        assert_eq!(
            text(1_798_329_600_120).as_deref(),
            Some("2026-12-27T00:00:00.12+00:00")
        );
        assert_eq!(text(-1).as_deref(), Some("1969-12-31T23:59:59.999+00:00"));
        assert_eq!(
            text(253_402_300_799_999).as_deref(),
            Some("9999-12-31T23:59:59.999+00:00")
        );
        assert_eq!(text(253_402_300_800_000), None);
        assert_eq!(text(i64::MIN), None);
    }

    #[test]
    fn a_moment_is_read_as_dotnet_wrote_it() {
        for moment in [0, 1, 1_798_329_600_120, 951_782_399_000] {
            let written = text(moment).unwrap_or_default();
            assert_eq!(milliseconds(&written), Some(moment), "{written}");
        }
        // Older versions wrote the seven digits that .NET keeps, and any offset is allowed.
        assert_eq!(
            milliseconds("2026-12-27T00:00:00.1234567+00:00"),
            Some(1_798_329_600_123)
        );
        assert_eq!(
            milliseconds("2026-12-27T01:30:00+01:30"),
            Some(1_798_329_600_000)
        );
        assert_eq!(
            milliseconds("2026-12-26T16:00:00-08:00"),
            Some(1_798_329_600_000)
        );
        assert_eq!(
            milliseconds("2026-12-27T00:00:00Z"),
            Some(1_798_329_600_000)
        );
    }

    #[test]
    fn what_is_no_moment_is_none() {
        for text in [
            "",
            "soon",
            "2026-12-27",
            "2026-02-29T00:00:00Z",
            "2026-13-01T00:00:00Z",
            "2026-12-27T24:00:00Z",
            "2026-12-27T00:00:00",
            "2026-12-27T00:00:00.x+00:00",
            "2026-12-27T00:00:00+15:00",
        ] {
            assert_eq!(milliseconds(text), None, "{text}");
        }
    }
}
