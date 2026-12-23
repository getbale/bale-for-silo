//! The art of a wide card (`WideCardArtwork`, `BrowseFeed.LandscapeArtwork`): a still, else wide art, else the title's
//! logo, else its poster; and the spoiler rule for an unwatched episode's still.

use std::collections::HashMap;

use serde::Deserialize;

use super::address::{Address, Resolver};
use super::wire::CatalogItem;
use crate::dotnet::is_blank;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArtKind {
    Still,
    Wide,
    Logo,
    Poster,
}

impl ArtKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Still => "still",
            Self::Wide => "wide",
            Self::Logo => "logo",
            Self::Poster => "poster",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Art {
    pub kind: ArtKind,
    pub address: Address,
    /// Behind a logo.
    pub poster: Option<Address>,
}

impl Art {
    fn new(kind: ArtKind, address: Address) -> Self {
        Self {
            kind,
            address,
            poster: None,
        }
    }

    /// What the card's picture shows: only art that fills it.
    pub fn image(&self) -> Option<&Address> {
        matches!(self.kind, ArtKind::Still | ArtKind::Wide).then_some(&self.address)
    }
}

/// Both choices for a protected episode, so that a watched toggle can update the card in place.
#[derive(Clone, Debug)]
pub struct SpoilerArtwork {
    still: Address,
    fallback: Option<Art>,
    backdrop_uses_still: bool,
}

impl SpoilerArtwork {
    pub fn select(&self, started: bool) -> Option<Art> {
        if started {
            Some(Art::new(ArtKind::Still, self.still.clone()))
        } else {
            self.fallback.clone()
        }
    }

    /// The hero keeps the series backdrop when it has one. A poster or logo fallback is only for the tile.
    pub fn select_backdrop(&self, backdrop: Option<Address>, started: bool) -> Option<Address> {
        if self.backdrop_uses_still {
            started.then(|| self.still.clone())
        } else {
            backdrop
        }
    }
}

/// The profile's "episode images" setting, as far as it is known.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EpisodeImages {
    #[default]
    Unknown,
    Unsupported,
    Show,
    HideUnwatched,
}

/// What a wide card's art depends on besides the item.
pub struct WideArtRules<'a> {
    pub show_title_art: bool,
    pub episode_images: EpisodeImages,
    /// Logos other pages have already loaded, by content id.
    pub logos: &'a HashMap<String, String>,
}

/// A wide card's art, and both choices when the still is protected. `hero_backdrop` is the card's own backdrop.
pub fn wide_art(
    item: &CatalogItem,
    is_episode: bool,
    rules: &WideArtRules,
    hero_backdrop: Option<&Address>,
    resolver: &Resolver,
) -> (Option<Art>, Option<SpoilerArtwork>) {
    let of_episode = |url: &Option<String>| {
        let url = url.as_deref().filter(|_| is_episode);
        resolver.resolve(url)
    };
    let backdrop = resolver.resolve(item.backdrop_url.as_deref());
    let series_backdrop = of_episode(&item.series_backdrop_url);
    let is_still = is_episode
        && item
            .backdrop_is_episode_still
            .unwrap_or_else(|| backdrop != series_backdrop);
    let (still, mut wide) = if is_still {
        (backdrop, series_backdrop)
    } else {
        (None, backdrop.or(series_backdrop))
    };
    if let Some(still) = &still
        && rules.episode_images != EpisodeImages::HideUnwatched
    {
        return (Some(Art::new(ArtKind::Still, still.clone())), None);
    }
    if still == wide {
        wide = None;
    }

    let fallback = wide
        .map(|wide| Art::new(ArtKind::Wide, wide))
        .or_else(|| logo_or_poster(item, is_episode, rules, resolver));
    let Some(still) = still else {
        return (fallback, None);
    };
    let protected = SpoilerArtwork {
        backdrop_uses_still: hero_backdrop == Some(&still),
        still,
        fallback,
    };
    (protected.select(is_started(item)), Some(protected))
}

fn logo_or_poster(
    item: &CatalogItem,
    is_episode: bool,
    rules: &WideArtRules,
    resolver: &Resolver,
) -> Option<Art> {
    let series_poster = item.series_poster_url.as_deref().filter(|_| is_episode);
    let poster = resolver.resolve(series_poster).or_else(|| {
        let is_still = is_episode && item.poster_is_episode_still == Some(true);
        resolver.resolve(item.poster_url.as_deref().filter(|_| !is_still))
    });
    // A progress card can reuse a logo that is already known, but has no catalog lookup of its own.
    let title_id = if is_episode {
        &item.series_id
    } else {
        &item.content_id
    };
    let known = || {
        let id = title_id.as_deref().filter(|id| !is_blank(Some(id)))?;
        resolver.resolve(rules.logos.get(id).map(String::as_str))
    };
    let logo = rules
        .show_title_art
        .then(|| resolver.resolve(item.logo_url.as_deref()).or_else(known))
        .flatten();
    match logo {
        Some(logo) => Some(Art {
            poster,
            ..Art::new(ArtKind::Logo, logo)
        }),
        None => poster.map(|poster| Art::new(ArtKind::Poster, poster)),
    }
}

/// Android EpisodeSpoilers.isUnwatched treats a positive position or an explicit in-progress mark as started
/// (`CalendarArtwork.Started`).
fn is_started(item: &CatalogItem) -> bool {
    let played = item.user_state.as_ref().and_then(|state| state.played);
    played == Some(true)
        || item.item_source.as_deref() == Some("in_progress")
        || item.position_seconds.is_some_and(|position| position > 0.0)
}
