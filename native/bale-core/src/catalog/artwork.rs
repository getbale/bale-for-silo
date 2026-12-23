//! The art of a wide card (`WideCardArtwork`): a still, else wide art, else the title's
//! logo, else its poster; and the spoiler rule for an unwatched episode's still.

use serde::{Deserialize, Serialize};

use super::address::{Address, Resolver};
use super::wire::CatalogItem;
use crate::artwork_settings::EpisodeImages;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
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

    /// The poster is the one kind a card has without its title's detail.
    pub fn is_from_detail(&self) -> bool {
        self.kind != ArtKind::Poster
    }

    /// What the card's picture shows: only art that fills it.
    pub fn image(&self) -> Option<&Address> {
        matches!(self.kind, ArtKind::Still | ArtKind::Wide).then_some(&self.address)
    }
}

/// The first of these a card has, in this order; behind a logo its poster.
pub fn in_order(
    still: Option<Address>,
    wide: Option<Address>,
    logo: impl FnOnce() -> Option<Address>,
    poster: impl FnOnce() -> Option<Address>,
) -> Option<Art> {
    if let Some(still) = still {
        return Some(Art::new(ArtKind::Still, still));
    }
    if let Some(wide) = wide {
        return Some(Art::new(ArtKind::Wide, wide));
    }
    match (logo(), poster()) {
        (Some(logo), poster) => Some(Art {
            poster,
            ..Art::new(ArtKind::Logo, logo)
        }),
        (None, poster) => poster.map(|poster| Art::new(ArtKind::Poster, poster)),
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

/// What a wide card's art depends on besides the item.
#[derive(Debug)]
pub struct WideArtRules {
    pub show_title_art: bool,
    pub episode_images: EpisodeImages,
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
    let (still, wide) = if is_still {
        (backdrop, series_backdrop)
    } else {
        (None, backdrop.or(series_backdrop))
    };
    let wide = wide.filter(|wide| still.as_ref() != Some(wide));
    let logo = || {
        let url = item.logo_url.as_deref().filter(|_| rules.show_title_art);
        resolver.resolve(url)
    };
    let poster = || title_poster(item, is_episode, resolver);
    match still {
        Some(still) if rules.episode_images == EpisodeImages::HideUnwatched => {
            let protected = SpoilerArtwork {
                backdrop_uses_still: hero_backdrop == Some(&still),
                still,
                fallback: in_order(None, wide, logo, poster),
            };
            (protected.select(is_started(item)), Some(protected))
        }
        still => (in_order(still, wide, logo, poster), None),
    }
}

/// An episode's own poster slot may hold its still.
fn title_poster(item: &CatalogItem, is_episode: bool, resolver: &Resolver) -> Option<Address> {
    let series_poster = item.series_poster_url.as_deref().filter(|_| is_episode);
    resolver.resolve(series_poster).or_else(|| {
        let is_still = is_episode && item.poster_is_episode_still == Some(true);
        resolver.resolve(item.poster_url.as_deref().filter(|_| !is_still))
    })
}

fn is_started(item: &CatalogItem) -> bool {
    let played = item.user_state.as_ref().and_then(|state| state.played);
    let is_in_progress = item.item_source.as_deref() == Some("in_progress");
    started(played, Some(is_in_progress), item.position_seconds) == Some(true)
}

/// Android EpisodeSpoilers.isUnwatched treats a positive position or an explicit in-progress mark as started. None when
/// nothing is known of it (`CalendarArtwork.Started`).
pub fn started(
    played: Option<bool>,
    is_in_progress: Option<bool>,
    position: Option<f64>,
) -> Option<bool> {
    let is_known = played.is_some() || is_in_progress.is_some() || position.is_some();
    is_known.then(|| {
        played == Some(true)
            || is_in_progress == Some(true)
            || position.is_some_and(|position| position > 0.0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wide_card_shows_the_first_art_it_has_in_one_order() {
        let resolver = Resolver::new("https://s");
        let address = |has: bool, name: &str| resolver.resolve(has.then_some(name));
        for has in 0..16 {
            let [still, wide, logo, poster] = [8, 4, 2, 1].map(|art| has & art != 0);
            let art = in_order(
                address(still, "still"),
                address(wide, "wide"),
                || address(logo, "logo"),
                || address(poster, "poster"),
            );
            let expected = match has {
                8.. => "Still still",
                4.. => "Wide wide",
                3 => "Logo logo over poster",
                2 => "Logo logo",
                1 => "Poster poster",
                _ => "",
            };
            let name = |address: &Address| address.url().replace("https://s/", "");
            let shown = art.map_or(String::new(), |art| {
                let behind = art
                    .poster
                    .as_ref()
                    .map(|poster| format!(" over {}", name(poster)));
                format!(
                    "{:?} {}{}",
                    art.kind,
                    name(&art.address),
                    behind.unwrap_or_default()
                )
            });
            assert_eq!(shown, expected, "{has:04b}");
        }
    }

    #[test]
    fn an_episode_is_started_by_any_sign_of_progress() {
        assert_eq!(started(None, None, None), None);
        for nothing_yet in [
            started(Some(false), None, None),
            started(None, Some(false), None),
            started(None, None, Some(0.0)),
        ] {
            assert_eq!(nothing_yet, Some(false));
        }
        for progress in [
            started(Some(true), Some(false), Some(0.0)),
            started(Some(false), Some(true), Some(0.0)),
            started(Some(false), Some(false), Some(0.5)),
        ] {
            assert_eq!(progress, Some(true));
        }
    }
}
