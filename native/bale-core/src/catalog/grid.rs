//! One page of a grid (Explore all, Browse, History, a saved list, Search, a person's titles): one row of poster cards.

use std::sync::Arc;

use super::Page;
use super::address::Resolver;
use super::card::Card;
use super::landing::{Landing, Layout};
use super::rows::Row;
use super::wire::CatalogItem;
use crate::dotnet::is_blank;

/// A page without a card has no row. `own_episode_titles`: an episode shows its own title instead of its series'
/// (in C#: `GridLoaderReference.CatalogPageAsync`).
pub fn page(items: Vec<CatalogItem>, server: &str, own_episode_titles: bool) -> Page {
    let resolver = Resolver::new(server);
    let cards = items.into_iter().map(|item| {
        let own = own_episode_titles && item.kind.as_deref() == Some("episode");
        let title = item
            .title
            .clone()
            .filter(|title| own && !is_blank(Some(title)));
        let mut card = Card::new(item, None, &resolver);
        if let Some(title) = title {
            card.title = title;
        }
        Arc::new(card)
    });
    let mut rows = vec![Row {
        cards: cards.collect(),
        ..Row::default()
    }];
    rows.retain(|row| !row.cards.is_empty());
    Page::Landing(Landing {
        rows,
        layout: Layout::Grid,
    })
}

/// The fields of a history entry that its card shows (in C#: `GridLoaderReference.HistoryItem`); without the others it has
/// fewer badges and facts than the same title's elsewhere.
pub fn history_item(item: CatalogItem) -> CatalogItem {
    CatalogItem {
        item_source: None,
        poster_is_episode_still: None,
        backdrop_is_episode_still: None,
        advisory_age: None,
        release_date: None,
        rating_rt_critic: None,
        rating_rt_audience: None,
        original_language: None,
        studios: None,
        networks: None,
        availability: None,
        ..item
    }
}
