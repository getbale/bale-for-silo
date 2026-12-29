//! The titles that a search finds and the library doesn't have, for the viewer to request (docs/ui/behavior-spec.md
//! PM-Search-2 and PM-Search-3).

use std::collections::HashSet;

use super::answers;
use super::card::{RequestCard, addresses};
use super::memory::{RequestsMemory, State, Viewer};
use super::own_requests::OwnRequest;
use crate::api::{Api, ApiError};
use crate::catalog::address::Address;
use crate::catalog::wire::requests::{FoundPage, RequestResult};
use crate::dotnet::is_blank;
use crate::page_calls::read_answer;
use crate::request_presentation::{Display, Progress};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchArguments {
    pub viewer: u64,
    /// Not blank: the server refuses that.
    pub query: String,
    /// "movie" or "series"; None: both.
    pub kind: Option<String>,
    /// From 1 on.
    pub page: i64,
}

/// One page of the server's answer, without what the library has. It can be empty while more follow.
#[derive(Debug)]
pub struct FoundTitles {
    viewer: Viewer,
    titles: Vec<RequestableTitle>,
    has_more: bool,
}

#[derive(Debug)]
struct RequestableTitle {
    card: RequestCard,
    /// The request under way is the viewer's own.
    is_requested: bool,
    /// [`State::changes`] when the server was asked: once it is another one, the memory knows better.
    changes: u64,
}

/// The pages read of one search. The titles stay as they were read; what a request can have done to one is the memory's to
/// say at the moment it is asked. The default has none.
#[derive(Debug, Default)]
pub struct RequestableTitles {
    viewer: Viewer,
    titles: Vec<RequestableTitle>,
}

pub fn search(
    api: Api,
    memory: &RequestsMemory,
    arguments: &SearchArguments,
) -> Result<FoundTitles, ApiError> {
    let viewer = memory.viewer(arguments.viewer)?;
    let changes = viewer.state()?.changes();
    let page = arguments.page.to_string();
    let query = [
        ("q", arguments.query.as_str()),
        ("media_type", arguments.kind.as_deref().unwrap_or("all")),
        ("page", &page),
    ];
    let answer = answers::read(api, "/api/v2/requests/search", &query);
    viewer.check()?;
    found(viewer, changes, arguments.page, read_answer(&answer?)?)
}

/// What the viewer can request of page `page` of an answer. `changes`: the memory's when the server was asked.
pub(super) fn found(
    viewer: Viewer,
    changes: u64,
    page: i64,
    answer: FoundPage,
) -> Result<FoundTitles, ApiError> {
    let results = answer.results.ok_or(ApiError::Invalid(
        "The server returned an incomplete request search.",
    ))?;
    let titles = results.0.iter().filter_map(|result| {
        let is_known =
            result.tmdb_id.is_some_and(|id| id > 0) && !is_blank(result.title.as_deref());
        let card = RequestCard::of_result(result);
        let counts = is_known && !is_in_library(result) && card.has_request_page();
        let request = result.request.as_ref();
        counts.then(|| RequestableTitle {
            is_requested: request.and_then(|request| request.requested_by_viewer) == Some(true),
            card,
            changes,
        })
    });
    Ok(FoundTitles {
        titles: titles.collect(),
        has_more: (answer.total_pages).is_some_and(|pages| page < pages),
        viewer,
    })
}

/// `withoutLibraryTitles` of RequestPresentation.kt. A series of which only some seasons are there isn't.
fn is_in_library(result: &RequestResult) -> bool {
    result.availability.as_deref() == Some("available")
}

impl FoundTitles {
    pub fn has_more(&self) -> bool {
        self.has_more
    }
}

impl RequestableTitles {
    /// Adds a page, without the titles that are there already. How many it brought.
    pub fn add(&mut self, page: FoundTitles) -> usize {
        let had = self.titles.len();
        self.viewer = page.viewer;
        let mut keys: HashSet<String> = self.titles.iter().map(|t| t.card.key.clone()).collect();
        let new = page.titles.into_iter();
        self.titles
            .extend(new.filter(|title| keys.insert(title.card.key.clone())));
        self.titles.len() - had
    }

    /// Takes out the titles that the page has as `shown`, by the library's ids.
    pub fn leave_out(&mut self, shown: &HashSet<&str>) {
        self.titles.retain(|title| {
            let id = title.card.library_content_id.as_deref();
            id.is_none_or(|id| !shown.contains(id))
        });
    }

    pub fn count(&self) -> usize {
        self.titles.len()
    }

    pub fn cards(&self) -> impl Iterator<Item = &RequestCard> {
        self.titles.iter().map(|title| &title.card)
    }

    pub fn card(&self, index: usize) -> Option<&RequestCard> {
        Some(&self.titles.get(index)?.card)
    }

    pub fn index_of(&self, key: &str) -> Option<usize> {
        self.cards().position(|card| card.key == key)
    }

    /// How the viewer's request for the title stands now; None: there is none under way.
    pub fn under_way(&self, index: usize) -> Option<Progress> {
        let title = self.titles.get(index)?;
        let state = self.viewer.state().ok();
        let read = title.card.progress.clone().filter(|_| title.is_requested);
        let progress = match state.as_deref().map(|state| title.own_since(state)) {
            Some(Some(own)) => own.is_active().then(|| own.progress.clone()),
            _ => read,
        };
        progress.filter(|progress| progress.display.in_motion())
    }

    /// The title of the library that Select opens; None: Select opens the title's request page.
    pub fn library(&self, index: usize) -> Option<String> {
        let title = self.titles.get(index)?;
        let state = self.viewer.state().ok();
        let own = state.as_deref().and_then(|state| title.own_since(state));
        let own = own.filter(|own| own.progress.display == Display::InLibrary);
        let own = own.and_then(|own| own.library_content_id.as_deref());
        let own = own.filter(|id| !is_blank(Some(id)));
        own.or_else(|| title.card.library()).map(str::to_owned)
    }

    /// The addresses of the posters behind these keys.
    pub fn pictures(&self, keys: Vec<String>) -> Vec<(String, Option<Address>)> {
        addresses(keys, self.cards().filter_map(|card| card.poster.as_ref()))
    }
}

impl RequestableTitle {
    /// The viewer's own request, when the memory has news since the title was read.
    fn own_since<'a>(&self, state: &'a State) -> Option<&'a OwnRequest> {
        let is_news = state.changes() != self.changes;
        let own = is_news.then(|| state.request_for(&self.card.id));
        own.flatten().map(AsRef::as_ref)
    }
}

#[cfg(test)]
mod tests;
