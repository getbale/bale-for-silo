//! When a release airs, as the viewer's clock shows it (CalendarTimeFormatter.kt; in C#: `CalendarFeedReference.DisplayAirTime`).

use serde::Deserialize;

use crate::catalog::wire::Moment;
use crate::dotnet::is_blank;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AirTime {
    Clock {
        hour: u32,
        minute: u32,
    },
    /// The server's own words, which are no time of day.
    Text(String),
}

/// The offsets from UTC of the viewer's time zone, as `[unix seconds, minutes]` in ascending order: each holds from its
/// time on, the first one also before it.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Offsets(Vec<(i64, i64)>);

impl Offsets {
    pub fn new(offsets: Vec<(i64, i64)>) -> Self {
        Self(offsets)
    }

    #[cfg(test)]
    pub fn list(&self) -> &[(i64, i64)] {
        &self.0
    }

    fn at(&self, seconds: i64) -> i64 {
        let started = self.0.partition_point(|(from, _)| *from <= seconds);
        let current = self.0.get(started.saturating_sub(1));
        current.map_or(0, |(_, minutes)| *minutes)
    }
}

impl AirTime {
    /// The instant counts before the network's wall clock, which stays as it is: its zone may be unknown. A wall clock
    /// at "00:00" says no more than the date (legacy servers), so it is no time.
    pub fn of(at: Option<Moment>, wall_clock: Option<&str>, offsets: &Offsets) -> Option<Self> {
        match at {
            Some(Moment::Instant(seconds)) => {
                let local = seconds + offsets.at(seconds) * 60;
                let minute = (local.div_euclid(60)).rem_euclid(1440) as u32;
                Some(Self::Clock {
                    hour: minute / 60,
                    minute: minute % 60,
                })
            }
            Some(Moment::Local { hour, minute }) => Some(Self::Clock { hour, minute }),
            None => {
                let text = wall_clock.filter(|text| !is_blank(Some(text)) && *text != "00:00")?;
                Some(match time_of_day(text) {
                    Some((hour, minute)) => Self::Clock { hour, minute },
                    None => Self::Text(text.to_owned()),
                })
            }
        }
    }
}

/// `TimeOnly.TryParse` with the invariant culture: `20:00`, `8:00:30.5 PM`, `8 pm`, with spaces around each part, and
/// since .NET 11 `24:00` as midnight. It also takes seconds with a dot and nothing before or after it (`8:00:30.`), which
/// no server writes.
fn time_of_day(text: &str) -> Option<(u32, u32)> {
    let text = text.trim();
    let (clock, afternoon) = match text
        .len()
        .checked_sub(2)
        .filter(|at| text.is_char_boundary(*at))
    {
        Some(at) if text[at..].eq_ignore_ascii_case("AM") => (&text[..at], Some(false)),
        Some(at) if text[at..].eq_ignore_ascii_case("PM") => (&text[..at], Some(true)),
        _ => (text, None),
    };
    let mut parts = clock.split(':').map(str::trim);
    let hour = two_digits(parts.next()?)?;
    let (minute, second) = (parts.next(), parts.next());
    if parts.next().is_some() || (minute.is_none() && afternoon.is_none()) {
        return None;
    }
    let minute = minute.map_or(Some(0), two_digits)?;
    let second = second.unwrap_or("0");
    let (second, fraction) = second.split_once('.').unwrap_or((second, "0"));
    let second = two_digits(second)?;
    if fraction.is_empty() || !fraction.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let on_the_hour = minute == 0 && second == 0 && fraction.bytes().all(|b| b == b'0');
    let hour = match afternoon {
        Some(false) if hour > 12 => return None,
        Some(false) => hour % 12,
        Some(true) if hour < 12 => hour + 12,
        None if hour == 24 && on_the_hour => 0,
        _ => hour,
    };
    (hour < 24 && minute < 60 && second < 60).then_some((hour, minute))
}

/// One or two digits.
fn two_digits(text: &str) -> Option<u32> {
    let digits = matches!(text.len(), 1 | 2) && text.bytes().all(|b| b.is_ascii_digit());
    digits.then(|| text.parse().ok())?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clock(hour: u32, minute: u32) -> Option<AirTime> {
        Some(AirTime::Clock { hour, minute })
    }

    #[test]
    fn an_instant_takes_the_offset_of_its_own_time() {
        // Three hours behind before 1000, two from then on.
        let offsets = Offsets(vec![(-5000, -180), (1000, -120)]);
        for (seconds, expected) in [
            (-86_400, clock(21, 0)),
            (999, clock(21, 16)),
            (1000, clock(22, 16)),
            (90_000, clock(23, 0)),
        ] {
            let at = Some(Moment::Instant(seconds));
            assert_eq!(AirTime::of(at, Some("08:00"), &offsets), expected);
        }
        let local = Moment::Local { hour: 0, minute: 0 };
        assert_eq!(AirTime::of(Some(local), None, &offsets), clock(0, 0));
        // Without any offset the time is UTC.
        let at = Some(Moment::Instant(3600));
        assert_eq!(AirTime::of(at, None, &Offsets(vec![])), clock(1, 0));
    }

    #[test]
    fn a_wall_clock_stays_one_and_midnight_is_no_time() {
        let of = |text| AirTime::of(None, text, &Offsets(vec![(0, 60)]));
        for (text, expected) in [
            (None, None),
            (Some(" \t"), None),
            (Some("00:00"), None),
            (Some("20:30"), clock(20, 30)),
            // Only the exact text means the date alone.
            (Some("0:00"), clock(0, 0)),
            (Some(" 8 : 05 : 30.123 pm "), clock(20, 5)),
            (Some("12am"), clock(0, 0)),
            (Some("12 PM"), clock(12, 0)),
            (Some("15:10 PM"), clock(15, 10)),
            (Some("24:00"), clock(0, 0)),
            (Some("24:0:00.000"), clock(0, 0)),
        ] {
            assert_eq!(of(text), expected, "{text:?}");
        }
        for text in [
            "8",
            "24:01",
            "24:00:00.1",
            "24:00 PM",
            "25:00",
            "8:60",
            "8:00:60",
            "13 AM",
            "8:00 A",
            "008:00",
            "8:00:00:00",
            "8:",
            "é",
            "8:00:0x",
        ] {
            assert_eq!(of(Some(text)), Some(AirTime::Text(text.into())), "{text}");
        }
    }
}
