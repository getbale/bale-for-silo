//! A grid as `{"badge_style": ..., "items": [...], "sections": [...]}`: what the tests compare a drawn one with.

use serde::{Deserialize, Serialize};

use super::badges::{BadgeStyle, Badges};
use super::face::Face;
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

/// `shelves`: each row is a shelf of collections, which have no badges.
pub fn grid_json<'a>(rows: &'a [Row], shelves: bool, options: &GridOptions) -> GridJson<'a> {
    let preferences = options.preferences.as_ref().filter(|_| !shelves);
    let badges = preferences.map(|preferences| {
        let badges = Badges::new(preferences);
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
