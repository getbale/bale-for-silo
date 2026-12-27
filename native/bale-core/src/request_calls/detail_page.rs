//! The page of a title that can be requested (docs/ui/ui-pages.md B.2 item 11): what the server says of the title, with
//! what the memory knows of the viewer's request for it.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use super::card::{LoadedTitle, RequestCard, Size, addresses, picture};
use super::memory::{Standing, TitleId, Viewer};
use super::own_requests::OwnRequest;
use super::writes::NewRequest;
use crate::catalog::address::Address;
use crate::catalog::grid_json::Face;
use crate::catalog::hero::Hero;
use crate::catalog::metadata::{Metadata, facts, raw_ratings, source_tokens};
use crate::catalog::ratings::score_boxes;
use crate::catalog::synopsis_reader::ReaderContent;
use crate::catalog::title_json::Action;
use crate::catalog::wire::requests::RequestDetail;
use crate::catalog::{answer, argument};
use crate::dotnet::{is_blank, non_empty, upper};
use crate::request_detail::{
    self, ActionKind, DetailArgs, DetailSnapshot, PrimaryAction, snapshot,
};
use crate::request_presentation::{MediaState, can_request};

/// It never changes: an edit makes a new one that shares the server's answer. What became of a request is the memory's to
/// say at the moment it is asked.
#[derive(Clone, Debug)]
pub struct RequestDetailPage {
    viewer: Viewer,
    id: TitleId,
    detail: Arc<RequestDetail>,
    /// How the title stands with the server. The answer to a follow replaces what `detail` says of it.
    request: MediaState,
    backdrop: Option<Address>,
    recommendations: Arc<Vec<RequestCard>>,
}

#[derive(Deserialize)]
struct DrawOptions {
    /// `dates` as the console writes their days.
    days: HashMap<String, String>,
    submitting: bool,
    cancelling: bool,
    /// Why the last action failed.
    alert: Option<String>,
}

/// The drawing, and what the page needs to know of what it shows.
#[derive(Serialize)]
struct Drawn<'a> {
    drawing: Drawing<'a>,
    /// The title that Open in Library opens.
    library: Option<&'a str>,
    /// The request that Cancel takes back.
    cancel: Option<&'a str>,
    actions: Vec<ActionFacts<'a>>,
    cards: Vec<CardFacts<'a>>,
}

/// What `bale_ui_detail_set` reads.
#[derive(Serialize)]
struct Drawing<'a> {
    /// No poster here has badges.
    badge_style: Option<()>,
    hero: Hero<'a>,
    actions: Vec<Action>,
    sections: Vec<Rail<'a>>,
}

/// "More like this". Without a kind: `bale_ui` keeps the place in a section of a kind when its cards change.
#[derive(Serialize)]
struct Rail<'a> {
    title: &'static str,
    count: Option<String>,
    shape: &'static str,
    cards: Vec<Face<'a>>,
}

#[derive(Serialize)]
struct ActionFacts<'a> {
    kind: &'static str,
    label: &'a str,
    icon: Option<&'static str>,
    /// The title is followed.
    on: bool,
    /// The status pill only says something (PM-Req-1).
    focusable: bool,
}

#[derive(Serialize)]
struct CardFacts<'a> {
    key: &'a str,
    /// Select opens this title of the library, else the title's request page (PM-Req-4).
    library: Option<&'a str>,
    #[serde(rename = "type")]
    media_type: &'a str,
    tmdb_id: i64,
}

#[derive(Deserialize)]
struct PictureKeys {
    keys: Vec<String>,
}

impl RequestDetailPage {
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
            recommendations: Arc::new(recommendations.collect()),
            detail: Arc::new(detail),
        }
    }

    pub fn answer(&self, name: &str, input: &[u8]) -> Option<Result<Vec<u8>, String>> {
        Some(match name {
            "dates" => answer(name, input, |(): ()| self.dates()),
            "draw" => argument(name, input).and_then(|options| self.draw(&options)),
            "create" => answer(name, input, |(): ()| self.new_request()),
            "reader" => answer(name, input, |(): ()| self.reader()),
            "pictures" => answer(name, input, |asked: PictureKeys| {
                let posters = self.recommendations.iter().map(|card| &card.poster);
                let all = posters.chain([&self.backdrop]);
                let found = addresses(asked.keys, all.filter_map(Option::as_ref));
                let urls = found
                    .into_iter()
                    .map(|(_, address)| Some(address?.url().to_owned()));
                urls.collect::<Vec<_>>()
            }),
            _ => return None,
        })
    }

    /// Applies the edit `name`; None when the page has no such edit.
    pub fn edit(&self, name: &str, input: &[u8]) -> Option<Result<Self, String>> {
        (name == "request").then(|| argument(name, input).map(|state| self.with_follow(state)))
    }

    /// The title as a follow was answered; None: it isn't followed any more.
    fn with_follow(&self, answered: Option<MediaState>) -> Self {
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

    fn title(&self) -> &str {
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

    /// The times of which a drawing names the day.
    fn dates(&self) -> Vec<String> {
        let created = self.standing().own;
        let created = created.and_then(|own| Some(own.created_at.as_ref()?.text.clone()));
        created.into_iter().collect()
    }

    fn draw(&self, options: &DrawOptions) -> Result<Vec<u8>, String> {
        let standing = self.standing();
        let own = standing.own.as_deref();
        let created = own.and_then(|own| own.created_at.as_ref());
        let shown = snapshot(&DetailArgs {
            requested_day: created.and_then(|at| options.days.get(&at.text).cloned()),
            is_submitting: options.submitting,
            is_cancelling: options.cancelling,
            ..self.now(&standing)
        });
        let library = self.detail.library_content_id.as_deref();
        let alert = options.alert.as_deref().unwrap_or_default();
        let drawn = Drawn {
            drawing: Drawing {
                badge_style: None,
                hero: self.hero(&shown, alert),
                actions: shown.actions.iter().map(drawn_action).collect(),
                sections: self.rail().into_iter().collect(),
            },
            library: library.filter(|_| shown.opens_library),
            cancel: own.filter(|_| shown.can_cancel).map(OwnRequest::id),
            actions: shown.actions.iter().map(ActionFacts::of).collect(),
            cards: self.recommendations.iter().map(CardFacts::of).collect(),
        };
        serde_json::to_vec(&drawn).map_err(|_| "draw: the drawing is not JSON".to_owned())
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

    fn hero<'a>(&'a self, shown: &'a DetailSnapshot, alert: &'a str) -> Hero<'a> {
        let metadata = self.metadata();
        Hero {
            backdrop: self.backdrop.as_ref().map(Address::key),
            metadata: metadata.texts(),
            ratings: score_boxes(&metadata.ratings),
            synopsis: self.detail.overview.clone().unwrap_or_default(),
            details: shown.details_line.clone(),
            credit: shown.credit.as_deref().unwrap_or_default(),
            alert,
            ..Hero::titled(self.title())
        }
    }

    /// None without recommendations: no heading stands alone.
    fn rail(&self) -> Option<Rail<'_>> {
        let cards: Vec<Face> = self.recommendations.iter().map(RequestCard::face).collect();
        (!cards.is_empty()).then_some(Rail {
            title: "More like this",
            count: None,
            shape: "poster",
            cards,
        })
    }

    /// What `requests.create` takes; None while the title can't be requested.
    fn new_request(&self) -> Option<NewRequest> {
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
    fn reader(&self) -> Option<ReaderContent<'_>> {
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

impl<'a> CardFacts<'a> {
    fn of(card: &'a RequestCard) -> Self {
        Self {
            key: &card.key,
            library: card.library(),
            media_type: &card.id.media_type,
            tmdb_id: card.id.tmdb_id,
        }
    }
}

impl<'a> ActionFacts<'a> {
    fn of(action: &'a request_detail::Action) -> Self {
        Self {
            kind: name_of(action.kind),
            label: &action.label,
            icon: action.icon,
            on: action.on,
            focusable: action.kind != ActionKind::Status,
        }
    }
}

fn drawn_action(action: &request_detail::Action) -> Action {
    let mut drawn = Action::new(name_of(action.kind), action.label.clone());
    drawn.on = action.on;
    drawn.icon = action.icon;
    drawn
}

/// As `bale_ui` and the page's keys know the action.
fn name_of(kind: ActionKind) -> &'static str {
    match kind {
        ActionKind::Request => "request",
        ActionKind::Requesting => "requesting",
        ActionKind::RequestAgain => "request-again",
        ActionKind::OpenInLibrary => "open",
        ActionKind::Status => "status",
        ActionKind::Cancel => "cancel",
        ActionKind::Follow => "follow",
    }
}

#[cfg(test)]
pub mod tests;
