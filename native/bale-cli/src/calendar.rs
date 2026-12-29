//! `bale-cli calendar`: the releases of some days as Bale's Calendar orders them, with the art each card gets.

use std::collections::BTreeMap;
use std::env;
use std::io::Write;

use bale_core::artwork_settings::ArtworkSettings;
use bale_core::calendar_calls::clock::{Clock, Region};
use bale_core::calendar_calls::{self, ArtArguments, Card, Month, MonthArguments, Offsets};
use bale_core::calendar_locale;
use bale_core::calendar_view::{self, MAX_DAY, MonthRange};
use bale_core::catalog::wire::Date;
use bale_core::page_calls::{Widths, at_once};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};

use crate::failure::{Done, Failure};
use crate::session::{Session, now};

/// How much of a card a title's logo is wide (docs/ui, the Calendar's cards).
const LOGO_SHARE: f64 = 0.70;
/// How many cards' art is read at the same time.
const READS: usize = 6;
const SECONDS_A_DAY: i64 = 24 * 60 * 60;
/// 1970-01-01 as a day number (0 is 0001-01-01), which the Calendar counts in.
const FIRST_OF_1970: i64 = 719_162;

/// The days that are asked for.
#[derive(Debug, PartialEq)]
pub struct Days {
    /// A day number.
    start: i32,
    count: i32,
    filter: &'static str,
}

/// By this computer's clock.
pub fn today() -> Done<i32> {
    let now = ZonedDateTime::now();
    let today = Date {
        year: now.year().into(),
        month: now.month().unsigned_abs(),
        day: now.day().unsigned_abs(),
    };
    let today = calendar_view::day_number(today);
    today.ok_or_else(|| Failure::said("This computer's date can't be read."))
}

impl Days {
    /// `[YYYY-MM-DD] [days, 1-31] [following|trending|all]`, in any order.
    pub fn read(words: &[&str], today: i32) -> Done<Self> {
        let mut days = Self {
            start: today,
            count: 7,
            filter: "all",
        };
        for word in words {
            let filters = ["following", "trending", "all"];
            let date = Date::parse(word).filter(|(_, rest)| rest.is_empty());
            if let Some((date, _)) = date {
                days.start = calendar_view::day_number(date).ok_or(Failure::Usage)?;
            } else if let Some(filter) = filters.into_iter().find(|filter| filter == word) {
                days.filter = filter;
            } else {
                let count = word.parse().ok().filter(|count| (1..=31).contains(count));
                days.count = count.ok_or(Failure::Usage)?;
            }
        }
        match days.start.checked_add(days.count) {
            Some(end) if end <= MAX_DAY => Ok(days),
            _ => Err(Failure::Usage),
        }
    }
}

pub fn run(session: &Session, days: &Days, out: &mut impl Write) -> Done {
    let clock = clock(&language());
    let mut totals = BTreeMap::new();
    let mut day = days.start;
    let end = days.start + days.count;
    while day < end {
        let range = calendar_view::month(day).ok_or(Failure::Usage)?;
        let (mut month, settings) = read(session, &range, days.filter)?;
        while day < end.min(range.end + 1) {
            let place = usize::try_from(day - range.start).unwrap_or_default();
            month = with_art(session, month, place, settings)?;
            let cards = month.day(place);
            writeln!(out, "## {}  ({} releases)", name(day), cards.len())?;
            for card in cards {
                write(card, &clock, &mut totals, out)?;
            }
            day += 1;
        }
    }
    let totals = totals.iter().map(|(art, count)| format!("{art} {count}"));
    let totals: Vec<String> = totals.collect();
    Ok(writeln!(out, "art: {}", totals.join(", "))?)
}

/// "2026-12-28".
fn name(day: i32) -> String {
    let date = calendar_view::civil(day);
    format!("{:04}-{:02}-{:02}", date.year, date.month, date.day)
}

fn write(
    card: &Card,
    clock: &Clock,
    totals: &mut BTreeMap<String, usize>,
    out: &mut impl Write,
) -> Done {
    let art = card.chosen().map_or("none".to_owned(), |art| {
        let kind = art.kind.name();
        let poster = art.poster.as_ref().map(|_| " over poster");
        format!("{kind}{}", poster.unwrap_or_default())
    });
    let (title, caption) = (card.title(), card.caption(clock));
    let (kind, id) = (card.kind(), card.id());
    writeln!(out, "   {art:<17} {title} — {caption}  [{kind} {id}]")?;
    *totals.entry(art).or_default() += 1;
    Ok(())
}

fn widths() -> Widths {
    let card = Widths::TV;
    Widths {
        logo: (f64::from(card.backdrop) * LOGO_SHARE).ceil() as i32,
        ..card
    }
}

fn read(session: &Session, range: &MonthRange, filter: &str) -> Done<(Month, ArtworkSettings)> {
    let zone = TimeZone::system();
    // The server puts the releases on their days by it.
    let unnamed = || Failure::said("This computer's time zone has no name.");
    let name = zone.iana_name().ok_or_else(unnamed)?;
    let arguments = MonthArguments {
        start: range.start,
        end: range.end,
        filter: filter.to_owned(),
        timezone: name.to_owned(),
        offsets: offsets(&zone, range)?,
        widths: widths(),
        settings: None,
        known: ArtworkSettings::default(),
    };
    let memory = &session.api.memory;
    let (contract, art) = (&memory.settings_contract, &memory.calendar_art);
    let (facts, month) =
        session.ask(|api| calendar_calls::month(api, contract, art, &arguments))?;
    Ok((month, facts.settings))
}

/// From when on the zone is how many minutes ahead of UTC, for a month and a day around it.
fn offsets(zone: &TimeZone, range: &MonthRange) -> Done<Offsets> {
    let seconds = |day: i32| (i64::from(day) - FIRST_OF_1970) * SECONDS_A_DAY;
    let (from, to) = (seconds(range.start - 1), seconds(range.end + 2));
    let start = Timestamp::from_second(from);
    let start = start.map_err(|_| Failure::said("Those days are too far away."))?;
    let minutes = |seconds: i32| i64::from(seconds) / 60;
    let mut offsets = vec![(from, minutes(zone.to_offset(start).seconds()))];
    let changes = zone.following(start);
    let changes = changes.take_while(|change| change.timestamp().as_second() < to);
    offsets.extend(changes.map(|change| {
        let at = change.timestamp().as_second();
        (at, minutes(change.offset().seconds()))
    }));
    Ok(Offsets::new(offsets))
}

/// Reads the art that the day's cards still miss, a few at a time.
fn with_art(session: &Session, month: Month, day: usize, settings: ArtworkSettings) -> Done<Month> {
    let wanted: Vec<ArtArguments> = month
        .wanted(day, now())
        .into_iter()
        .map(|card| ArtArguments {
            card: card.clone(),
            widths: widths(),
            settings,
        })
        .collect();
    let mut month = month;
    let memory = &session.api.memory.calendar_art;
    for some in wanted.chunks(READS) {
        let found = at_once(some, |arguments| {
            session.ask(|api| calendar_calls::art(api, memory, arguments))
        });
        for (arguments, art) in some.iter().zip(found) {
            month = month.with_art(day, &arguments.card.id, &art?);
        }
    }
    Ok(month)
}

/// "es-MX" of the environment's "es_MX.UTF-8"; empty for none.
fn language() -> String {
    let names = ["LC_ALL", "LC_TIME", "LANG"];
    let mut set = names.iter().filter_map(|name| env::var(name).ok());
    let set = set.find(|value| !value.is_empty()).unwrap_or_default();
    let name = set.split(['.', '@']).next().unwrap_or_default();
    name.replace('_', "-")
}

fn clock(language: &str) -> Clock {
    let parents = language.split('-').next();
    // The regions with a clock of 12 hours that a developer is likely to have; the names of languages have no region.
    let has_twelve_hours = matches!(
        language,
        "" | "C" | "POSIX" | "en" | "en-US" | "en-CA" | "en-AU" | "es-MX" | "es-US"
    );
    Clock {
        locale: calendar_locale::find([language].into_iter().chain(parents)),
        region: Region {
            pattern: match has_twelve_hours {
                true => "h:mm tt".to_owned(),
                false => "HH:mm".to_owned(),
            },
            separator: ":".to_owned(),
            am: "AM".to_owned(),
            pm: "PM".to_owned(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TODAY: i32 = 739_000;

    #[test]
    fn the_words_come_in_any_order() {
        let read = |words: &[&str]| Days::read(words, TODAY).ok();
        let days = |start, count, filter| {
            Some(Days {
                start,
                count,
                filter,
            })
        };
        assert_eq!(read(&[]), days(TODAY, 7, "all"));
        let written = read(&["trending", "2026-12-28", "3"]).unwrap();
        assert_eq!((written.count, written.filter), (3, "trending"));
        assert_eq!(name(written.start), "2026-12-28");
        for wrong in [
            "0",
            "32",
            "-1",
            "2026-02-30",
            "2026-12-28x",
            "mine",
            "9999-12-31",
        ] {
            assert_eq!(read(&[wrong]), None, "{wrong}");
        }
    }

    #[test]
    fn a_zone_changes_its_offset_within_the_month() {
        // New York's rules, without this computer's list of zones.
        let zone = TimeZone::posix("EST5EDT,M3.2.0,M11.1.0").unwrap();
        let date = |month, day| {
            let date = Date {
                year: 2026,
                month,
                day,
            };
            calendar_view::day_number(date).unwrap()
        };
        let of = |month| offsets(&zone, &calendar_view::month(date(month, 5)).unwrap()).unwrap();
        // 2026-03-08 07:00 UTC.
        let march = Offsets::new(vec![
            (
                (i64::from(date(2, 28)) - FIRST_OF_1970) * SECONDS_A_DAY,
                -300,
            ),
            (1_772_953_200, -240),
        ]);
        assert_eq!(of(3), march);
        assert_ne!(of(5), march);
    }

    #[test]
    fn a_language_is_its_name_without_the_encoding() {
        assert!(clock("en-US").region.pattern.contains('h'));
        assert!(!clock("de-DE").region.pattern.contains('h'));
        assert_eq!(clock("es-MX").locale, clock("es").locale);
        assert_ne!(clock("es").locale, clock("en").locale);
    }
}
