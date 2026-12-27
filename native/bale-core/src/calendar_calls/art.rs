//! A card's art: an episode's own still, its series' wide art, the title's logo over the poster, the poster (ui-pages.md
//! B.2 item 6; in C#: `CalendarArtwork`).

use serde::{Deserialize, Serialize};

use super::memory::ArtMemory;
use crate::api::{Api, ApiError, encoded};
use crate::artwork_settings::{ArtworkSettings, EpisodeImages};
use crate::catalog::address::{Address, Resolver};
use crate::catalog::artwork::{Art, in_order, started};
use crate::catalog::wire::ArtDetail;
use crate::page_calls::{Widths, read_answer};

#[derive(Deserialize)]
pub struct ArtArguments {
    pub card: ArtCard,
    pub widths: Widths,
    pub settings: ArtworkSettings,
}

/// What a card's art depends on: the month hands it out (`wanted`) and the call `calendar.art` takes it back.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ArtCard {
    pub id: String,
    /// Trimmed, in lower case.
    #[serde(rename = "type")]
    pub kind: String,
    pub series_id: Option<String>,
    pub watched: bool,
    /// The calendar's own picture.
    pub poster: Option<Address>,
}

/// The answer of `calendar.art`, which the month's edit `art` takes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CardArt {
    /// None: the card has no picture.
    pub art: Option<Art>,
    /// Something couldn't be read, so another visit may find better art.
    pub stand_in: bool,
}

/// What the art of every card of a visit depends on.
pub struct ArtRules {
    show_title_art: bool,
    episode_images: EpisodeImages,
    width: i32,
    logo_width: i32,
}

/// A detail to read.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Lookup {
    id: String,
    width: i32,
    part: Part,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Part {
    Episode,
    /// A movie or a series.
    Title {
        logo_width: i32,
    },
}

/// What a card shows of a detail. Empty for a release the server has no title for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Detail {
    still: Option<Address>,
    /// None when the detail says nothing about the viewer's progress.
    started: Option<bool>,
    wide: Option<Address>,
    logo: Option<Address>,
}

/// The call `calendar.art`.
pub fn art(api: Api, memory: &ArtMemory, arguments: &ArtArguments) -> Result<CardArt, ApiError> {
    let rules = ArtRules::new(&arguments.widths, arguments.settings);
    choose(&arguments.card, &rules, |lookup| memory.read(api, &lookup))
}

/// Chooses by what `read` finds: None for a detail that can't be read now, an error to end it.
pub fn choose<E>(
    card: &ArtCard,
    rules: &ArtRules,
    read: impl Fn(Lookup) -> Result<Option<Detail>, E>,
) -> Result<CardArt, E> {
    let mut stand_in = false;
    let mut detail = |lookup: Option<Lookup>| {
        let Some(lookup) = lookup else {
            return Ok(Detail::default());
        };
        let found = read(lookup)?;
        stand_in |= found.is_none();
        Ok(found.unwrap_or_default())
    };
    let own = detail(rules.of_episode(card))?;
    // Without progress of its own in the detail, the calendar's watched mark counts, and it let the read through.
    let is_hidden = rules.hides_unwatched() && own.started == Some(false);
    let still = own.still.filter(|_| !is_hidden);
    let mut art = in_order(still, own.wide, || None, || None);
    if art.is_none() {
        let title = detail(rules.of_title(card))?;
        let logo = || title.logo.filter(|_| rules.show_title_art);
        art = in_order(None, title.wide, logo, || card.poster.clone());
    }
    Ok(CardArt { art, stand_in })
}

impl CardArt {
    /// The address of the art has run out. The poster is the calendar's own: no detail can renew it.
    pub fn has_expired(&self, now: i64) -> bool {
        let read = self.art.as_ref().filter(|art| art.is_from_detail());
        read.is_some_and(|art| art.address.has_expired(now))
    }
}

impl ArtRules {
    pub fn new(widths: &Widths, settings: ArtworkSettings) -> Self {
        Self {
            show_title_art: settings.title_art.unwrap_or(true),
            episode_images: settings.episode_images,
            width: widths.backdrop,
            logo_width: widths.logo,
        }
    }

    fn hides_unwatched(&self) -> bool {
        self.episode_images == EpisodeImages::HideUnwatched
    }

    fn of_episode(&self, card: &ArtCard) -> Option<Lookup> {
        let shows_still = card.kind == "episode" && (!self.hides_unwatched() || card.watched);
        shows_still.then(|| Lookup {
            id: card.id.clone(),
            width: self.width,
            part: Part::Episode,
        })
    }

    fn of_title(&self, card: &ArtCard) -> Option<Lookup> {
        let id = match card.kind.as_str() {
            "episode" | "season_premiere" => card.series_id.as_deref()?.trim(),
            "movie" => card.id.as_str(),
            _ => return None,
        };
        (!id.is_empty()).then(|| Lookup {
            id: id.to_owned(),
            width: self.width,
            part: Part::Title {
                logo_width: self.logo_width,
            },
        })
    }
}

impl Lookup {
    pub fn ask(&self, api: Api) -> Result<Detail, ApiError> {
        let path = format!("/api/v2/catalog/items/{}", encoded(&self.id));
        let width = self.width.to_string();
        let picture = match self.part {
            Part::Episode => ("poster_width", width.clone()),
            Part::Title { logo_width } => ("logo_width", logo_width.to_string()),
        };
        let query = [("backdrop_width", width.as_str()), (picture.0, &picture.1)];
        let body = match api.get_bytes(&path, &query) {
            // A release may have no title in the viewer's libraries.
            Err(ApiError::Refused(refusal)) if refusal.status == 404 => {
                return Ok(Detail::default());
            }
            answer => answer?,
        };
        if body.is_empty() {
            return Err(ApiError::Unreadable);
        }
        let resolver = Resolver::new(api.server);
        Ok(Detail::of(&read_answer(&body)?, self.part, &resolver))
    }
}

impl Detail {
    fn of(detail: &ArtDetail, part: Part, resolver: &Resolver) -> Self {
        let resolve = |url: &Option<String>| resolver.resolve(url.as_deref());
        if part != Part::Episode {
            return Self {
                wide: resolve(&detail.backdrop_url),
                logo: resolve(&detail.logo_url),
                ..Self::default()
            };
        }
        if detail.kind.as_deref() != Some("episode") {
            return Self::default();
        }
        // The server's catalogItemCardOf puts an episode detail's still in the poster slot; older details did so
        // before they said which picture it is.
        let backdrop = resolve(&detail.backdrop_url)
            .filter(|_| detail.backdrop_is_episode_still == Some(true));
        let poster = || {
            resolve(&detail.poster_url).filter(|_| detail.poster_is_episode_still != Some(false))
        };
        let progress = detail.user_data.as_ref();
        let state = detail.user_state.as_ref();
        Self {
            still: backdrop.or_else(poster),
            started: started(
                progress
                    .and_then(|progress| progress.played)
                    .or_else(|| state.and_then(|state| state.played)),
                progress.and_then(|progress| progress.is_in_progress),
                progress
                    .and_then(|progress| progress.position_seconds)
                    .or(detail.position_seconds),
            ),
            wide: resolve(&detail.series_backdrop_url),
            logo: None,
        }
    }

    pub fn has_expired(&self, now: i64) -> bool {
        let addresses = [&self.still, &self.wide, &self.logo];
        let mut addresses = addresses.into_iter().flatten();
        addresses.any(|address| address.has_expired(now))
    }
}

/// For the tests of the memory.
#[cfg(test)]
impl Lookup {
    pub fn movie(id: &str) -> Self {
        Self {
            id: id.into(),
            width: 1,
            part: Part::Title { logo_width: 1 },
        }
    }
}

#[cfg(test)]
impl Detail {
    pub fn with_wide(url: &str) -> Self {
        Self {
            wide: Resolver::new("https://s").resolve(Some(url)),
            ..Self::default()
        }
    }
}

#[cfg(test)]
mod tests;
