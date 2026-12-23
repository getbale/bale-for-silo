//! `{"badge_style": ..., "rows": [...]}`, as `bale_ui_landing_set_rows` reads it (`RustLandingItems.Json` for the
//! rows of `RustLandingPage.ShowRows`).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::artwork::{Art, ArtKind};
use super::badges::{Badge, BadgeStyle, Badges};
use super::card::Card;
use super::grid_json::Face;
use super::hero::Hero;
use super::landing::EXPLORE_ALL_KEY;
use super::rows::Row;
use crate::card_overlay::CardOverlayPreferencesData;

#[derive(Deserialize)]
pub struct LandingOptions {
    /// Absent: no badges.
    preferences: Option<CardOverlayPreferencesData>,
    poster_width: f64,
    wide_width: f64,
    raster_scale: f64,
    /// Row id to the card focus was last on.
    #[serde(default)]
    remembered: HashMap<String, Remembered>,
    /// Language code to its name on screen; a code that isn't here shows itself.
    #[serde(default)]
    language_names: HashMap<String, String>,
}

#[derive(Deserialize)]
struct Remembered {
    key: Option<String>,
    slot: i32,
}

#[derive(Serialize)]
pub struct LandingJson<'a> {
    badge_style: Option<BadgeStyle>,
    rows: Vec<LandingRow<'a>>,
}

#[derive(Serialize)]
pub struct LandingRow<'a> {
    title: &'a str,
    column: usize,
    slot: i32,
    shape: &'static str,
    /// Wide cards measure their own badges.
    #[serde(skip_serializing_if = "Option::is_none")]
    badge_style: Option<BadgeStyle>,
    cards: Vec<LandingCard<'a>>,
}

#[derive(Serialize)]
struct LandingCard<'a> {
    #[serde(flatten)]
    face: Face<'a>,
    /// On a wide card without a covering picture.
    #[serde(skip_serializing_if = "Option::is_none")]
    art: Option<CardArt<'a>>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    explore: bool,
    hero: Hero<'a>,
}

/// What a wide card draws of other art, by picture keys (`bale_ui`'s `card_art`).
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum CardArt<'a> {
    Title {
        logo: &'a str,
        #[serde(skip_serializing_if = "Option::is_none")]
        background: Option<&'a str>,
    },
    Poster {
        key: &'a str,
    },
}

impl<'a> CardArt<'a> {
    fn of(art: &'a Art) -> Option<Self> {
        let key = art.address.key();
        match art.kind {
            ArtKind::Still | ArtKind::Wide => None,
            ArtKind::Logo => Some(Self::Title {
                logo: key,
                background: art.poster.as_ref().map(|poster| poster.key()),
            }),
            ArtKind::Poster => Some(Self::Poster { key }),
        }
    }
}

impl<'a> LandingJson<'a> {
    /// Rows of posters without badges (Requests).
    pub fn posters(rows: impl Iterator<Item = LandingRow<'a>>) -> Self {
        Self {
            badge_style: None,
            rows: rows.collect(),
        }
    }
}

impl<'a> LandingRow<'a> {
    /// `column`: the card the row rests on, in the visible slot `slot`.
    pub fn posters(
        title: &'a str,
        (column, slot): (usize, i32),
        cards: impl Iterator<Item = (Face<'a>, Hero<'a>)>,
    ) -> Self {
        let cards = cards.map(|(face, hero)| LandingCard {
            face,
            art: None,
            explore: false,
            hero,
        });
        Self {
            title,
            column,
            slot,
            shape: "poster",
            badge_style: None,
            cards: cards.collect(),
        }
    }
}

impl<'a> LandingCard<'a> {
    fn new(card: &'a Card, badges: Vec<Badge>) -> Self {
        Self {
            face: Face::new(card, badges),
            art: card.art.as_ref().and_then(CardArt::of),
            explore: false,
            hero: Hero::of(card),
        }
    }

    /// The row's end card names no title; the hero keeps the row's last card.
    fn explore_all(hero: Hero<'a>) -> Self {
        Self {
            face: Face::plain(EXPLORE_ALL_KEY, "Explore all", None),
            art: None,
            explore: true,
            hero,
        }
    }
}

pub fn landing_json<'a>(rows: &'a [Row], options: &LandingOptions) -> LandingJson<'a> {
    let badges = options
        .preferences
        .as_ref()
        .map(|preferences| Badges::new(preferences, &options.language_names));
    // The badges of one card shape with their measures.
    let measured = |width: f64, wide: bool| {
        let badges = badges.as_ref()?;
        let metrics = badges.metrics(width, wide, options.poster_width, options.raster_scale);
        Some((badges, metrics))
    };
    let poster = measured(options.poster_width, false);
    let wide = measured(options.wide_width, true);
    let style = |shape: &Option<(&Badges, _)>| {
        let (badges, metrics) = shape.as_ref()?;
        Some(badges.style(metrics))
    };

    let rows = rows.iter().map(|row| {
        let shape = if row.wide { &wide } else { &poster };
        let badges_of = |card: &Card| match shape {
            // A collection's card has none.
            Some((badges, metrics)) if card.collection.is_none() => badges.of(card, metrics),
            _ => Vec::new(),
        };
        let mut cards: Vec<LandingCard> = row
            .cards
            .iter()
            .map(|card| LandingCard::new(card, badges_of(card)))
            .collect();
        if row.offers_explore_all()
            && let Some(last) = cards.last()
        {
            cards.push(LandingCard::explore_all(last.hero.clone()));
        }
        let remembered = options.remembered.get(&row.id);
        LandingRow {
            title: &row.title,
            column: remembered.map_or(0, |saved| column_of(row, saved.key.as_deref())),
            slot: remembered.map_or(0, |saved| saved.slot),
            shape: if row.wide { "wide" } else { "poster" },
            badge_style: if row.wide { style(&wide) } else { None },
            cards,
        }
    });
    LandingJson {
        rows: rows.collect(),
        badge_style: style(&poster),
    }
}

/// The remembered card's column, else the first (`RustLandingPage.ColumnOf`).
fn column_of(row: &Row, key: Option<&str>) -> usize {
    match key {
        None => 0,
        Some(EXPLORE_ALL_KEY) if row.offers_explore_all() => row.cards.len(),
        Some(key) => {
            let mut cards = row.cards.iter();
            cards
                .position(|card| row.card_key(card) == key)
                .unwrap_or(0)
        }
    }
}
