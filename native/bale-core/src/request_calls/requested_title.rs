//! A title that can be requested, as its page shows it (docs/ui/ui-pages.md B.2 item 11): what the server says of it, with
//! what the memory knows of the viewer's request for it.

use std::sync::Arc;
use std::time::Instant;

use super::card::{LoadedTitle, RequestCard, Size, addresses, picture};
use super::memory::{Standing, TitleId, Viewer};
use super::own_requests::OwnRequest;
use super::writes::NewRequest;
use crate::catalog::address::Address;
use crate::catalog::hero::Hero;
use crate::catalog::metadata::{Metadata, facts, raw_ratings, source_tokens};
use crate::catalog::ratings::score_boxes;
use crate::catalog::synopsis_reader::ReaderContent;
use crate::catalog::wire::requests::RequestDetail;
use crate::dotnet::{is_blank, non_empty, upper};
use crate::request_detail::{Action, DetailArgs, PrimaryAction, snapshot};
use crate::request_presentation::{MediaState, can_request};

/// It never changes: an answered follow makes a new one that shares the server's answer. What became of a request is the
/// memory's to say at the moment it is asked.
#[derive(Clone, Debug)]
pub struct RequestedTitle {
    viewer: Viewer,
    id: TitleId,
    detail: Arc<RequestDetail>,
    /// How the title stands with the server. The answer to a follow replaces what `detail` says of it.
    request: MediaState,
    backdrop: Option<Address>,
    recommendations: Arc<[RequestCard]>,
}

/// What only the page knows of the title.
#[derive(Clone, Copy, Debug, Default)]
pub struct Doing<'a> {
    /// The day of [`RequestedTitle::requested_at`], as the console writes it.
    pub day: Option<&'a str>,
    /// The viewer's request is on its way.
    pub submitting: bool,
    /// Its cancellation is.
    pub cancelling: bool,
}

/// How the title stands at one moment.
#[derive(Clone, Debug, Default)]
pub struct Shown {
    /// The buttons, in their order.
    pub actions: Vec<Action>,
    /// The title that Open in Library opens.
    pub library: Option<String>,
    /// The request that Cancel takes back; None while it can't be.
    pub cancel: Option<String>,
    details: String,
    credit: String,
}

impl RequestedTitle {
    pub(super) fn new(viewer: Viewer, id: TitleId, detail: RequestDetail) -> Self {
        let recommendations = detail.recommendations.iter().flat_map(|results| &results.0);
        let recommendations = recommendations
            .filter(|result| can_request(result.media_type.as_deref()))
            .map(RequestCard::of_result);
        Self {
            viewer,
            id,
            request: detail
                .request
                .as_ref()
                .map(MediaState::from)
                .unwrap_or_default(),
            backdrop: picture(detail.backdrop_path.as_deref(), Size::Backdrop),
            recommendations: recommendations.collect(),
            detail: Arc::new(detail),
        }
    }

    /// The address behind each picture key of a drawing; None for a key it doesn't have.
    pub fn pictures(&self, keys: Vec<String>) -> Vec<(String, Option<Address>)> {
        let posters = self.recommendations.iter().map(|card| &card.poster);
        let all = posters.chain([&self.backdrop]);
        addresses(keys, all.filter_map(Option::as_ref))
    }

    /// "More like this".
    pub fn recommendations(&self) -> &[RequestCard] {
        &self.recommendations
    }

    /// Whether the server lets the viewer request anything, as far as is known now.
    pub fn is_enabled(&self) -> bool {
        let state = self.viewer.state();
        state.is_ok_and(|state| state.features().enabled)
    }

    /// The title as a follow was answered; None: it isn't followed any more.
    pub fn with_follow(&self, answered: Option<MediaState>) -> Self {
        let before = self.request.clone();
        let request = match answered {
            Some(state) => MediaState {
                request_id: state.request_id.or(before.request_id),
                ..state
            },
            None => MediaState {
                following: Some(false),
                ..before
            },
        };
        Self {
            request,
            ..self.clone()
        }
    }

    pub fn title(&self) -> &str {
        self.detail.title.as_deref().unwrap_or_default()
    }

    /// What the server says, with `own` as the viewer's request for the title.
    fn facts(&self, own: Option<&OwnRequest>) -> DetailArgs {
        let detail = &self.detail;
        let creators = detail.creators.iter().flat_map(|creators| &creators.0);
        DetailArgs {
            availability: detail.availability.clone(),
            request: Some(self.request.clone()),
            library_content_id: detail.library_content_id.clone(),
            director: detail.director.clone(),
            creators: creators.cloned().collect(),
            record: own.map(|own| own.record.clone()),
            ..DetailArgs::default()
        }
    }

    /// Nothing for a viewer who left.
    fn standing(&self) -> Standing {
        let Ok(mut state) = self.viewer.state() else {
            return Standing::default();
        };
        state.standing(&self.id, Instant::now(), |own| {
            snapshot(&self.facts(own)).primary_action == PrimaryAction::Request
        })
    }

    /// The title as it stands at this moment.
    fn now(&self, standing: &Standing) -> DetailArgs {
        DetailArgs {
            follow_supported: standing.follow_supported,
            submission_unconfirmed: standing.submission_held,
            cancel_unconfirmed: standing.cancellation_held,
            ..self.facts(standing.own.as_deref())
        }
    }

    /// When the viewer requested it: a drawing names the day.
    pub fn requested_at(&self) -> Option<String> {
        let own = self.standing().own?;
        Some(own.created_at.as_ref()?.text.clone())
    }

    pub fn shown(&self, doing: Doing) -> Shown {
        let standing = self.standing();
        let now = snapshot(&DetailArgs {
            requested_day: doing.day.map(str::to_owned),
            is_submitting: doing.submitting,
            is_cancelling: doing.cancelling,
            ..self.now(&standing)
        });
        let library = self.detail.library_content_id.clone();
        let own = standing.own.filter(|_| now.can_cancel);
        Shown {
            actions: now.actions,
            library: library.filter(|_| now.opens_library),
            cancel: own.map(|own| own.id().to_owned()),
            details: now.details_line,
            credit: now.credit.unwrap_or_default(),
        }
    }

    fn metadata(&self) -> Metadata {
        let detail = &self.detail;
        let media_type = Some(self.id.media_type.as_str());
        Metadata {
            content_rating: non_empty(detail.content_rating.as_deref()).map(upper),
            leading: facts(
                media_type,
                None,
                detail.year,
                detail.runtime,
                detail.number_of_seasons,
            ),
            ratings: raw_ratings(None, detail.vote_average),
            trailing: source_tokens(media_type, detail.genres.as_deref().unwrap_or_default()),
        }
    }

    /// `alert`: why the last action failed; empty for none.
    pub fn hero<'a>(&'a self, shown: &'a Shown, alert: &'a str) -> Hero<'a> {
        let metadata = self.metadata();
        Hero {
            backdrop: self.backdrop.as_ref().map(Address::key),
            metadata: metadata.texts(),
            ratings: score_boxes(&metadata.ratings),
            synopsis: self.detail.overview.clone().unwrap_or_default(),
            details: shown.details.clone(),
            credit: &shown.credit,
            alert,
            ..Hero::titled(self.title())
        }
    }

    /// What a press of Request sends; None while the title can't be requested.
    pub fn new_request(&self) -> Option<NewRequest> {
        let now = snapshot(&self.now(&self.standing()));
        let is_allowed = can_request(Some(&self.id.media_type))
            && self.id.tmdb_id > 0
            && now.primary_action == PrimaryAction::Request
            && self
                .viewer
                .state()
                .ok()?
                .allows_create(&self.id, Instant::now());
        let detail = &self.detail;
        is_allowed.then(|| NewRequest {
            backdrop_path: detail.backdrop_path.clone(),
            imdb_id: detail.imdb_id.clone(),
            media_type: self.id.media_type.clone(),
            overview: detail.overview.clone(),
            poster_path: detail.poster_path.clone(),
            title: self.title().to_owned(),
            tmdb_id: self.id.tmdb_id,
            tvdb_id: detail.tvdb_id,
            year: detail.year,
        })
    }

    /// The whole synopsis (PM-Movie-2); None when there is nothing to read.
    pub fn reader(&self) -> Option<ReaderContent<'_>> {
        let facts = self.metadata().plain_text();
        let overview = self.detail.overview.as_deref();
        Some(ReaderContent {
            title: self.title(),
            facts: (!is_blank(Some(&facts))).then_some(facts),
            tagline: None,
            synopsis: overview.filter(|text| !is_blank(Some(text)))?,
        })
    }

    /// What the list's hero takes of this title.
    pub fn loaded_title(&self, logo: Option<Address>) -> LoadedTitle {
        let now = snapshot(&self.now(&self.standing()));
        LoadedTitle {
            title: self.title().to_owned(),
            details: now.landing_details_line,
            credit: now.credit.unwrap_or_default(),
            vote_average: self.detail.vote_average,
            logo,
        }
    }
}

#[cfg(test)]
pub mod tests;
