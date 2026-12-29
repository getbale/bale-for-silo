//! Search: the kinds of titles, and the people and titles of what is typed (ui-pages.md B.2 item 5; TvSearchViewModel.kt,
//! TvSearchScreen.kt). Its text field and the Clear button after it are beside what the drawn page moves focus through: the
//! page itself takes the keys there.

mod filter;
#[cfg(any(test, feature = "debug-probes"))]
mod sample;
mod show;
mod text;
mod to_request;
#[cfg(not(any(test, feature = "debug-probes")))]
mod viewer_build;

use std::time::Duration;

use bale_core::api::{Api, ApiError};
use bale_core::catalog::card::Card;
use bale_core::catalog::edits::{Flags, Restore};
use bale_core::catalog::grid_list::{Ask, GridList, Part, Read};
use bale_core::grid_calls::{self, Cards, FoundPerson, SearchArguments, Source};
use bale_core::page_calls::Widths;
use bale_core::region_formats::Grouping;
use bale_core::request_calls::{self, FoundTitles};
use bale_core::session_memory::Memory;
use bale_core::title_calls::{TitleArguments, TitleMemory, Write};
use ui::grid_content::{self, PEOPLE, TO_REQUEST};
use ui::input::Action;
use ui::text_entry::Notice;

use crate::card_grid::{self, CardGrid, Draw, Place};
use crate::card_menu::flags::{CardAnswer, CardCall, FlagMenu, HasFlagMenu, Subject};
use crate::host::{Attach, Request, Told, focus_in_list};
use crate::media::Media;
use crate::page::{self, Page, Tickets};
use crate::text_fields::TextFields;

use filter::{Filter, offered};
#[cfg(any(test, feature = "debug-probes"))]
pub use sample::Sample;
#[cfg(any(test, feature = "debug-probes"))]
use sample::unwrapped;
use to_request::ToRequest;
#[cfg(not(any(test, feature = "debug-probes")))]
use viewer_build::unwrapped;

pub type Event = page::Event<grid_content::Event, Call>;
pub type Step = page::Step<Draw, Call>;

pub const TITLE: &str = "Search";
/// The field's id.
const FIELD: &str = "query";
/// What a screen reader says for the button after the field.
const CLEAR: &str = "Clear search";

const ALL: Filter = Filter::Library(Media::All);

/// The calls of one search ([`page::Call::group`]).
const SEARCH: u8 = 0;
/// The timer that runs while the viewer types; the other one is the focused card's.
const TYPING: u8 = 1;
/// How long nothing is typed before the search starts (TvSearchViewModel.kt).
const TYPING_PAUSE: Duration = Duration::from_millis(300);
/// The next page is read once a card this near to the last one is on screen (TvCatalogGrid.kt).
const NEAR_END: usize = 6;

#[derive(Debug, PartialEq)]
pub enum Call {
    /// The types of the viewer's libraries.
    Libraries,
    Titles {
        cards: Cards,
        ask: Ask,
    },
    People {
        search: SearchArguments,
        ticket: u64,
    },
    /// A page of the titles that the viewer can request.
    ToRequest {
        search: request_calls::SearchArguments,
        ticket: u64,
    },
    /// Of a card's menu.
    Card(CardCall),
    /// One of these on the debug server's page: no server is asked.
    #[cfg(any(test, feature = "debug-probes"))]
    Sample {
        of: Sample,
        call: Box<Self>,
    },
}

#[derive(Debug)]
pub enum Answer {
    Libraries(Option<Vec<String>>),
    Titles(Read),
    People(Vec<FoundPerson>),
    ToRequest(FoundTitles),
    Card(CardAnswer),
}

impl page::Call for Call {
    type Answer = Answer;

    fn name(&self) -> &'static str {
        match self {
            Self::Libraries => "search libraries",
            Self::Titles { .. } => "search titles",
            Self::People { .. } => "search people",
            Self::ToRequest { .. } => "search requests",
            Self::Card(call) => call.name(),
            #[cfg(any(test, feature = "debug-probes"))]
            Self::Sample { .. } => "the sample search",
        }
    }

    fn make(&self, api: Api, memory: &Memory) -> Result<Answer, ApiError> {
        match self {
            Self::Libraries => grid_calls::library_types(api).map(Answer::Libraries),
            Self::Titles { cards, ask } => grid_calls::read(api, cards, ask).map(Answer::Titles),
            Self::People { search, .. } => grid_calls::search(api, search).map(Answer::People),
            Self::ToRequest { search, .. } => {
                request_calls::search(api, &memory.requests, search).map(Answer::ToRequest)
            }
            Self::Card(call) => call.make(api, memory).map(Answer::Card),
            #[cfg(any(test, feature = "debug-probes"))]
            Self::Sample { of, call } => sample::answer(*of, call),
        }
    }

    fn begin_write(&self, titles: &TitleMemory) -> Option<Write> {
        match self {
            Self::Card(call) => call.begin_write(titles),
            _ => None,
        }
    }

    fn outlives_the_visit(&self) -> bool {
        matches!(self, Self::Card(call) if call.is_change())
    }

    fn group(&self) -> Option<u8> {
        match self {
            Self::Libraries | Self::Card(_) => None,
            Self::Titles { .. } | Self::People { .. } | Self::ToRequest { .. } => Some(SEARCH),
            #[cfg(any(test, feature = "debug-probes"))]
            Self::Sample { call, .. } => call.group(),
        }
    }
}

/// Where focus is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum At {
    Field,
    /// The button after the field.
    Clear,
    /// On what the drawn page has under them.
    Below,
}

/// What the viewer opened last, which a return goes to. It follows focus among its own kind.
#[derive(Debug)]
enum Opened {
    /// A card of the grid.
    Title(Place),
    /// One of the rail of titles to request.
    Request(Place),
    /// By its id.
    Person(String),
}

pub struct SearchPage {
    /// What is in the field, as it was typed.
    text: String,
    /// The library's pills, and whether the server has said which there are.
    offered: Vec<Media>,
    is_offer_known: bool,
    chosen: Filter,
    /// Settings › General › Show Audiobooks.
    shows_audiobooks: bool,
    thousands: Grouping,

    titles: GridList,
    /// Where they come from.
    cards: Cards,
    /// The cards on screen are of another search or another visit.
    is_new: bool,
    /// Of the whole search, as the last page said it.
    total: Option<i64>,
    is_total_exact: bool,
    /// None until the server has answered.
    people: Option<Vec<FoundPerson>>,
    /// The ticket of the people the page waits for.
    awaited_people: Option<u64>,
    to_request: ToRequest,
    /// Something of this search failed, and may not the next time.
    can_pass: bool,
    /// How many of its titles the rail shows.
    rail_count: usize,
    tickets: Tickets,
    /// The ticket of the pause after the last key.
    pause: Option<u64>,

    grid: CardGrid,
    /// The menu of a card, and what was changed in it.
    card_menu: FlagMenu,
    /// The last card on screen, as the drawn page said it last.
    last_visible: Option<usize>,
    opened: Option<Opened>,
    fields: TextFields,
    /// Where focus is while the page has the host's, and where it comes back to.
    at: At,
    has_host_focus: bool,
    is_open: bool,
    /// The debug server's page: what is found is made up, and nothing opens.
    #[cfg(any(test, feature = "debug-probes"))]
    sample: Option<Sample>,
    steps: Vec<Step>,
}

impl Default for SearchPage {
    fn default() -> Self {
        let offered = vec![Media::All, Media::Movies, Media::Series];
        Self {
            cards: cards("", None, false),
            text: String::new(),
            offered,
            is_offer_known: false,
            chosen: ALL,
            shows_audiobooks: false,
            thousands: Grouping::default(),
            titles: GridList::default(),
            is_new: false,
            total: None,
            is_total_exact: false,
            people: None,
            awaited_people: None,
            to_request: ToRequest::default(),
            can_pass: false,
            rail_count: 0,
            tickets: Tickets::default(),
            pause: None,
            grid: CardGrid::default(),
            card_menu: FlagMenu::default(),
            last_visible: None,
            opened: None,
            fields: TextFields::default(),
            at: At::Field,
            has_host_focus: false,
            is_open: false,
            #[cfg(any(test, feature = "debug-probes"))]
            sample: None,
            steps: Vec::new(),
        }
    }
}

impl SearchPage {
    // ---- On and off the screen

    fn open(&mut self, attach: Attach, scale: f32) {
        self.grid.look = attach.look;
        self.grid.scale = scale;
        self.is_new = true;
        self.shows_audiobooks = attach.audiobooks;
        self.thousands = attach.thousands;
        self.is_open = attach.current;
        let requester = self.requester(attach.requester);
        if requester != self.to_request.viewer {
            self.to_request = ToRequest::of(requester);
            if self.is_request_filter() && requester.is_none() {
                (self.chosen, self.opened) = (ALL, None);
            }
        }
        self.ask(Request::Page {
            title: TITLE.to_owned(),
        });
        self.draw(Draw::TimeCards);
        self.define_field();
        let text = self.text.clone();
        self.fields.put(FIELD, &text, &mut self.steps);
        if !attach.current {
            self.show();
            return;
        }
        if let Some(Opened::Title(place)) = &self.opened {
            self.grid.place = place.clone();
        }
        // What the last visit didn't get to the end of starts again.
        self.pause = None;
        let is_search = !self.is_blank() && !self.is_request_filter();
        self.read_first(
            is_search && !self.titles.is_loaded(),
            is_search && self.people.is_none(),
            self.looks_for_requests() && !self.to_request.is_loaded(),
        );
        if self.can_pass && self.is_loaded() {
            self.read_more(true);
        }
        self.focus_first();
        self.grid.place = Place::default();
        if !self.is_offer_known {
            self.call(Call::Libraries);
        }
    }

    /// Focus as the page comes on screen: on the field, or where a title or a person was opened (behavior-spec RT-3,
    /// RT-5).
    fn focus_first(&mut self) {
        let is_back = match &self.opened {
            // The cards were drawn with focus on it.
            Some(Opened::Title(_)) => self.card_count() > 0,
            Some(Opened::Request(place)) => {
                let place = place.clone();
                self.focus_request(&place)
            }
            Some(Opened::Person(id)) => {
                let mut people = self.people.iter().flatten();
                // Nobody else takes the place of a person who is gone.
                let index = people.position(|person| person.id == *id);
                self.steps
                    .extend(index.map(|index| Step::Draw(Draw::FocusPerson(index))));
                index.is_some()
            }
            None => false,
        };
        if is_back {
            self.at = At::Below;
            self.show_focus();
        } else {
            self.go_to(At::Field);
        }
        self.ask(Request::FocusPage);
    }

    fn close(&mut self) {
        self.is_open = false;
        self.titles.leave();
        self.awaited_people = None;
        self.to_request.leave();
        self.pause = None;
        self.last_visible = None;
        self.card_menu.leave();
        self.grid.leave();
        self.fields.leave();
        self.has_host_focus = false;
        self.leave_clear();
    }

    // ---- Where focus is

    fn go_to(&mut self, at: At) {
        let was_on_clear = self.at == At::Clear;
        self.at = at;
        self.show_focus();
        self.focus_filter();
        if was_on_clear || at == At::Clear {
            self.show_header();
        }
        match at {
            At::Field => {}
            At::Clear => self.ask(Request::Focused {
                index: None,
                name: CLEAR.to_owned(),
            }),
            // Down from the field enters the chosen filter.
            At::Below => {
                let name = self.chosen.label().to_owned();
                self.ask(Request::Focused { index: None, name });
                self.read_on();
            }
        }
    }

    /// Typing goes to the field while focus is there, and the cards hear of focus while it is below.
    fn show_focus(&mut self) {
        let is_at = |at| self.has_host_focus && self.at == at;
        let (in_field, below) = (is_at(At::Field), is_at(At::Below));
        self.steps.extend(self.grid.host_focus(below));
        let field = in_field.then_some(FIELD);
        self.fields.focus(field, &mut self.steps);
    }

    /// Focus never comes back to Clear.
    fn leave_clear(&mut self) {
        if self.at == At::Clear {
            self.at = At::Field;
        }
    }

    /// TvSearchScreen.kt onClearQuery: focus is on the field again, and its keyboard opens.
    fn clear(&mut self) {
        self.go_to(At::Field);
        self.fields.put(FIELD, "", &mut self.steps);
        self.fields.open_keyboard(&mut self.steps);
        self.type_text(String::new());
    }

    // ---- What is searched for

    fn query(&self) -> &str {
        self.text.trim()
    }

    fn is_blank(&self) -> bool {
        self.query().is_empty()
    }

    /// There is nothing to look for with the chosen filter.
    fn is_idle(&self) -> bool {
        self.is_blank() || self.is_request_filter() && !self.looks_for_requests()
    }

    /// The viewer typed, or cleared the field.
    fn type_text(&mut self, text: String) {
        let is_same = text.trim() == self.query();
        self.text = text;
        if is_same {
            // Only spaces around it. Clear may come or go.
            self.show_header();
            return;
        }
        self.opened = None;
        self.forget_results();
        // Late answers to what was there before don't count from here on.
        self.titles.change_query(!self.is_blank());
        self.to_request.start_over(!self.is_idle());
        self.pause = (!self.is_idle()).then(|| self.tickets.issue());
        self.steps.extend(self.pause.map(|ticket| Step::Wait {
            timer: TYPING,
            ticket,
            after: TYPING_PAUSE,
        }));
        self.show();
    }

    fn choose(&mut self, filter: Filter) {
        if filter != self.chosen {
            self.opened = None;
        }
        // The library's titles and those to request don't stand in for each other.
        if (filter == Filter::ToRequest) != self.is_request_filter() {
            self.titles.change_query(false);
            self.to_request.start_over(false);
        }
        self.chosen = filter;
        self.search();
    }

    /// The pills follow the libraries, as the top bar's tabs do.
    fn offer(&mut self, libraries: &[String]) {
        let offered = offered(libraries, self.shows_audiobooks);
        self.is_offer_known = true;
        if offered == self.offered {
            return;
        }
        let had_audiobooks = self.has_audiobooks();
        self.offered = offered;
        self.define_field();
        // The search that is there may be of other titles than these.
        let is_of_library = !self.is_request_filter();
        if !self.filters().contains(&self.chosen) {
            self.choose(ALL);
        } else if is_of_library && had_audiobooks != self.has_audiobooks() && !self.is_blank() {
            self.search();
        } else {
            self.show();
        }
    }

    /// The pills.
    fn filters(&self) -> Vec<Filter> {
        let offered = self.offered.iter().copied().map(Filter::Library);
        let to_request = self.to_request.viewer.map(|_| Filter::ToRequest);
        offered.chain(to_request).collect()
    }

    fn has_audiobooks(&self) -> bool {
        self.offered.contains(&Media::Audiobooks)
    }

    // ---- Reading

    /// Starts the search anew. Its titles take the place of those on screen once they are there; people go at once.
    fn search(&mut self) {
        self.pause = None;
        self.forget_results();
        if self.is_idle() {
            self.titles.change_query(false);
            self.to_request.start_over(false);
            self.show();
            return;
        }
        let is_of_library = !self.is_request_filter();
        self.read_first(is_of_library, is_of_library, self.looks_for_requests());
    }

    /// Titles, people and titles to request, or some of them: none waits for another, nor fails with it.
    fn read_first(&mut self, titles: bool, people: bool, to_request: bool) {
        let ask = titles.then(|| {
            let kind = self.chosen.kind();
            self.cards = cards(self.query(), kind, self.has_audiobooks());
            self.titles.read_first_keeping()
        });
        let people = people.then(|| self.people_call());
        let to_request = to_request.then(|| {
            self.to_request.start_over(true);
            self.next_requests()
        });
        self.show();
        self.steps.extend(people.map(Step::Call));
        self.steps.extend(to_request.flatten().map(Step::Call));
        if let Some(ask) = ask {
            self.read(ask);
        }
    }

    /// The server answers again: what couldn't be searched for is once more. While the viewer types that comes by itself.
    fn retry_lost(&mut self) {
        if self.is_idle() || self.pause.is_some() || !std::mem::take(&mut self.can_pass) {
            return;
        }
        let has_failed = self.is_failed();
        if has_failed && !self.is_loaded() {
            self.retry();
            return;
        }
        let are_people_missing = self.people.is_none() && self.awaited_people.is_none();
        self.read_first(
            false,
            are_people_missing && !self.is_request_filter(),
            self.to_request.is_failed() && !self.to_request.is_loaded(),
        );
        if has_failed {
            self.read_more(true);
        }
    }

    /// Focus leaves the button, which goes. Who is typing keeps the field.
    fn retry(&mut self) {
        if self.is_unavailable() && self.at == At::Below {
            self.focus_filter();
        }
        self.search();
    }

    /// The search before this one ends, with what it found besides titles.
    fn forget_results(&mut self) {
        self.can_pass = false;
        self.steps.push(Step::End(SEARCH));
        self.people = None;
        self.awaited_people = None;
        self.to_request.start_over(true);
        self.total = None;
        self.is_total_exact = false;
    }

    fn people_call(&mut self) -> Call {
        let ticket = self.tickets.issue();
        self.awaited_people = Some(ticket);
        let search = SearchArguments {
            query: self.query().to_owned(),
            media_type: self.chosen.kind().map(str::to_owned),
            show_audiobooks: self.has_audiobooks(),
        };
        Call::People { search, ticket }
    }

    fn read_more(&mut self, retry: bool) {
        if self.is_request_filter() {
            self.read_more_requests(retry);
        } else if let Some(ask) = self.titles.read_next(retry) {
            self.show();
            self.read(ask);
        }
    }

    /// Reads the next page when the end of the cards is near, and only while the viewer is among them.
    fn read_on(&mut self) {
        let last = self.last_visible.filter(|_| self.grid.has_host_focus());
        if last.is_some_and(|last| last + NEAR_END >= self.card_count()) {
            self.read_more(false);
        }
    }

    fn read(&mut self, ask: Ask) {
        let cards = self.cards.clone();
        self.call(Call::Titles { cards, ask });
    }

    fn on_answer(&mut self, call: Call, answer: Result<Answer, ApiError>) {
        let can_pass = answer.as_ref().is_err_and(ApiError::can_pass);
        match (call, answer) {
            (Call::Libraries, Ok(Answer::Libraries(libraries))) => {
                self.offer(&libraries.unwrap_or_default());
            }
            (Call::Titles { ask, .. }, Ok(Answer::Titles(read))) => {
                let is_first = self.titles.awaits() == Some(Part::First);
                let (total, is_exact) = (read.total, read.total_exact);
                if self.titles.take(ask.generation, read) {
                    self.total = total;
                    self.is_total_exact = is_exact;
                    self.is_new |= is_first;
                    self.show();
                }
            }
            (Call::Titles { ask, .. }, Err(_)) => {
                if self.titles.refuse(ask.generation, false) {
                    self.can_pass |= can_pass;
                    self.show();
                    self.focus_retry();
                }
            }
            (Call::People { ticket, .. }, answer) if self.awaited_people == Some(ticket) => {
                self.awaited_people = None;
                self.can_pass |= can_pass;
                if let Ok(Answer::People(people)) = answer {
                    self.people = Some(people);
                }
                self.show();
            }
            (Call::ToRequest { ticket, .. }, answer) => {
                let found = answer.and_then(|answer| match answer {
                    Answer::ToRequest(found) => Ok(found),
                    _ => Err(ApiError::Unreadable),
                });
                self.on_found(ticket, found);
            }
            // The pills stay as they are, and are asked for on the next visit, like the people who weren't found.
            _ => {}
        }
    }

    /// ST-2, when nothing but Retry is there. Who is typing keeps the field.
    fn focus_retry(&mut self) {
        if self.is_unavailable() && self.at == At::Below {
            self.draw(Draw::FocusBody);
            self.ask(Request::FocusPage);
        }
    }

    // ---- The drawn page's events

    fn on_drawn(&mut self, event: grid_content::Event, line: usize) {
        use grid_content::Event;
        match event {
            Event::Activate { index, id } if self.is_request_filter() => {
                self.open_request(index, id, line);
            }
            Event::Request { index, id } => self.open_request(index, id, line),
            Event::Activate { index, id } => {
                // The press may have been for titles that have been replaced since.
                let card = card_grid::card_at(&self.titles, index);
                if let Some(card) = card.filter(|card| card.content_id == id) {
                    let (content_id, kind) = opens(card);
                    let request = Request::Title {
                        content_id: content_id.to_owned(),
                        kind: Some(kind.to_owned()),
                        library: None,
                    };
                    let id = Some(id);
                    self.opened = Some(Opened::Title(Place { id, index, line }));
                    self.ask(request);
                }
            }
            Event::Person { index } => {
                if let Some(id) = self.person_id(index) {
                    self.opened = Some(Opened::Person(id.clone()));
                    self.ask(Request::Person { person_id: id });
                }
            }
            Event::Focus {
                index,
                last_visible,
                name,
            } => {
                self.steps.extend(self.grid.focus(index));
                self.last_visible = last_visible.filter(|_| index.is_some());
                let id = index.and_then(|index| self.card_id(index));
                if let (Some(index), Some(_), Some(Opened::Title(place))) =
                    (index, &id, &mut self.opened)
                {
                    *place = Place { id, index, line };
                }
                self.ask(Request::Focused { index, name });
                self.read_on();
            }
            Event::PersonFocus { index, name } => {
                self.leave_cards();
                if let (Some(id), Some(Opened::Person(_))) = (self.person_id(index), &self.opened) {
                    self.opened = Some(Opened::Person(id));
                }
                let count = self.people.as_ref().map_or(0, Vec::len);
                self.ask(focus_in_list(PEOPLE, index, count, name));
            }
            Event::RequestFocus { index, name } => {
                self.leave_cards();
                self.request_has_focus(index, line);
                self.ask(focus_in_list(TO_REQUEST, index, self.rail_count, name));
            }
            Event::ControlFocus { name, .. } => {
                self.leave_cards();
                // It rests there while focus is in the field or on Clear, which is no move.
                if self.at == At::Below {
                    self.ask(Request::Focused { index: None, name });
                }
            }
            Event::Control { index } => {
                if let Some(filter) = self.filters().get(index) {
                    self.choose(*filter);
                }
            }
            Event::WantPictures(keys) => {
                let to_request = self.to_request.titles.pictures(keys.clone());
                let mut pictures = card_grid::pictures(&self.titles, keys);
                for (picture, (_, poster)) in pictures.iter_mut().zip(to_request) {
                    picture.1 = picture.1.take().or(poster);
                }
                let photos = self.people.iter().flatten();
                let photos: Vec<_> = photos.filter_map(|person| person.photo.as_ref()).collect();
                for (key, address) in &mut pictures {
                    if let Some(photo) = photos.iter().find(|photo| photo.key() == key) {
                        *address = Some((*photo).clone());
                    }
                }
                self.steps.push(Step::Pictures(pictures));
            }
            Event::Retry => {
                self.focus_filter();
                self.search();
            }
            // The cards on screen are of the search before, whose next pages are gone.
            Event::RetryMore if !self.is_loaded() => self.search(),
            Event::RetryMore => self.read_more(true),
            Event::Press(press) => self.card_pressed(press),
            // Of other pages. The next page comes by `read_on`: the drawn page's own rule would ask for it at once, while
            // focus is still in the field.
            Event::NearEnd { .. }
            | Event::Action
            | Event::Letter { .. }
            | Event::Above
            | Event::AboveFocus { .. } => {}
        }
    }

    fn person_id(&self, index: usize) -> Option<String> {
        let person = self.people.as_ref()?.get(index)?;
        Some(person.id.clone())
    }

    /// How many cards the grid has.
    fn card_count(&self) -> usize {
        if self.is_request_filter() {
            self.to_request.titles.count()
        } else {
            self.titles.count()
        }
    }

    /// The grid's first page of this search is there.
    fn is_loaded(&self) -> bool {
        if self.is_request_filter() {
            self.to_request.is_loaded()
        } else {
            self.titles.is_loaded()
        }
    }

    /// The id of a card of the grid.
    fn card_id(&self, index: usize) -> Option<String> {
        if self.is_request_filter() {
            let card = self.to_request.titles.card(index)?;
            Some(card.key.clone())
        } else {
            let card = card_grid::card_at(&self.titles, index)?;
            Some(card.content_id.clone())
        }
    }

    /// Focus is on no card of the grid.
    fn leave_cards(&mut self) {
        self.steps.extend(self.grid.focus(None));
        self.last_visible = None;
    }

    // ---- What the host tells

    fn on_told(&mut self, told: Told) {
        if self.told_of_menu(&told) {
            return;
        }
        match told {
            Told::FieldText { text } => {
                let typed = self.fields.take_from_reader(text, &mut self.steps);
                typed.into_iter().for_each(|typed| self.on_field(typed));
            }
            // PM-Search-1.
            Told::Entered => {
                self.go_to(At::Field);
                self.ask(Request::FocusPage);
            }
            Told::RestoreFocus => self.ask(Request::FocusPage),
            Told::Look(look) => self.grid.look = *look,
            Told::Requester { viewer } => self.on_requester(self.requester(viewer)),
            Told::ServerBack => self.retry_lost(),
            _ => {}
        }
    }

    fn draw_card_again(&mut self, id: &str) {
        let card = self.grid.draw_again(&self.titles, id);
        self.steps.extend(card.map(Step::Draw));
    }

    fn on_field(&mut self, notice: Notice) {
        self.fields.hear(&notice, &mut self.steps);
        if let Notice::Text { text, .. } = notice {
            self.type_text(text);
        }
    }

    fn on_host_focus(&mut self, has_focus: bool) {
        self.has_host_focus = has_focus;
        if !has_focus {
            self.card_menu.lose_focus();
        }
        if !self.is_open {
            return;
        }
        if !has_focus && self.at == At::Clear {
            self.leave_clear();
            self.show_header();
        }
        self.show_focus();
        self.read_on();
    }

    /// PM-Grid-4: the title of a card that keeps focus for a moment.
    fn read_ahead(&mut self, ticket: u64) {
        if let Some(card) = self.grid.rested(&self.titles, ticket) {
            let (id, _) = opens(card);
            let title = TitleArguments::for_page(id.to_owned(), None);
            self.steps.push(Step::ReadAhead(title));
        }
    }

    // ---- Small helpers

    /// The drawn page's focus goes to the chosen filter, with the top of the page on screen.
    fn focus_filter(&mut self) {
        let chosen = self.filters().iter().position(|f| *f == self.chosen);
        self.leave_cards();
        self.draw(Draw::FocusControl(chosen.unwrap_or(0)));
    }

    fn draw(&mut self, draw: Draw) {
        self.steps.push(Step::Draw(draw));
    }

    fn call(&mut self, call: Call) {
        self.steps.push(Step::Call(call));
    }

    fn ask(&mut self, request: Request) {
        self.steps.push(Step::Ask(request));
    }
}

impl HasFlagMenu for SearchPage {
    fn flag_menu(&mut self) -> &mut FlagMenu {
        &mut self.card_menu
    }

    fn menu_subject(&self) -> Option<Subject> {
        self.grid.menu_subject(&self.titles)
    }

    fn press_card() -> Draw {
        Draw::PressCard
    }

    fn card_call(call: CardCall) -> Call {
        Call::Card(call)
    }

    fn card_answer(answer: Answer) -> Option<CardAnswer> {
        match answer {
            Answer::Card(answer) => Some(answer),
            _ => None,
        }
    }

    fn set_flags(&mut self, flags: Flags) {
        let id = flags.content_id.clone();
        self.titles.flag(flags);
        self.draw_card_again(&id);
    }

    fn restore_flags(&mut self, restore: Restore) {
        self.titles.restore(&restore);
        self.draw_card_again(&restore.content_id);
    }

    fn push(&mut self, step: Step) {
        self.steps.push(step);
    }
}

impl Page for SearchPage {
    type Drawn = grid_content::Event;
    type Draw = Draw;
    type Call = Call;

    fn step(&mut self, event: Event) -> Vec<Step> {
        match unwrapped(event) {
            Event::Open { attach, scale } => self.open(*attach, scale),
            Event::Close => self.close(),
            Event::HostFocus(has_focus) => self.on_host_focus(has_focus),
            // A change that the viewer made before leaving goes on.
            Event::Answered {
                call: Call::Card(call),
                answer,
            } => self.card_answered(call, answer),
            _ if !self.is_open => {}
            Event::Drawn { event, place } => self.on_drawn(event, place),
            Event::Answered { call, answer } => self.on_answer(call, answer),
            Event::TimeUp {
                timer: TYPING,
                ticket,
            } => {
                if self.pause == Some(ticket) {
                    self.search();
                }
            }
            Event::TimeUp { timer, ticket } => {
                if !self.hold_is_over(timer, ticket) {
                    self.read_ahead(ticket);
                }
            }
            Event::Told(told) => self.on_told(told),
            Event::Field(notice) => self.on_field(notice),
            Event::Outdated => {}
        }
        self.take_steps()
    }

    fn is_beside(&self) -> bool {
        self.at != At::Below
    }

    fn key_beside(&mut self, key: Action) -> Option<Vec<Step>> {
        if !self.is_open {
            return None;
        }
        match (self.at, key) {
            // BK-4: Back leaves Search, as Up does for the shell's bar.
            (_, Action::Up | Action::Back) => return None,
            (_, Action::Down) => self.go_to(At::Below),
            // At the end of the text.
            (At::Field, Action::Right) if !self.text.is_empty() => self.go_to(At::Clear),
            (At::Clear, Action::Left) => self.go_to(At::Field),
            (At::Clear, Action::Select) => self.clear(),
            _ => {}
        }
        Some(self.take_steps())
    }

    /// Up from the filters is the field, and so is Back from anywhere under it (BK-4: the next one leaves Search).
    fn leave(&mut self, key: Action) -> Option<Vec<Step>> {
        if !self.is_open || !self.has_host_focus && key == Action::Back {
            return None;
        }
        self.go_to(At::Field);
        Some(self.take_steps())
    }

    fn describe(&self) -> String {
        format!(
            "search type={} cards={} people={} requests={} field={}",
            match self.chosen {
                Filter::ToRequest => "request",
                filter => filter.kind().unwrap_or("all"),
            },
            self.card_count(),
            self.people.as_ref().map_or(0, Vec::len),
            self.rail_count,
            self.is_beside()
        )
    }
}

fn cards(query: &str, kind: Option<&str>, show_audiobooks: bool) -> Cards {
    Cards::Titles {
        source: Source::Search {
            query: query.to_owned(),
            media_type: kind.map(str::to_owned),
            show_audiobooks,
        },
        widths: Widths::GRID,
    }
}

/// The title a result opens, and its kind: an episode's is its series.
fn opens(card: &Card) -> (&str, &str) {
    match &card.series_id {
        Some(series) if card.kind == "episode" => (series, "series"),
        _ => (&card.content_id, &card.kind),
    }
}

#[cfg(test)]
mod tests;
