//! The titles that the viewer can request (behavior-spec PM-Search-2 and PM-Search-3): the rail under the library's results,
//! and the grid of the filter "Request". Without requests on the server the page is as if this weren't here.

use std::collections::HashSet;

use bale_core::api::ApiError;
use bale_core::request_calls::{FoundTitles, RequestableTitles, SearchArguments};
use ui::card::{Face, Mark};
use ui::grid_content::Item;

use super::filter::Filter;
use super::{Call, Opened, SearchPage, Step};
use crate::card_grid::{Draw, Place};
use crate::cards::Drawn;
use crate::host::Request;
use crate::landing_cards::drawn_face;

/// The shortest text that is searched for among them, in characters.
const SHORTEST_SEARCH: usize = 2;
/// How many pages in a row may bring nothing new before the filter counts as read to its end.
const EMPTY_PAGES: usize = 3;

/// One search among them, and who searches.
#[derive(Debug, Default)]
pub(super) struct ToRequest {
    /// Who may request titles; None: the server takes no requests from the viewer.
    pub viewer: Option<u64>,
    pub titles: RequestableTitles,
    /// The number of the last page read; 0: none yet, and `titles` are of the search before.
    page: i64,
    has_more: bool,
    empty_pages: usize,
    is_loaded: bool,
    is_failed: bool,
    /// The ticket of the page that is on its way.
    awaited: Option<u64>,
}

impl ToRequest {
    pub fn of(viewer: Option<u64>) -> Self {
        Self {
            viewer,
            ..Self::default()
        }
    }

    /// Another search starts. `keep`: the titles stay until it has its own.
    pub fn start_over(&mut self, keep: bool) {
        let old = std::mem::replace(self, Self::of(self.viewer));
        if keep {
            self.titles = old.titles;
        }
    }

    /// The first titles are there, or it is known that there are none.
    pub fn is_loaded(&self) -> bool {
        self.is_loaded
    }

    pub fn is_awaited(&self) -> bool {
        self.awaited.is_some()
    }

    pub fn is_failed(&self) -> bool {
        self.is_failed
    }

    pub fn has_more(&self) -> bool {
        self.has_more
    }

    /// The page left the screen: what is on its way counts for nothing.
    pub fn leave(&mut self) {
        self.awaited = None;
    }

    /// Takes the page that was awaited. True: the next one is to be read at once. `reads_on`: an empty page isn't the end.
    fn take(&mut self, found: FoundTitles, reads_on: bool) -> bool {
        if self.page == 0 {
            self.titles = RequestableTitles::default();
        }
        self.page += 1;
        self.has_more = found.has_more();
        if self.titles.add(found) > 0 {
            self.empty_pages = 0;
        } else {
            self.empty_pages += 1;
            if reads_on && self.has_more && self.empty_pages < EMPTY_PAGES {
                return true;
            }
            self.has_more = false;
        }
        self.is_loaded = true;
        false
    }

    /// The cards from `from` on, each with its request as it stands now. File badges they have none.
    pub fn items(&self, from: usize) -> Vec<Item> {
        let cards = self.titles.cards().enumerate().skip(from);
        cards
            .map(|(index, card)| {
                let face = card.face();
                let status = self.titles.under_way(index);
                let mark = status.is_some().then_some(Mark::Requested);
                let status = status.map(|status| format!(", {}", status.detail_title()));
                Item {
                    id: card.key.clone(),
                    picture: face.picture.map(str::to_owned),
                    name: format!("{}{}", face.name, status.unwrap_or_default()),
                    face: Face {
                        mark,
                        ..drawn_face(face)
                    },
                    section: 0,
                }
            })
            .collect()
    }

    /// Where focus comes back to: the title's card, else the one now at the place it had.
    fn place_index(&self, place: &Place) -> Option<usize> {
        let last = self.titles.count().checked_sub(1)?;
        let found = place.id.as_deref().and_then(|id| self.titles.index_of(id));
        Some(found.unwrap_or(place.index.min(last)))
    }
}

impl SearchPage {
    /// The grid is of titles to request.
    pub(super) fn is_request_filter(&self) -> bool {
        self.chosen == Filter::ToRequest
    }

    /// What is in the field is searched for among the titles to request.
    pub(super) fn looks_for_requests(&self) -> bool {
        let is_long_enough = self.query().chars().nth(SHORTEST_SEARCH - 1).is_some();
        self.to_request.viewer.is_some() && self.chosen.can_be_requested() && is_long_enough
    }

    /// The call for the next page; None: there is nobody to ask for.
    pub(super) fn next_requests(&mut self) -> Option<Call> {
        let viewer = self.to_request.viewer?;
        let ticket = self.tickets.issue();
        self.to_request.awaited = Some(ticket);
        self.to_request.is_failed = false;
        let search = SearchArguments {
            viewer,
            query: self.query().to_owned(),
            kind: self.chosen.kind().map(str::to_owned),
            page: self.to_request.page + 1,
        };
        Some(Call::ToRequest { search, ticket })
    }

    /// The next page of the filter "Request".
    pub(super) fn read_more_requests(&mut self, retry: bool) {
        let state = &self.to_request;
        let is_paused = state.is_failed && !retry;
        if state.is_loaded && state.has_more && !state.is_awaited() && !is_paused {
            let call = self.next_requests();
            self.show();
            self.steps.extend(call.map(Step::Call));
        }
    }

    pub(super) fn on_found(&mut self, ticket: u64, answer: Result<FoundTitles, ApiError>) {
        if self.to_request.awaited != Some(ticket) {
            return;
        }
        self.to_request.awaited = None;
        let mut next = None;
        match answer {
            Ok(found) => {
                self.is_new |= self.is_request_filter() && self.to_request.page == 0;
                if self.to_request.take(found, self.is_request_filter()) {
                    next = self.next_requests();
                }
            }
            Err(error) => {
                self.to_request.is_failed = true;
                self.can_pass |= error.can_pass();
            }
        }
        self.show();
        self.steps.extend(next.map(Step::Call));
        if self.is_request_filter() {
            self.focus_retry();
        }
    }

    /// The server takes requests from this viewer from now on; None: from nobody.
    pub(super) fn on_requester(&mut self, viewer: Option<u64>) {
        if viewer == self.to_request.viewer {
            return;
        }
        self.to_request = ToRequest::of(viewer);
        match (self.is_request_filter(), viewer) {
            (true, None) => self.choose(super::ALL),
            (true, Some(_)) => self.search(),
            // The search that is there finds them too. While the viewer types it hasn't begun.
            (false, _) => {
                let is_search = self.pause.is_none() && self.looks_for_requests();
                self.read_first(false, false, is_search);
            }
        }
    }

    /// The rail: once nothing can come above it any more (PM-Search-3), and without what is above it already.
    pub(super) fn rail(&mut self) -> Vec<Item> {
        let titles = &self.titles;
        let is_read = titles.is_loaded() && !titles.has_more() && titles.failed().is_none();
        if self.is_request_filter() || !is_read || !self.to_request.is_loaded {
            return Vec::new();
        }
        let cards = titles.cards().into_iter().flat_map(|page| page.cards());
        let ids = cards.flat_map(|card| [Some(&card.content_id), card.series_id.as_ref()]);
        let shown: HashSet<&str> = ids.flatten().map(String::as_str).collect();
        self.to_request.titles.leave_out(&shown);
        self.to_request.items(0)
    }

    /// The grid's cards that the drawn page doesn't have yet, and their names.
    pub(super) fn draw_grid_requests(&mut self) -> (Draw, Request) {
        let drawn = Drawn {
            items: self.to_request.items(self.grid.drawn),
            ..Drawn::default()
        };
        let place = self.to_request.place_index(&self.grid.place);
        self.grid.draw_cards(drawn, place, None)
    }

    /// Focus on the title of the rail that was opened. False: the rail is gone.
    pub(super) fn focus_request(&mut self, place: &Place) -> bool {
        let index = self.to_request.place_index(place);
        let index = index.filter(|_| self.rail_count > 0);
        let slot = place.line;
        self.steps
            .extend(index.map(|index| Step::Draw(Draw::FocusRequest { index, slot })));
        index.is_some()
    }

    /// Select: the title's request page, or its own when the library has it by now (PM-ReqList-2).
    pub(super) fn open_request(&mut self, index: usize, id: String, line: usize) {
        // The press may have been for titles that have been replaced since.
        let card = self.to_request.titles.card(index);
        let Some(card) = card.filter(|card| card.key == id) else {
            return;
        };
        let request = match self.to_request.titles.library(index) {
            Some(content_id) => Request::Title {
                content_id,
                kind: None,
                library: None,
            },
            None => Request::RequestTitle {
                media_type: card.id.media_type.clone(),
                tmdb_id: card.id.tmdb_id,
            },
        };
        let place = Place {
            id: Some(id),
            index,
            line,
        };
        self.opened = Some(if self.is_request_filter() {
            Opened::Title(place)
        } else {
            Opened::Request(place)
        });
        self.ask(request);
    }

    /// Focus is on a title of the rail.
    pub(super) fn request_has_focus(&mut self, index: usize, line: usize) {
        if let (Some(card), Some(Opened::Request(place))) =
            (self.to_request.titles.card(index), &mut self.opened)
        {
            let id = Some(card.key.clone());
            *place = Place { id, index, line };
        }
    }
}
