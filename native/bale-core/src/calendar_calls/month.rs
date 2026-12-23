//! A month of the Calendar as its page object: every day's releases, and what the page asks about them.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::air_time::{AirTime, Offsets};
use super::clock::Clock;
use crate::calendar_locale::{self, Label};
use crate::catalog::answer;
use crate::catalog::wire::{Calendar, CalendarEvent, Date};
use crate::dotnet::{is_blank, ordinal_cmp, trim_lower};

/// It never changes: an edit makes a new one that shares the other days.
#[derive(Debug)]
pub struct Month {
    /// From the window's first day on, one for each day.
    days: Vec<Arc<Vec<Card>>>,
}

#[derive(Clone, Debug)]
struct Card {
    release: Arc<Release>,
}

#[derive(Debug)]
struct Release {
    content_id: String,
    /// Trimmed, in lower case.
    kind: String,
    title: String,
    series_id: Option<String>,
    season: Option<i64>,
    episode: Option<i64>,
    /// What a movie's release is called.
    movie: Label,
    air_time: Option<AirTime>,
    watched: bool,
}

#[derive(Deserialize)]
struct DayQuestion {
    /// Counted from the window's first day.
    day: usize,
    clock: Clock,
}

#[derive(Deserialize)]
struct ReleaseQuestion {
    day: usize,
    index: usize,
    clock: Clock,
}

#[derive(Deserialize)]
struct FindQuestion {
    day: usize,
    id: String,
    index: usize,
}

/// A card as `parse_calendar_day` of `bale-ui-ffi` reads it.
#[derive(Serialize)]
struct DrawnCard<'a> {
    id: &'a str,
    title: &'a str,
    caption: String,
    /// What Narrator reads.
    name: String,
    art: DrawnArt,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum DrawnArt {
    None,
}

/// What opening a card and its menu need.
#[derive(Serialize)]
struct ReleaseFacts<'a> {
    content_id: &'a str,
    #[serde(rename = "type")]
    kind: &'a str,
    title: &'a str,
    caption: String,
    played: bool,
    series: Option<SeriesEntry<'a>>,
}

/// The season page an episode opens on (`SeriesDetailEntry`).
#[derive(Serialize)]
struct SeriesEntry<'a> {
    series_id: &'a str,
    season_number: i64,
    episode_id: &'a str,
}

impl Month {
    /// The server's own days and order; None for an incomplete answer (DefaultCalendarApi rejects the same).
    /// `days`: every day of the window, in order.
    pub fn of(
        answer: Calendar,
        days: impl Iterator<Item = Date>,
        offsets: &Offsets,
    ) -> Option<Self> {
        let mut read = Vec::new();
        for day in answer.events?.0 {
            let (date, events) = (day.date?, day.items?.0);
            if events
                .iter()
                .any(|event| is_blank(event.content_id.as_deref()))
            {
                return None;
            }
            read.push((date, events));
        }
        let days = days.map(|date| {
            // The first one of a day counts. The source's own air date is never looked at.
            let events = read.iter_mut().find(|(day, _)| *day == date);
            let events = events.map(|(_, events)| std::mem::take(events));
            let releases = events.into_iter().flatten();
            Arc::new(in_order(releases.map(|event| Release::new(event, offsets))))
        });
        Some(Self {
            days: days.collect(),
        })
    }

    /// How many releases each day has.
    pub fn releases(&self) -> Vec<usize> {
        self.days.iter().map(|day| day.len()).collect()
    }

    pub fn answer(&self, name: &str, input: &[u8]) -> Option<Result<Vec<u8>, String>> {
        Some(match name {
            "day" => answer(name, input, |DayQuestion { day, clock }| {
                let cards = self.day(day).iter();
                cards.map(|card| card.drawn(&clock)).collect::<Vec<_>>()
            }),
            "release" => answer(name, input, |ReleaseQuestion { day, index, clock }| {
                let card = self.day(day).get(index);
                card.map(|card| card.release.facts(&clock))
            }),
            "find" => answer(name, input, |question| self.find(&question)),
            _ => return None,
        })
    }

    /// The cards of a day; none for a day outside the window.
    fn day(&self, day: usize) -> &[Card] {
        self.days.get(day).map_or(&[], |day| day.as_slice())
    }

    /// Where focus returns to: the card itself, else the one that took its place or the last one (RT-3).
    fn find(&self, FindQuestion { day, id, index }: &FindQuestion) -> Option<usize> {
        let cards = self.day(*day);
        cards
            .iter()
            .position(|card| card.release.content_id == *id)
            .or_else(|| Some((*index).min(cards.len().checked_sub(1)?)))
    }
}

/// The server's order, but the releases without a time last, by title: it sorts a legacy "00:00", which shows no time,
/// as midnight.
fn in_order(releases: impl Iterator<Item = Release>) -> Vec<Card> {
    let (timed, mut untimed): (Vec<_>, Vec<_>) =
        releases.partition(|release| release.air_time.is_some());
    untimed.sort_by(|a, b| ordinal_cmp(Some(&a.title), Some(&b.title)));
    let releases = timed.into_iter().chain(untimed).map(Arc::new);
    releases.map(|release| Card { release }).collect()
}

impl Card {
    fn drawn(&self, clock: &Clock) -> DrawnCard<'_> {
        let title = self.release.title.as_str();
        let caption = self.release.caption(clock);
        DrawnCard {
            id: &self.release.content_id,
            title,
            name: if caption.is_empty() {
                title.to_owned()
            } else {
                format!("{title}, {caption}")
            },
            caption,
            art: DrawnArt::None,
        }
    }
}

impl Release {
    fn new(event: CalendarEvent, offsets: &Offsets) -> Self {
        let has = |badge: &str| event.badges.iter().flatten().any(|one| one == badge);
        Self {
            // A movie is listed on its first home release (Android 64ae5f08c, Apple a82ff603).
            movie: if has("digital") {
                Label::Digital
            } else if has("physical") {
                Label::Physical
            } else {
                Label::Movie
            },
            air_time: AirTime::of(event.air_at, event.air_time.as_deref(), offsets),
            kind: trim_lower(event.kind.as_deref()).unwrap_or_default(),
            content_id: event.content_id.unwrap_or_default(),
            title: event.title.unwrap_or_default(),
            series_id: event.series_id,
            season: event.season_number,
            episode: event.episode_number,
            watched: event.watched == Some(true),
        }
    }

    /// The line under the title: an episode's code or a premiering season, with the time it airs; a movie's release.
    fn caption(&self, clock: &Clock) -> String {
        let copy = clock.copy();
        let release = match (self.kind.as_str(), self.season, self.episode) {
            ("movie", ..) => return calendar_locale::label(copy, self.movie).to_owned(),
            ("episode", season, Some(episode)) => Some(episode_code(season, episode)),
            // A whole season, listed by its own date while its first episode has none.
            ("season_premiere", Some(season), _) => {
                let label = calendar_locale::label(copy, Label::Season);
                Some(label.replace("{season}", &season.to_string()))
            }
            _ => None,
        };
        let time = self.air_time.as_ref().map(|time| match time {
            AirTime::Clock { hour, minute } => clock.time(*hour, *minute),
            AirTime::Text(text) => text.clone(),
        });
        let parts: Vec<_> = release.into_iter().chain(time).collect();
        parts.join(" · ")
    }

    fn facts(&self, clock: &Clock) -> ReleaseFacts<'_> {
        ReleaseFacts {
            content_id: &self.content_id,
            kind: &self.kind,
            title: &self.title,
            caption: self.caption(clock),
            played: self.watched,
            series: self.series_entry(),
        }
    }

    /// tvCalendarDetailTarget: an episode without its series or season opens itself.
    fn series_entry(&self) -> Option<SeriesEntry<'_>> {
        let series_id = self.series_id.as_deref()?.trim();
        (self.kind == "episode" && !series_id.is_empty()).then_some(SeriesEntry {
            series_id,
            season_number: self.season?,
            episode_id: &self.content_id,
        })
    }
}

/// "S01E02"; "E02" without a season (`EpisodeCode.Format`).
fn episode_code(season: Option<i64>, episode: i64) -> String {
    let number = |letter: char, number: i64| {
        let sign = if number < 0 { "-" } else { "" };
        format!("{letter}{sign}{:02}", number.unsigned_abs())
    };
    let season = season.map(|season| number('S', season));
    season.unwrap_or_default() + &number('E', episode)
}
