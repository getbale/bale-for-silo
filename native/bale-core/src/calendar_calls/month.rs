//! A month of the Calendar as its page object: every day's releases, and what the page asks about them.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::air_time::{AirTime, Offsets};
use super::art::{ArtCard, CardArt};
use super::clock::Clock;
use crate::calendar_locale::{self, Label};
use crate::catalog::address::Resolver;
use crate::catalog::artwork::{Art, ArtKind};
use crate::catalog::wire::{Calendar, CalendarEvent, Date};
use crate::catalog::{answer, argument};
use crate::dotnet::{is_blank, ordinal_cmp, trim_lower};

/// It never changes: an edit makes a new one that shares the other days.
#[derive(Debug)]
pub struct Month {
    /// From the window's first day on, one for each day.
    days: Vec<Arc<Vec<Card>>>,
}

/// A release on its day.
#[derive(Clone, Debug)]
pub struct Card {
    release: Arc<Release>,
    /// None until it was looked for.
    art: Option<CardArt>,
}

#[derive(Debug)]
struct Release {
    card: ArtCard,
    title: String,
    season: Option<i64>,
    episode: Option<i64>,
    /// What a movie's release is called.
    movie: Label,
    air_time: Option<AirTime>,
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

#[derive(Deserialize)]
struct WantedQuestion {
    day: usize,
    /// Unix seconds.
    now: i64,
}

#[derive(Deserialize)]
struct ArtEdit {
    day: usize,
    id: String,
    art: CardArt,
}

/// A card with its texts, for bale-cli's tests.
#[derive(Serialize)]
struct DrawnCard<'a> {
    id: &'a str,
    title: &'a str,
    caption: String,
    /// What Narrator reads.
    name: String,
    art: DrawnArt<'a>,
}

/// The pictures are named by their addresses.
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum DrawnArt<'a> {
    None,
    Cover {
        key: &'a str,
    },
    Poster {
        key: &'a str,
    },
    Title {
        logo: &'a str,
        #[serde(skip_serializing_if = "Option::is_none")]
        background: Option<&'a str>,
    },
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
    /// The art's kind, "none" without one, for bale-cli.
    art: &'static str,
    /// The art is a logo with the poster behind it.
    art_over_poster: bool,
}

/// The season page an episode opens on (`SeriesDetailEntry`).
#[derive(Debug, PartialEq, Serialize)]
pub struct SeriesEntry<'a> {
    pub series_id: &'a str,
    pub season_number: i64,
    pub episode_id: &'a str,
}

impl Month {
    /// The server's own days and order; None for an incomplete answer (DefaultCalendarApi rejects the same).
    /// `days`: every day of the window, in order.
    pub fn of(
        answer: Calendar,
        days: impl Iterator<Item = Date>,
        offsets: &Offsets,
        resolver: &Resolver,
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
            Arc::new(in_order(
                releases.map(|event| Release::new(event, offsets, resolver)),
            ))
        });
        Some(Self {
            days: days.collect(),
        })
    }

    /// The month with the art `known` has for its cards.
    pub fn with_known_art(self, known: impl Fn(&ArtCard) -> Option<CardArt>) -> Self {
        let with_art = |card: &Card| Card {
            art: known(&card.release.card),
            ..card.clone()
        };
        let days = self.days.iter();
        let days = days.map(|day| Arc::new(day.iter().map(with_art).collect()));
        Self {
            days: days.collect(),
        }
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
                card.map(|card| card.facts(&clock))
            }),
            "find" => answer(name, input, |FindQuestion { day, id, index }| {
                self.find(day, &id, index)
            }),
            "wanted" => answer(name, input, |WantedQuestion { day, now }| {
                self.wanted(day, now)
            }),
            _ => return None,
        })
    }

    /// Applies the edit `name`; None when a month has no such edit.
    pub fn edit(&self, name: &str, input: &[u8]) -> Option<Result<Self, String>> {
        (name == "art").then(|| {
            argument(name, input).map(|ArtEdit { day, id, art }| self.with_art(day, &id, &art))
        })
    }

    /// A card that isn't there changes nothing.
    pub fn with_art(&self, day: usize, id: &str, art: &CardArt) -> Self {
        let mut days = self.days.clone();
        if let Some(day) = days.get_mut(day) {
            let cards = Arc::make_mut(day).iter_mut();
            for card in cards.filter(|card| card.release.card.id == id) {
                card.art = Some(art.clone());
            }
        }
        Self { days }
    }

    /// The cards of a day whose art isn't known, is only a stand-in or can't be loaded any more: what `calendar.art`
    /// takes, in the day's order. `now`: Unix seconds.
    pub fn wanted(&self, day: usize, now: i64) -> Vec<&ArtCard> {
        let is_good = |art: &CardArt| !art.stand_in && !art.has_expired(now);
        let cards = self.day(day).iter();
        let wanted = cards.filter(|card| !card.art.as_ref().is_some_and(is_good));
        wanted.map(|card| &card.release.card).collect()
    }

    /// The cards of a day; none for a day outside the window.
    pub fn day(&self, day: usize) -> &[Card] {
        self.days.get(day).map_or(&[], |day| day.as_slice())
    }

    /// Where focus returns to: the card itself, else the one that took its place or the last one (RT-3).
    pub fn find(&self, day: usize, id: &str, index: usize) -> Option<usize> {
        let cards = self.day(day);
        cards
            .iter()
            .position(|card| card.release.card.id == id)
            .or_else(|| Some(index.min(cards.len().checked_sub(1)?)))
    }
}

/// The server's order, but the releases without a time last, by title: it sorts a legacy "00:00", which shows no time,
/// as midnight.
fn in_order(releases: impl Iterator<Item = Release>) -> Vec<Card> {
    let (timed, mut untimed): (Vec<_>, Vec<_>) =
        releases.partition(|release| release.air_time.is_some());
    untimed.sort_by(|a, b| ordinal_cmp(Some(&a.title), Some(&b.title)));
    let releases = timed.into_iter().chain(untimed).map(Arc::new);
    let cards = releases.map(|release| Card { release, art: None });
    cards.collect()
}

impl Card {
    pub fn id(&self) -> &str {
        &self.release.card.id
    }

    /// Trimmed, in lower case.
    pub fn kind(&self) -> &str {
        &self.release.card.kind
    }

    pub fn title(&self) -> &str {
        &self.release.title
    }

    /// As the calendar has it.
    pub fn is_played(&self) -> bool {
        self.release.card.watched
    }

    /// The line under the title.
    pub fn caption(&self, clock: &Clock) -> String {
        self.release.caption(clock)
    }

    /// What Narrator reads of a card with this caption.
    pub fn name(&self, caption: &str) -> String {
        let title = self.title();
        if caption.is_empty() {
            title.to_owned()
        } else {
            format!("{title}, {caption}")
        }
    }

    /// The season page an episode opens on; None for whatever opens its own page.
    pub fn series(&self) -> Option<SeriesEntry<'_>> {
        self.release.series_entry()
    }

    fn drawn(&self, clock: &Clock) -> DrawnCard<'_> {
        let caption = self.caption(clock);
        DrawnCard {
            id: self.id(),
            title: self.title(),
            name: self.name(&caption),
            caption,
            art: self.chosen().map_or(DrawnArt::None, DrawnArt::of),
        }
    }

    /// The art it has; None too while it wasn't looked for.
    pub fn chosen(&self) -> Option<&Art> {
        self.art.as_ref()?.art.as_ref()
    }

    fn facts(&self, clock: &Clock) -> ReleaseFacts<'_> {
        let art = self.chosen();
        let release = &*self.release;
        ReleaseFacts {
            content_id: &release.card.id,
            kind: &release.card.kind,
            title: &release.title,
            caption: release.caption(clock),
            played: release.card.watched,
            series: release.series_entry(),
            art: art.map_or("none", |art| art.kind.name()),
            art_over_poster: art.is_some_and(|art| art.poster.is_some()),
        }
    }
}

impl<'a> DrawnArt<'a> {
    fn of(art: &'a Art) -> Self {
        let key = art.address.url();
        match art.kind {
            ArtKind::Still | ArtKind::Wide => Self::Cover { key },
            ArtKind::Poster => Self::Poster { key },
            ArtKind::Logo => Self::Title {
                logo: key,
                background: art.poster.as_ref().map(|poster| poster.url()),
            },
        }
    }
}

impl Release {
    fn new(event: CalendarEvent, offsets: &Offsets, resolver: &Resolver) -> Self {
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
            card: ArtCard {
                id: event.content_id.unwrap_or_default(),
                kind: trim_lower(event.kind.as_deref()).unwrap_or_default(),
                series_id: event.series_id,
                watched: event.watched == Some(true),
                poster: resolver.resolve(event.poster_url.as_deref()),
            },
            title: event.title.unwrap_or_default(),
            season: event.season_number,
            episode: event.episode_number,
        }
    }

    /// The line under the title: an episode's code or a premiering season, with the time it airs; a movie's release.
    fn caption(&self, clock: &Clock) -> String {
        let copy = clock.copy();
        let release = match (self.card.kind.as_str(), self.season, self.episode) {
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

    /// tvCalendarDetailTarget: an episode without its series or season opens itself.
    fn series_entry(&self) -> Option<SeriesEntry<'_>> {
        let series_id = self.card.series_id.as_deref()?.trim();
        (self.card.kind == "episode" && !series_id.is_empty()).then_some(SeriesEntry {
            series_id,
            season_number: self.season?,
            episode_id: &self.card.id,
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
