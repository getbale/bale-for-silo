//! `{"badge_style": ..., "items": [...], "sections": [...]}`, as `bale_ui_grid_set_items` reads it
//! (in C#: `RustGridItemsReference.Json`).

use std::borrow::Cow;
use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::badges::{Badge, BadgeStyle, Badges};
use super::card::Card;
use super::rows::Row;
use crate::card_overlay::CardOverlayPreferencesData;

#[derive(Deserialize)]
pub struct GridOptions {
    /// The cards before this one are on screen already.
    from: usize,
    /// As many cards; absent: all the others.
    count: Option<usize>,
    /// Absent: no badges.
    preferences: Option<CardOverlayPreferencesData>,
    poster_width: f64,
    raster_scale: f64,
    /// Language code to its name on screen; a code that isn't here shows itself.
    #[serde(default)]
    language_names: HashMap<String, String>,
}

#[derive(Serialize)]
pub struct GridJson<'a> {
    badge_style: Option<BadgeStyle>,
    items: Vec<GridItem<'a>>,
    /// The shelves' names; null for one without.
    #[serde(skip_serializing_if = "Option::is_none")]
    sections: Option<Vec<Option<&'a str>>>,
}

#[derive(Serialize)]
struct GridItem<'a> {
    #[serde(flatten)]
    face: Face<'a>,
    #[serde(skip_serializing_if = "is_first")]
    section: usize,
}

fn is_first(section: &usize) -> bool {
    *section == 0
}

/// What a card shows wherever it is drawn.
#[derive(Serialize)]
pub struct Face<'a> {
    pub id: Cow<'a, str>,
    title: Cow<'a, str>,
    /// What Narrator reads.
    pub name: Cow<'a, str>,
    picture: Option<&'a str>,
    pub progress: Option<f64>,
    pub watched: bool,
    episodes_left: Option<i64>,
    badges: Vec<Badge>,
}

impl<'a> Face<'a> {
    pub fn new(card: &'a Card, badges: Vec<Badge>) -> Self {
        let picture = card.image.as_ref().map(|image| image.key());
        Self {
            progress: card.progress.filter(|&progress| progress > 0.0),
            watched: card.played,
            episodes_left: card.episodes_left.filter(|_| !card.played),
            badges,
            ..Self::plain(&*card.content_id, &*card.title, picture)
        }
    }

    /// A card that says nothing of what was watched.
    pub fn plain(
        id: impl Into<Cow<'a, str>>,
        title: impl Into<Cow<'a, str>>,
        picture: Option<&'a str>,
    ) -> Self {
        let title = title.into();
        Self {
            id: id.into(),
            name: title.clone(),
            title,
            picture,
            progress: None,
            watched: false,
            episodes_left: None,
            badges: Vec::new(),
        }
    }
}

/// `shelves`: each row is a shelf of collections, which have no badges.
pub fn grid_json<'a>(rows: &'a [Row], shelves: bool, options: &GridOptions) -> GridJson<'a> {
    let preferences = options.preferences.as_ref().filter(|_| !shelves);
    let badges = preferences.map(|preferences| {
        let badges = Badges::new(preferences, &options.language_names);
        let width = options.poster_width;
        let metrics = badges.metrics(width, false, width, options.raster_scale);
        (badges, metrics)
    });
    let cards = rows
        .iter()
        .enumerate()
        .flat_map(|(section, row)| row.cards.iter().map(move |card| (section, card)));
    let count = options.count.unwrap_or(usize::MAX);
    let items = cards.skip(options.from).take(count).map(|(section, card)| {
        let badges = badges
            .as_ref()
            .map(|(badges, metrics)| badges.of(card, metrics));
        GridItem {
            face: Face::new(card, badges.unwrap_or_default()),
            section,
        }
    });
    let name = |row: &'a Row| Some(row.title.as_str()).filter(|name| !name.is_empty());
    GridJson {
        items: items.collect(),
        badge_style: badges
            .as_ref()
            .map(|(badges, metrics)| badges.style(metrics)),
        sections: shelves.then(|| rows.iter().map(name).collect()),
    }
}
