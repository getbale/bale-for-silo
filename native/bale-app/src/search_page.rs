//! Search: the kinds of titles, and the people and titles of what is typed (ui-pages.md B.2 item 5; TvSearchViewModel.kt,
//! TvSearchScreen.kt). Its text field and the Clear button after it are beside what the drawn page moves focus through: the
//! page itself takes the keys there.

mod show;
mod text;

use std::time::Duration;

use bale_core::api::{Api, ApiError};
use bale_core::catalog::card::Card;
use bale_core::catalog::edits::{Flags, Restore};
use bale_core::catalog::grid_list::{Ask, GridList, Part, Read};
use bale_core::grid_calls::{self, Cards, FoundPerson, SearchArguments, Source};
use bale_core::page_calls::Widths;
use bale_core::session_memory::Memory;
use bale_core::title_calls::{TitleArguments, TitleMemory, Write};
use ui::grid_content;
use ui::input::Action;
use ui::text_entry::Notice;

use crate::card_grid::{self, CardGrid, Draw, Place};
use crate::card_menu::flags::{CardAnswer, CardCall, FlagMenu, HasFlagMenu, Subject};
use crate::host::{Attach, Request, Told};
use crate::media::Media;
use crate::page::{self, Page, Tickets};
use crate::text_fields::TextFields;

pub type Event = page::Event<grid_content::Event, Call>;
pub type Step = page::Step<Draw, Call>;

pub const TITLE: &str = "Search";
/// The field's id.
const FIELD: &str = "query";
/// What a screen reader says for the button after the field.
const CLEAR: &str = "Clear search";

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
    /// Of a card's menu.
    Card(CardCall),
}

#[derive(Debug)]
pub enum Answer {
    Libraries(Option<Vec<String>>),
    Titles(Read),
    People(Vec<FoundPerson>),
    Card(CardAnswer),
}

impl page::Call for Call {
    type Answer = Answer;

    fn name(&self) -> &'static str {
        match self {
            Self::Libraries => "search libraries",
            Self::Titles { .. } => "search titles",
            Self::People { .. } => "search people",
            Self::Card(call) => call.name(),
        }
    }

    fn make(&self, api: Api, memory: &Memory) -> Result<Answer, ApiError> {
        match self {
            Self::Libraries => grid_calls::library_types(api).map(Answer::Libraries),
            Self::Titles { cards, ask } => grid_calls::read(api, cards, ask).map(Answer::Titles),
            Self::People { search, .. } => grid_calls::search(api, search).map(Answer::People),
            Self::Card(call) => call.make(api, memory).map(Answer::Card),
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
            Self::Titles { .. } | Self::People { .. } => Some(SEARCH),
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
    Title(Place),
    /// By its id.
    Person(String),
}

pub struct SearchPage {
    /// What is in the field, as it was typed.
    text: String,
    /// The pills, and whether the server has said which there are.
    offered: Vec<Media>,
    is_offer_known: bool,
    chosen: Media,
    /// Settings › General › Show Audiobooks.
    shows_audiobooks: bool,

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
    steps: Vec<Step>,
}

impl Default for SearchPage {
    fn default() -> Self {
        let offered = vec![Media::All, Media::Movies, Media::Series];
        Self {
            cards: cards("", Media::All, false),
            text: String::new(),
            offered,
            is_offer_known: false,
            chosen: Media::All,
            shows_audiobooks: false,
            titles: GridList::default(),
            is_new: false,
            total: None,
            is_total_exact: false,
            people: None,
            awaited_people: None,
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
        self.is_open = attach.current;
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
        let is_search = !self.is_blank();
        self.read_first(
            is_search && !self.titles.is_loaded(),
            is_search && self.people.is_none(),
        );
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
            Some(Opened::Title(_)) => self.grid.place_index(&self.titles).is_some(),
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
        self.pause = (!self.is_blank()).then(|| self.tickets.issue());
        self.steps.extend(self.pause.map(|ticket| Step::Wait {
            timer: TYPING,
            ticket,
            after: TYPING_PAUSE,
        }));
        self.show();
    }

    fn choose(&mut self, media: Media) {
        if media != self.chosen {
            self.opened = None;
        }
        self.chosen = media;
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
        if !self.offered.contains(&self.chosen) {
            self.choose(Media::All);
        } else if had_audiobooks != self.has_audiobooks() && !self.is_blank() {
            self.search();
        } else {
            self.show();
        }
    }

    fn has_audiobooks(&self) -> bool {
        self.offered.contains(&Media::Audiobooks)
    }

    // ---- Reading

    /// Starts the search anew. Its titles take the place of those on screen once they are there; people go at once.
    fn search(&mut self) {
        self.pause = None;
        self.forget_results();
        if self.is_blank() {
            self.titles.change_query(false);
            self.show();
            return;
        }
        self.read_first(true, true);
    }

    /// Titles, people or both: neither waits for the other, nor fails with it.
    fn read_first(&mut self, titles: bool, people: bool) {
        let ask = titles.then(|| {
            self.cards = cards(self.query(), self.chosen, self.has_audiobooks());
            self.titles.read_first_keeping()
        });
        let people = people.then(|| self.people_call());
        self.show();
        self.steps.extend(people.map(Step::Call));
        if let Some(ask) = ask {
            self.read(ask);
        }
    }

    /// The search before this one ends, with what it found besides titles.
    fn forget_results(&mut self) {
        self.steps.push(Step::End(SEARCH));
        self.people = None;
        self.awaited_people = None;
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
        if let Some(ask) = self.titles.read_next(retry) {
            self.show();
            self.read(ask);
        }
    }

    /// Reads the next page when the end of the cards is near, and only while the viewer is among them.
    fn read_on(&mut self) {
        let last = self.last_visible.filter(|_| self.grid.has_host_focus());
        if last.is_some_and(|last| last + NEAR_END >= self.titles.count()) {
            self.read_more(false);
        }
    }

    fn read(&mut self, ask: Ask) {
        let cards = self.cards.clone();
        self.call(Call::Titles { cards, ask });
    }

    fn on_answer(&mut self, call: Call, answer: Result<Answer, ApiError>) {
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
                    self.show();
                    // ST-2. Who is typing keeps the field.
                    if self.is_unavailable() && self.at == At::Below {
                        self.draw(Draw::FocusBody);
                        self.ask(Request::FocusPage);
                    }
                }
            }
            (Call::People { ticket, .. }, answer) if self.awaited_people == Some(ticket) => {
                self.awaited_people = None;
                if let Ok(Answer::People(people)) = answer {
                    self.people = Some(people);
                }
                self.show();
            }
            // The pills stay as they are, and are asked for on the next visit, like the people who weren't found.
            _ => {}
        }
    }

    // ---- The drawn page's events

    fn on_drawn(&mut self, event: grid_content::Event, line: usize) {
        use grid_content::Event;
        match event {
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
                if let (Some(index), Some(Opened::Title(place))) = (index, &mut self.opened)
                    && let Some(card) = card_grid::card_at(&self.titles, index)
                {
                    let id = Some(card.content_id.clone());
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
                self.ask(Request::Focused { index: None, name });
            }
            Event::ControlFocus { name, .. } => {
                self.leave_cards();
                // It rests there while focus is in the field or on Clear, which is no move.
                if self.at == At::Below {
                    self.ask(Request::Focused { index: None, name });
                }
            }
            Event::Control { index } => {
                if let Some(media) = self.offered.get(index) {
                    self.choose(*media);
                }
            }
            Event::WantPictures(keys) => {
                let mut pictures = card_grid::pictures(&self.titles, keys);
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
            Event::RetryMore if !self.titles.is_loaded() => self.search(),
            Event::RetryMore => self.read_more(true),
            Event::Press(press) => self.card_pressed(press),
            // Of other pages. The next page comes by `read_on`: the drawn page's own rule would ask for it at once, while
            // focus is still in the field.
            Event::NearEnd { .. }
            | Event::Action
            | Event::Letter { .. }
            | Event::Above
            | Event::Request { .. }
            | Event::RequestFocus { .. }
            | Event::AboveFocus { .. } => {}
        }
    }

    fn person_id(&self, index: usize) -> Option<String> {
        let person = self.people.as_ref()?.get(index)?;
        Some(person.id.clone())
    }

    /// Focus is on no card.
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
        let chosen = self.offered.iter().position(|media| *media == self.chosen);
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
        match event {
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
        std::mem::take(&mut self.steps)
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
        Some(std::mem::take(&mut self.steps))
    }

    /// Up from the filters is the field, and so is Back from anywhere under it (BK-4: the next one leaves Search).
    fn leave(&mut self, key: Action) -> Option<Vec<Step>> {
        if !self.is_open || !self.has_host_focus && key == Action::Back {
            return None;
        }
        self.go_to(At::Field);
        Some(std::mem::take(&mut self.steps))
    }

    fn describe(&self) -> String {
        format!(
            "search type={} cards={} people={} field={}",
            self.chosen.kind().unwrap_or("all"),
            self.titles.count(),
            self.people.as_ref().map_or(0, Vec::len),
            self.is_beside()
        )
    }
}

fn cards(query: &str, media: Media, show_audiobooks: bool) -> Cards {
    Cards::Titles {
        source: Source::Search {
            query: query.to_owned(),
            media_type: media.kind().map(str::to_owned),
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

/// The kinds to choose from. Any video library offers both of its kinds, as TvSearchViewModel.kt does; music has none.
fn offered(libraries: &[String], shows_audiobooks: bool) -> Vec<Media> {
    let has = |kinds: &[&str]| libraries.iter().any(|kind| kinds.contains(&kind.as_str()));
    let mut offered = vec![Media::All];
    if has(&[
        "movie", "movies", "video", "series", "show", "shows", "tv", "mixed",
    ]) {
        offered.extend([Media::Movies, Media::Series]);
    }
    if shows_audiobooks && has(&["audiobook", "audiobooks"]) {
        offered.push(Media::Audiobooks);
    }
    offered
}

#[cfg(test)]
mod tests;
