//! A title as Requests shows it on a card: a request of the viewer's own, or a title of a discover shelf or of "More like
//! this"; with the hero that the list has for it.

use std::collections::HashMap;
use std::sync::Arc;

use serde::Serialize;

use super::memory::TitleId;
use super::own_requests::OwnRequest;
use super::rules::{media_state, text_of};
use crate::catalog::address::Address;
use crate::catalog::grid_json::Face;
use crate::catalog::hero::Hero;
use crate::catalog::metadata::{Metadata, facts, raw_ratings};
use crate::catalog::ratings::{ScoreBox, score_boxes};
use crate::catalog::wire::requests::RequestResult;
use crate::dotnet::is_blank;
use crate::request_detail::{DetailArgs, snapshot};
use crate::request_presentation::{
    Display, MediaState, Progress, media_type_label, title_progress,
};

#[derive(Debug)]
pub struct RequestCard {
    /// Of a request or a title: a title on two shelves has two cards of one key.
    pub key: String,
    /// Empty and 0 where the server doesn't say.
    pub id: TitleId,
    pub title: String,
    pub year: Option<i64>,
    pub overview: Option<String>,
    pub poster: Option<Address>,
    pub backdrop: Option<Address>,
    /// None: it can be requested.
    pub progress: Option<Progress>,
    pub library_content_id: Option<String>,
    pub vote_average: Option<f64>,
    /// On a card of the viewer's own requests, as it was when the list was read.
    pub own: Option<Arc<OwnRequest>>,
}

/// What the hero of a card shows once its title was read.
#[derive(Debug)]
pub struct LoadedTitle {
    pub title: String,
    pub details: String,
    /// The part `details` starts with; empty without one.
    pub credit: String,
    pub vote_average: Option<f64>,
    /// Of the same title in the library.
    pub logo: Option<Address>,
}

/// As `bale_ui_landing_set_hero` reads it.
#[derive(Serialize)]
pub struct HeroUpdate<'a> {
    id: &'a str,
    metadata: Vec<String>,
    ratings: Vec<ScoreBox>,
    details: String,
    credit: &'a str,
    logo: Option<&'a str>,
}

/// TMDB's picture sizes for what the page shows.
#[derive(Clone, Copy)]
pub enum Size {
    Poster,
    Backdrop,
}

/// A path of TMDB's, or an address on the web.
pub fn picture(path: Option<&str>, size: Size) -> Option<Address> {
    let path = path?;
    if !path.starts_with('/') {
        return Address::web(path);
    }
    let size = match size {
        Size::Poster => "w500",
        Size::Backdrop => "w780",
    };
    Address::web(&format!("https://image.tmdb.org/t/p/{size}{path}"))
}

/// The address behind each picture key. One picture may have several: the last one counts, as on a landing.
pub fn addresses<'a>(
    keys: &[String],
    all: impl Iterator<Item = &'a Address>,
) -> Vec<Option<&'a str>> {
    let all: HashMap<&str, &str> = all.map(|address| (address.key(), address.url())).collect();
    let address = |key: &String| all.get(key.as_str()).copied();
    keys.iter().map(address).collect()
}

impl RequestCard {
    pub fn of_own(own: &Arc<OwnRequest>) -> Self {
        Self {
            key: format!("request:{}", own.id()),
            id: own.title.clone(),
            title: own.name.clone().unwrap_or_default(),
            year: own.year,
            overview: own.overview.clone(),
            poster: picture(own.poster_path.as_deref(), Size::Poster),
            backdrop: picture(own.backdrop_path.as_deref(), Size::Backdrop),
            progress: Some(own.progress.clone()),
            library_content_id: own.library_content_id.clone(),
            vote_average: None,
            own: Some(Arc::clone(own)),
        }
    }

    pub fn of_result(result: &RequestResult) -> Self {
        let id = TitleId {
            media_type: result.media_type.clone().unwrap_or_default(),
            tmdb_id: result.tmdb_id.unwrap_or_default(),
        };
        let request = result.request.as_ref().map(media_state);
        Self {
            key: match result.tmdb_id {
                Some(tmdb_id) => format!("tmdb:{}:{tmdb_id}", id.media_type),
                None => format!("tmdb:{}:", id.media_type),
            },
            id,
            title: result.title.clone().unwrap_or_default(),
            year: result.year,
            overview: result.overview.clone(),
            poster: picture(result.poster_path.as_deref(), Size::Poster),
            backdrop: picture(result.backdrop_path.as_deref(), Size::Backdrop),
            progress: title_progress(result.availability.as_deref(), request.as_ref()),
            library_content_id: result.library_content_id.clone(),
            vote_average: result.vote_average,
            own: None,
        }
    }

    fn is_in_library(&self) -> bool {
        let progress = self.progress.as_ref();
        progress.is_some_and(|progress| progress.display == Display::InLibrary)
    }

    /// The title of the library that Select opens; None: Select opens the title's request page.
    pub fn library(&self) -> Option<&str> {
        let id = self
            .library_content_id
            .as_deref()
            .filter(|id| !is_blank(Some(id)));
        id.filter(|_| self.is_in_library())
    }

    /// A poster without file badges; a title in the library carries the check (ui-pages.md B.1).
    pub fn face(&self) -> Face<'_> {
        let year = self.year.filter(|&year| year > 0);
        let year = year.map(|year| year.to_string());
        let in_library = self.is_in_library().then_some("In your library");
        let name = [Some(self.title.as_str()), year.as_deref(), in_library];
        let name: Vec<&str> = name.into_iter().flatten().collect();
        let poster = self.poster.as_ref().map(Address::key);
        let mut face = Face::plain(&*self.key, &*self.title, poster);
        face.name = name.join(", ").into();
        face.watched = in_library.is_some();
        face
    }

    /// The list's hero for this card (ui-pages.md B.2 item 12). The picture, the synopsis and the metadata line stay the
    /// card's once its title was read.
    pub fn hero<'a>(&'a self, loaded: Option<&'a LoadedTitle>) -> Hero<'a> {
        let media_type = &self.id.media_type;
        let mut leading = facts(Some(media_type), None, self.year, None, None);
        leading.push(media_type_label(media_type).to_owned());
        let vote_average = loaded.map_or(self.vote_average, |title| title.vote_average);
        let metadata = Metadata {
            leading,
            ratings: raw_ratings(None, vote_average),
            ..Metadata::default()
        };
        Hero {
            logo: loaded.and_then(|title| Some(title.logo.as_ref()?.key())),
            backdrop: self.backdrop.as_ref().map(Address::key),
            metadata: metadata.texts(),
            ratings: score_boxes(&metadata.ratings),
            synopsis: self.overview.clone().unwrap_or_default(),
            details: loaded.map_or_else(|| self.details(), |title| title.details.clone()),
            credit: loaded.map_or("", |title| &title.credit),
            ..Hero::titled(loaded.map_or(&self.title, |title| &title.title))
        }
    }

    pub fn hero_update<'a>(&'a self, loaded: &'a LoadedTitle) -> HeroUpdate<'a> {
        let hero = self.hero(Some(loaded));
        HeroUpdate {
            id: &self.key,
            metadata: hero.metadata,
            ratings: hero.ratings,
            details: hero.details,
            credit: hero.credit,
            logo: hero.logo,
        }
    }

    /// The details line as far as the card knows it. Someone else's request looks like the server's word for one.
    fn details(&self) -> String {
        let requested = |state: &str| {
            Some(MediaState {
                state: Some(state.to_owned()),
                reason: Some("already_requested".to_owned()),
                ..MediaState::default()
            })
        };
        let display = self.progress.as_ref().map(|progress| progress.display);
        let known = DetailArgs {
            availability: self.is_in_library().then(|| "available".to_owned()),
            request: match display {
                _ if self.own.is_some() => None,
                Some(Display::Pending) => requested("pending"),
                Some(Display::OnTheWay) => requested("processing"),
                _ => None,
            },
            record: self.own.as_ref().map(|own| own.record.clone()),
            ..DetailArgs::default()
        };
        text_of(&snapshot(&known).landing_details_line)
    }
}
