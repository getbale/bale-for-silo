//! One card, resolved to what the TV draws and what its presses need (`BrowseFeed.ToCard`, `MediaCard`).

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::address::{Address, Resolver};
use super::artwork::{Art, SpoilerArtwork, WideArtRules, wide_art};
use super::collections::CollectionTarget;
use super::metadata::{Metadata, runtime};
use super::wire::{CatalogItem, CatalogItemUserState, Stamp};
use crate::card_overlay::{CardOverlayValue, CatalogValuesArgs, values_from_catalog};
use crate::dotnet::{eq_ignore_case, is_blank, lower, upper};

/// A card of a row in one shape. `Clone` copies the texts: only an edited card is ever cloned.
#[derive(Clone, Debug, Default)]
pub struct Card {
    pub content_id: String,
    pub kind: String,
    pub title: String,
    /// The episode's own title; `title` is then the series'.
    pub episode_title: Option<String>,
    pub overview: Option<String>,
    /// The picture in the row's shape.
    pub image: Option<Address>,
    /// The hero's picture.
    pub backdrop: Option<Address>,
    pub logo: Option<Address>,
    /// A wide card's art, which may be a logo or a poster that its picture doesn't show.
    pub art: Option<Art>,
    pub spoiler_artwork: Option<SpoilerArtwork>,
    /// 0..1 watched, for a started title.
    pub progress: Option<f64>,
    pub position_seconds: Option<f64>,
    pub episodes_left: Option<i64>,
    pub progress_updated_at: Option<Stamp>,
    pub play_content_id: Option<String>,
    pub series_id: Option<String>,
    pub in_watchlist: bool,
    pub favorite: bool,
    pub played: bool,
    pub resolution: Option<String>,
    pub audio_channels: Option<String>,
    pub video_codec: Option<String>,
    /// Absent on a collection's card.
    pub metadata: Option<Metadata>,
    /// What the badges can show. The original language is its code here; the landing puts in its name.
    pub overlay: BTreeMap<String, CardOverlayValue>,
    /// What a collection's card opens. Its content id names no title.
    pub collection: Option<CollectionTarget>,
}

impl Card {
    /// `wide` holds the rules for the art of a wide row's card; `None` makes a poster card.
    pub fn new(item: CatalogItem, wide: Option<&WideArtRules>, resolver: &Resolver) -> Self {
        let is_episode = item.kind.as_deref() == Some("episode");
        let of_series = |series: &Option<String>, own: &Option<String>| {
            let series = series.as_deref().filter(|_| is_episode);
            resolver.resolve(series.or(own.as_deref()))
        };
        let mut backdrop = of_series(&item.series_backdrop_url, &item.backdrop_url);
        let (image, art, spoiler_artwork) = match wide {
            Some(rules) => {
                let (art, spoiler) =
                    wide_art(&item, is_episode, rules, backdrop.as_ref(), resolver);
                (art.as_ref().and_then(Art::image).cloned(), art, spoiler)
            }
            None => {
                let poster = of_series(&item.series_poster_url, &item.poster_url);
                (poster, None, None)
            }
        };
        if let Some(spoiler) = &spoiler_artwork {
            backdrop = spoiler.select_backdrop(backdrop, shows_still(art.as_ref()));
        }

        let metadata = Some(Metadata::of(&item));
        let overlay = overlay_values(&item);
        let state = item.user_state.unwrap_or_default();
        let summary = item.overlay_summary.unwrap_or_default();
        let (title, episode_title) = match (is_episode, item.series_title) {
            (true, Some(series)) if !series.is_empty() => (Some(series), item.title),
            (true, _) => (item.title.clone(), item.title),
            (false, _) => (item.title, None),
        };
        Self {
            content_id: item.content_id.unwrap_or_default(),
            kind: item.kind.unwrap_or_default(),
            title: title.unwrap_or_default(),
            episode_title,
            overview: item.overview,
            image,
            backdrop,
            logo: resolver.resolve(item.logo_url.as_deref()),
            art,
            spoiler_artwork,
            progress: progress(item.position_seconds, item.duration_seconds),
            position_seconds: item.position_seconds,
            episodes_left: episodes_left(&state),
            progress_updated_at: item.progress_updated_at,
            play_content_id: item.play_content_id,
            series_id: item.series_id,
            in_watchlist: state.in_watchlist == Some(true),
            favorite: state.is_favorite == Some(true),
            played: state.played == Some(true),
            resolution: summary.resolution,
            audio_channels: summary.audio_channels,
            video_codec: summary.video_codec,
            metadata,
            overlay,
            collection: None,
        }
    }

    /// After the title was marked watched or unwatched (in C#: `LandingCard.WithPlayed`): there is no resume progress any
    /// more, so only the watched mark can reveal a protected still.
    pub fn clear_progress(&mut self, played: bool) {
        self.position_seconds = Some(0.0);
        self.progress = None;
        if let Some(spoiler) = &self.spoiler_artwork {
            self.art = spoiler.select(played);
            self.image = self.art.as_ref().and_then(Art::image).cloned();
            self.backdrop = spoiler.select_backdrop(self.backdrop.take(), played);
        }
    }

    /// Whether the card can stand for its show in a progress row (`Row::card_key`): the show's id.
    pub fn show_id(&self) -> Option<&str> {
        let is_episode = eq_ignore_case(Some(self.kind.trim()), "episode");
        let id = self.series_id.as_deref().filter(|_| is_episode);
        id.filter(|id| !is_blank(Some(id)))
    }

    /// The language code of the original_language badge.
    pub fn original_language(&self) -> Option<&str> {
        self.badge("original_language")?.key.as_deref()
    }

    /// What the badge `id` can show.
    pub fn badge(&self, id: &str) -> Option<&CardOverlayValue> {
        self.overlay.get(id)
    }

    /// Every fact the C# callers of `MediaCard` read.
    pub fn facts(&self) -> Value {
        let url = |address: &Option<Address>| address.as_ref().map(|a| a.url().to_owned());
        json!({
            "content_id": self.content_id,
            "type": self.kind,
            "title": self.title,
            "episode_title": self.episode_title,
            "overview": self.overview,
            "image_url": url(&self.image),
            "backdrop_url": url(&self.backdrop),
            "logo_url": url(&self.logo),
            "art": self.art.as_ref().map(|art| json!({
                "kind": art.kind.name(),
                "url": art.address.url(),
                "poster_url": url(&art.poster),
            })),
            "progress": self.progress,
            "position_seconds": self.position_seconds,
            "episodes_left": self.episodes_left,
            "progress_updated_at": self.progress_updated_at.as_ref().map(|stamp| &stamp.text),
            "play_content_id": self.play_content_id,
            "series_id": self.series_id,
            "in_watchlist": self.in_watchlist,
            "favorite": self.favorite,
            "played": self.played,
            "resolution": self.resolution,
            "audio_channels": self.audio_channels,
            "video_codec": self.video_codec,
            "metadata": self.metadata.as_ref().map(|metadata| json!({
                "content_rating": metadata.content_rating,
                "leading": metadata.leading,
                "ratings": metadata.ratings,
                "trailing": metadata.trailing,
            })),
            "collection": self.collection,
        })
    }
}

/// Whether the chosen art is the episode's still.
fn shows_still(art: Option<&Art>) -> bool {
    art.is_some_and(|art| art.kind == super::artwork::ArtKind::Still)
}

/// CardWatchStatus.of: a count only for a started, unfinished series or season; never on a watched one.
fn episodes_left(state: &CatalogItemUserState) -> Option<i64> {
    let started = state.played != Some(true) && state.watched_count.is_some_and(|n| n > 0);
    let left = state.unplayed_count.filter(|&left| started && left > 0)?;
    Some(left.min(9999))
}

fn progress(position: Option<f64>, duration: Option<f64>) -> Option<f64> {
    let (position, duration) = (position?, duration?);
    (position > 0.0 && duration > 0.0).then(|| (position / duration).min(1.0))
}

/// "4K" for 2160p, "8K" for 4320p, "1080P" otherwise (OverlayRegistry.prettyResolution, uppercased by the preset).
fn pretty_resolution(value: &str) -> Option<String> {
    let value = lower(value.trim());
    match value.as_str() {
        "" => None,
        "2160p" | "4k" | "uhd" => Some("4K".to_owned()),
        "4320p" | "8k" => Some("8K".to_owned()),
        other => Some(upper(other)),
    }
}

/// `CardOverlayValues.FromCatalog`, with the original language's code for its name.
fn overlay_values(item: &CatalogItem) -> BTreeMap<String, CardOverlayValue> {
    let none = Default::default();
    let overlay = item.overlay_summary.as_ref().unwrap_or(&none);
    let availability = item.availability.as_ref();
    values_from_catalog(&CatalogValuesArgs {
        raw_resolution: overlay.resolution.clone(),
        pretty_resolution: overlay.resolution.as_deref().and_then(pretty_resolution),
        hdr: overlay.hdr.clone(),
        audio: overlay.audio.clone(),
        audio_channels: overlay.audio_channels.clone(),
        video_codec: overlay.video_codec.clone(),
        container: overlay.container.clone(),
        aspect_ratio: overlay.aspect_ratio.clone(),
        release_type: overlay.release_type.clone(),
        edition: overlay.edition.clone(),
        multi_audio: overlay.multi_audio,
        multi_sub: overlay.multi_sub,
        rating_imdb: item.rating_imdb,
        rating_tmdb: item.rating_tmdb,
        rating_rt_critic: item.rating_rt_critic.map(|rating| rating as f64),
        rating_rt_audience: item.rating_rt_audience.map(|rating| rating as f64),
        content_rating: item.content_rating.clone(),
        advisory_age: item.advisory_age,
        year: item.year,
        runtime_label: runtime(item.runtime),
        original_language: item.original_language.clone(),
        original_language_name: item.original_language.clone(),
        studios: item.studios.clone(),
        networks: item.networks.clone(),
        show_status: item.show_status.clone(),
        availability_have: availability.and_then(|a| a.have),
        availability_total: availability.and_then(|a| a.total),
    })
}
