//! bale-core's rows as the drawn page of a landing shows them (ui-pages.md B.1): the cards with their badges, their art
//! and their heroes, each row on the card it was left on.

use std::collections::HashMap;

use bale_core::card_overlay::CardOverlayPreferencesData;
use bale_core::catalog::artwork::{Art, ArtKind};
use bale_core::catalog::badges::Badges;
use bale_core::catalog::card::Card;
use bale_core::catalog::grid_json::Face;
use bale_core::catalog::hero::Hero;
use bale_core::catalog::landing::EXPLORE_ALL_KEY;
use bale_core::catalog::rows::Row;
use ui::card::BadgeStyle;
use ui::card_art::CardArt;
use ui::landing_content::{self, Shape};
use ui::layout::{Layout, XBOX};

use crate::cards;
use crate::landing_cards::{drawn_art, drawn_card};

/// Where a row was left.
#[derive(Clone, Debug, PartialEq)]
pub struct RowPlace {
    /// The card's identity in its row (`Row::card_key`), or Explore all's.
    pub key: String,
    /// The slot it rested in.
    pub slot: usize,
}

/// The rows, and the badges' look on the poster cards. `places`: by the rows' ids. `scale`: physical pixels to an epx.
pub fn drawn_rows(
    rows: &[Row],
    badges: Option<&CardOverlayPreferencesData>,
    places: &HashMap<String, RowPlace>,
    scale: f32,
) -> (Vec<landing_content::Row>, Option<BadgeStyle>) {
    let layout = Layout::new(XBOX);
    let poster_width = f64::from(layout.poster.width);
    let badges = badges.map(Badges::new);
    // Wide cards measure their own badges.
    let measured = |width: f32, wide: bool| {
        let badges = badges.as_ref()?;
        let metrics = badges.metrics(f64::from(width), wide, poster_width, f64::from(scale));
        let look = cards::style(&badges.style(&metrics));
        Some((badges, metrics, look))
    };
    let poster = measured(layout.poster.width, false);
    let wide = measured(layout.wide.width, true);

    let rows = rows.iter().map(|row| {
        let shape = if row.wide { &wide } else { &poster };
        let drawn = row.cards.iter().map(|card| {
            let badges = match shape {
                // A collection's card has none.
                Some((badges, metrics, _)) if card.collection.is_none() => badges.of(card, metrics),
                _ => Vec::new(),
            };
            let mut drawn = drawn_card(Face::new(card, badges), Hero::of(card));
            if let Some(art) = card.art.as_ref().and_then(other_art) {
                drawn.art = art;
            }
            drawn
        });
        let mut drawn: Vec<_> = drawn.collect();
        if row.offers_explore_all() {
            drawn.extend(row.cards.last().map(|last| explore_all(last)));
        }
        let place = places.get(&row.id);
        landing_content::Row {
            column: place.map_or(0, |place| column_of(row, &place.key)),
            slot: place.map_or(0, |place| place.slot),
            title: row.title.clone(),
            shape: if row.wide { Shape::Wide } else { Shape::Poster },
            cards: drawn,
            badges: match &wide {
                Some((_, _, look)) if row.wide => Some(*look),
                _ => None,
            },
        }
    });
    let rows = rows.collect();
    (rows, poster.map(|(_, _, look)| look))
}

/// A wide card's art when no picture covers it.
fn other_art(art: &Art) -> Option<CardArt> {
    let key = art.address.key().to_owned();
    match art.kind {
        ArtKind::Still | ArtKind::Wide => None,
        ArtKind::Logo => Some(CardArt::Title {
            logo: Some(key),
            background: art.poster.as_ref().map(|poster| poster.key().to_owned()),
        }),
        ArtKind::Poster => Some(CardArt::Poster(key)),
    }
}

/// The row's end card names no title: the hero keeps the row's last card.
fn explore_all(last: &Card) -> landing_content::Card {
    let face = Face::plain(EXPLORE_ALL_KEY, "Explore all", None);
    landing_content::Card {
        art: drawn_art(None),
        explore: true,
        ..drawn_card(face, Hero::of(last))
    }
}

/// The remembered card's column, else the first.
fn column_of(row: &Row, key: &str) -> usize {
    if key == EXPLORE_ALL_KEY && row.offers_explore_all() {
        return row.cards.len();
    }
    let mut cards = row.cards.iter();
    cards
        .position(|card| row.card_key(card) == key)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests;
