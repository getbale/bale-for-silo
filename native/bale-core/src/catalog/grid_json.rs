//! `{"badge_style": ..., "items": [...], "sections": [...]}`, as `bale_ui_grid_set_items` reads it
//! (`RustGridItems.Json` for the items of `RustGridPage.Show`).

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
    pub id: &'a str,
    pub title: &'a str,
    pub name: &'a str,
    pub picture: Option<&'a str>,
    pub progress: Option<f64>,
    pub watched: bool,
    pub episodes_left: Option<i64>,
    pub badges: Vec<Badge>,
}

impl<'a> Face<'a> {
    pub fn new(card: &'a Card, badges: Vec<Badge>) -> Self {
        Self {
            id: &card.content_id,
            title: &card.title,
            name: &card.title,
            picture: card.image.as_ref().map(|image| image.key()),
            progress: card.progress.filter(|&progress| progress > 0.0),
            watched: card.played,
            episodes_left: card.episodes_left.filter(|_| !card.played),
            badges,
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
    let items = cards.skip(options.from).map(|(section, card)| {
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
