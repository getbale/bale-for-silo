//! A month's answers and edits by name (`catalog::by_name`).

use serde::{Deserialize, Serialize};

use super::{Art, Card, CardArt, Clock, Month, SeriesEntry};
use crate::catalog::artwork::ArtKind;
use crate::catalog::{answer, argument};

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

impl Month {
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
}

impl Card {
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
