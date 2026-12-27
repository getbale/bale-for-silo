//! bale-core's cards as bale-ui draws them.

use bale_core::card_overlay::{CardOverlayPosition, CardOverlayPreferencesData};
use bale_core::catalog::badges::{Badge, BadgeStyle, Badges};
use bale_core::catalog::card::Card;
use bale_core::catalog::landing::{Landing, Layout};
use ui::card::{self, BadgePosition, Face};
use ui::grid_content::Item;
use ui::layout::{self, XBOX};

/// Cards to draw from one place on.
#[derive(Debug, Default, PartialEq)]
pub struct Drawn {
    pub items: Vec<Item>,
    pub badges: Option<card::BadgeStyle>,
    /// The names of the shelves; empty for a page without them.
    pub sections: Vec<Option<String>>,
}

/// The cards from `from` on, `count` of them. `badges`: the profile's; a shelf of collections has none. `scale`: physical
/// pixels to an epx.
pub fn drawn(
    page: &Landing,
    from: usize,
    count: usize,
    badges: Option<&CardOverlayPreferencesData>,
    scale: f32,
) -> Drawn {
    let has_shelves = page.layout == Layout::Shelves;
    let badges = badges.filter(|_| !has_shelves).map(|preferences| {
        let badges = Badges::new(preferences);
        let width = f64::from(layout::Layout::new(XBOX).poster.width);
        let metrics = badges.metrics(width, false, width, f64::from(scale));
        (badges, metrics)
    });
    let rows = page.rows.iter().enumerate();
    let cards = rows.flat_map(|(section, row)| row.cards.iter().map(move |card| (section, card)));
    let items = cards.skip(from).take(count).map(|(section, card)| {
        let badges = badges.as_ref().map(|(badges, metrics)| {
            let badges = badges.of(card, metrics).into_iter();
            badges.map(badge).collect()
        });
        item(card, section, badges.unwrap_or_default())
    });
    Drawn {
        items: items.collect(),
        sections: match has_shelves {
            true => {
                let names = page.rows.iter().map(|row| row.title.clone());
                names
                    .map(|name| Some(name).filter(|n| !n.is_empty()))
                    .collect()
            }
            false => Vec::new(),
        },
        badges: badges
            .as_ref()
            .map(|(badges, metrics)| style(&badges.style(metrics))),
    }
}

fn item(card: &Card, section: usize, badges: Vec<card::Badge>) -> Item {
    Item {
        id: card.content_id.clone(),
        face: Face {
            title: card.title.clone(),
            progress: card
                .progress
                .filter(|&share| share > 0.0)
                .map(|share| share as f32),
            watched: card.played,
            episodes_left: card
                .episodes_left
                .filter(|_| !card.played)
                .and_then(|left| u32::try_from(left).ok()),
            mark: None,
            badges,
        },
        picture: card.image.as_ref().map(|image| image.key().to_owned()),
        name: card.title.clone(),
        section,
    }
}

pub fn badge(badge: Badge) -> card::Badge {
    card::Badge {
        position: match badge.position {
            CardOverlayPosition::TopLeft => BadgePosition::TopLeft,
            CardOverlayPosition::BottomLeft => BadgePosition::BottomLeft,
            CardOverlayPosition::BottomRight => BadgePosition::BottomRight,
            CardOverlayPosition::LeftEdge => BadgePosition::LeftEdge,
            CardOverlayPosition::RightEdge => BadgePosition::RightEdge,
        },
        text: badge.text,
        fill: badge.fill,
        ink: badge.ink,
        edge: badge.edge,
    }
}

pub fn style(style: &BadgeStyle) -> card::BadgeStyle {
    card::BadgeStyle {
        band: style.band,
        flush_edges: style.flush_edges,
        font_size: style.font_size as f32,
        weight: u16::try_from(style.weight).unwrap_or(400),
        tracking: style.tracking as f32,
        height: style.height as f32,
        pad_x: style.pad_x as f32,
        pad_y: style.pad_y as f32,
        border: style.border as f32,
        radius: style.radius as f32,
        gap: style.gap as f32,
        inset: style.inset as f32,
        status_reserve: style.status_reserve as f32,
        scale: style.scale as f32,
    }
}

#[cfg(test)]
pub mod tests;
