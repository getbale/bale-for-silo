//! A page with a grid of cards: History, Watchlist, Favorites, a row's Explore all, a Collection, a library's Collections
//! and its Browse (ui-pages.md B.2 item 2).
//!
//! The page is a state with one function: [`GridPage::step`] takes an event and says what to do. It reads nothing, draws
//! nothing and keeps no time itself. It lives as long as its place in the navigation, on screen or not, so that a return
//! shows the cards it had, with focus on the one that was left.

mod controls;
pub mod filter;
pub mod header;
pub mod menu;
pub mod saved;
mod show;
pub mod source;
pub mod step;

use bale_core::api::ApiError;
use bale_core::catalog::card::Card;
use bale_core::catalog::edits::{Flags, Restore};
use bale_core::catalog::grid_list::{Ask, GridList, Part, Read};
use bale_core::grid_calls::Browse;
use bale_core::region_formats::Grouping;
use bale_core::title_calls::TitleArguments;
use ui::grid_content::{self, More, State};

use self::header::Pill;
use self::menu::{Menu, Outcome};
use self::saved::{SavedLists, Shared};
use self::source::Source;
use self::step::{Answer, Call, Event, Step};
use crate::card_grid::{self, CardGrid, Draw, Place};
use crate::card_menu::flags::{CardAnswer, CardCall, FlagMenu, HasFlagMenu, Subject};
use crate::failure_text::failure_text;
use crate::host::{Attach, Request, Told};
use crate::page::{Page, Tickets};

/// What a page starts with.
#[derive(Debug)]
pub struct Start {
    pub source: Source,
    /// The session and profile (the host gives the profile), by which the saved lists know their Sort and Filter.
    pub viewer: String,
    /// A library's kept choices, as [`Request::SaveFilter`] gave them.
    pub filter: Option<String>,
    /// Whether the library keeps its choices.
    pub preserve: bool,
}

/// The cards of a query, and what the server said about it.
struct Reading {
    /// Tells its answers from another one's.
    serial: u64,
    list: GridList,
    total: Option<i64>,
    /// Whether a library's empty page has titles behind its filter.
    library_has_items: Option<bool>,
    /// Why there is no first page.
    error: String,
    /// The last read failed, and may not the next time.
    can_pass: bool,
}

/// The pages of the cards on screen, read again behind them on a return.
struct Quiet {
    reading: Reading,
    /// Focus came near the end meanwhile, which the drawn page says only once.
    near_end: bool,
}

/// The list is read from its start, and focus is not where it will be.
struct Restoring {
    /// PM-Grid-1: a library's Browse enters on Sort the first time.
    enters_on_sort: bool,
}

pub struct GridPage {
    source: Source,
    /// What Sort, Filter and the letters change; None for a page without them.
    query: Option<Browse>,
    /// A saved list's filter, which is also other pages'.
    shared: Option<Shared>,
    /// A library keeps its choices.
    preserve: bool,
    /// It stands in for recommendations.
    fallback: bool,

    is_open: bool,
    thousands: Grouping,

    reading: Reading,
    quiet: Option<Quiet>,
    grid: CardGrid,
    restoring: Option<Restoring>,

    /// The title line's, as drawn.
    pills: Vec<Pill>,
    /// The one with focus, which keeps it through a reload.
    pill: Option<Pill>,
    menu: Option<Menu>,
    /// The menu of a card, and what was changed in it.
    card_menu: FlagMenu,

    tickets: Tickets,
    /// What is waited for.
    facets: Option<u64>,
    steps: Vec<Step>,
}

impl GridPage {
    pub fn new(start: Start, saved: &mut SavedLists) -> Self {
        let source = start.source;
        let mut query = source.query();
        let shared = match &source {
            Source::Personal { list, .. } => Some(saved.of(*list, &start.viewer)),
            _ => None,
        };
        if let (Source::Library { media_type, .. }, Some(query)) = (&source, &mut query)
            && let Some(kept) = filter::kept(start.filter.as_deref(), media_type.as_deref())
        {
            query.filter = kept;
        }
        Self {
            fallback: matches!(source, Source::Personal { fallback: true, .. }),
            query,
            shared,
            preserve: start.preserve,
            source,
            is_open: false,
            thousands: Grouping::default(),
            reading: Reading {
                serial: 0,
                list: GridList::default(),
                total: None,
                library_has_items: None,
                error: String::new(),
                can_pass: false,
            },
            quiet: None,
            grid: CardGrid::default(),
            restoring: None,
            pills: Vec::new(),
            pill: None,
            menu: None,
            card_menu: FlagMenu::default(),
            tickets: Tickets::default(),
            facets: None,
            steps: Vec::new(),
        }
    }

    pub fn source(&self) -> &Source {
        &self.source
    }

    fn on_told(&mut self, told: Told) {
        if self.told_of_menu(&told) {
            return;
        }
        match told {
            Told::Look(look) => self.grid.look = *look,
            Told::MenuChosen { row } => self.with_menu(|menu, page| menu.choose(row, page)),
            Told::MenuBack => self.with_menu(|menu, page| Some(menu.back(page))),
            Told::MenuLeft => {
                self.with_menu(|menu, page| menu.leave_facet(page).then_some(Outcome::Menu));
            }
            Told::MenuFailed => {
                if let Some(menu) = self.menu.take() {
                    self.focus_pill(menu.pill());
                }
            }
            Told::Reenter { fallback } => {
                self.fallback = fallback;
                self.grid.place = Place::default();
                self.show_header();
                if self.reading.list.count() > 0 {
                    self.draw(Draw::FocusItem(0));
                }
            }
            Told::ServerBack => self.retry_lost(),
            // Of other pages.
            _ => {}
        }
    }

    // ---- On and off the screen

    fn open(&mut self, attach: Attach, scale: f32) {
        self.grid.look = attach.look;
        self.grid.scale = scale;
        self.grid.drawn = 0;
        self.thousands = attach.thousands;
        self.is_open = attach.current;
        let title = self.source.title().to_owned();
        self.ask(Request::Page { title });
        self.draw(Draw::TimeCards);
        if !attach.current {
            self.show_empty(source::UNAVAILABLE);
            return;
        }
        // The other page with this filter may have changed it.
        if let (Some(query), Some(shared)) = (&mut self.query, &self.shared) {
            query.filter = shared.borrow().clone();
        }
        self.show_header();
        if !self.reading.list.is_loaded() {
            self.refresh();
            return;
        }
        self.show(false);
        if self.source.is_reread_on_return() {
            self.start_quiet();
        } else if self.reading.list.failed().is_none() || self.reading.can_pass {
            self.read_more(true);
        }
    }

    fn close(&mut self) {
        self.is_open = false;
        self.reading.list.leave();
        self.quiet = None;
        self.restoring = None;
        self.menu = None;
        self.card_menu.leave();
        self.grid.leave();
        self.facets = None;
    }

    // ---- Reading

    /// Reads the list from its start, up to the card to come back to, and then puts focus there.
    fn refresh(&mut self) {
        self.quiet = None;
        self.restoring = Some(Restoring {
            enters_on_sort: self.source.is_library() && !self.reading.list.is_loaded(),
        });
        self.draw(Draw::State(State::Loading));
        let ask = self.reading.list.read_first();
        self.read(self.reading.serial, ask);
    }

    fn read_more(&mut self, retry: bool) -> bool {
        let Some(ask) = self.reading.list.read_next(retry) else {
            return false;
        };
        self.draw(Draw::More(More::Loading));
        self.read(self.reading.serial, ask);
        true
    }

    /// The server answers again: what couldn't be read is read once more.
    fn retry_lost(&mut self) {
        if self.quiet.is_some() || !std::mem::take(&mut self.reading.can_pass) {
            return;
        }
        if self.error().is_some() {
            self.refresh();
        } else if self.reading.list.failed().is_some() {
            self.read_more(true);
        } else {
            self.start_quiet();
        }
    }

    fn read(&mut self, serial: u64, ask: Ask) {
        if serial == self.reading.serial {
            self.reading.can_pass = false;
        }
        let cards = self.source.cards(self.query.as_ref());
        let call = Call::Cards { serial, cards, ask };
        self.steps.push(Step::Call(call));
    }

    fn on_answer(&mut self, call: Call, answer: Result<Answer, ApiError>) {
        match (call, answer) {
            (Call::Cards { serial, ask, .. }, Ok(Answer::Cards(read))) => {
                self.on_read(serial, ask.generation, Ok(read));
            }
            (Call::Cards { serial, ask, .. }, Err(error)) => {
                self.on_read(serial, ask.generation, Err(error));
            }
            (Call::Facets { ticket, .. }, Ok(Answer::Facets(facets))) => {
                self.on_facets(ticket, Some(facets));
            }
            (Call::Facets { ticket, .. }, Err(_)) => self.on_facets(ticket, None),
            (Call::Settle, _) => self.read_quietly_on(),
            _ => {}
        }
    }

    fn on_read(&mut self, serial: u64, generation: i32, answer: Result<Read, ApiError>) {
        if self.reading.serial == serial {
            let is_append = self.reading.list.count() > 0;
            if !self.reading.take(&self.source, generation, answer) {
                return;
            }
            self.show(is_append);
            if self.restoring.is_some() && (self.has_place() || !self.read_more(false)) {
                self.finish_restoring();
            }
        } else if let Some(quiet) = &mut self.quiet
            && quiet.reading.serial == serial
            && quiet.reading.take(&self.source, generation, answer)
        {
            self.read_quietly_on();
        }
    }

    /// The card to come back to is among the cards, or there is none.
    fn has_place(&self) -> bool {
        let id = self.grid.place.id.as_deref();
        id.is_none_or(|id| card_grid::index_of(&self.reading.list, id).is_some())
    }

    /// The list is there as far as it is needed: focus goes where it belongs.
    fn finish_restoring(&mut self) {
        let Some(Restoring { enters_on_sort }) = self.restoring.take() else {
            return;
        };
        let list = &self.reading.list;
        let has_failed = self.error().is_some();
        let is_empty = list.count() == 0;
        // A pill's change keeps focus on that pill.
        if let Some(pill) = self.pill.filter(|pill| self.pills.contains(pill)) {
            self.focus_pill(pill);
        } else if enters_on_sort && !has_failed && !list.is_unavailable() {
            self.focus_pill(Pill::Sort);
        } else if is_empty || has_failed {
            // An empty saved list enters on Sort, and so does an inline one that failed (TvPersonalScreens.kt
            // PersonalInlineGrid); focus is on Retry otherwise.
            if !has_failed || self.is_inline() {
                self.focus_pill(Pill::Sort);
            }
        } else if let Some(index) = self.grid.place_index(&self.reading.list) {
            self.draw(Draw::FocusItem(index));
        }
    }

    fn is_inline(&self) -> bool {
        matches!(self.source, Source::Personal { inline: true, .. })
    }

    // ---- Reading again, behind the cards on screen

    /// History and the saved lists can have changed while a title was open: their pages are read again, up to the card to
    /// come back to, once the flags set there are saved. While they are the same, the cards on screen stay, with focus,
    /// scrolling and what they are activated with. From the first changed page on a new list is read, and shown in their
    /// place at once. A failure changes nothing.
    fn start_quiet(&mut self) {
        let serial = self.tickets.issue();
        self.quiet = Some(Quiet {
            reading: Reading {
                serial,
                list: self.reading.list.refresh(),
                total: self.reading.total,
                library_has_items: self.reading.library_has_items,
                error: String::new(),
                can_pass: false,
            },
            near_end: false,
        });
        self.steps.push(Step::Call(Call::Settle));
    }

    fn read_quietly_on(&mut self) {
        let Some(quiet) = &mut self.quiet else {
            return;
        };
        let Reading { serial, list, .. } = &mut quiet.reading;
        let serial = *serial;
        if let Some(ask) = list.read_again(self.grid.place.id.as_deref()) {
            self.read(serial, ask);
            return;
        }
        let Some(Quiet { reading, near_end }) = self.quiet.take() else {
            return;
        };
        let has_failed = reading.list.failed().is_some();
        self.reading.can_pass |= reading.can_pass;
        if !has_failed && !reading.list.is_same() {
            self.reading = reading;
            self.show(false);
            return;
        }
        if !has_failed {
            self.reading.total = reading.total;
            self.show_header();
        }
        // The next page if its turn came meanwhile; after an unchanged list also one whose read had failed, as drawing the
        // list again would.
        let is_paused = self.reading.list.failed() == Some(Part::More);
        if near_end || (!has_failed && is_paused) {
            self.read_more(!has_failed);
        }
    }

    // ---- The drawn page's events

    fn on_drawn(&mut self, event: grid_content::Event, line: usize) {
        use grid_content::Event;
        match event {
            Event::Activate { index, id } => self.activate(index, id, line),
            Event::WantPictures(keys) => {
                let pictures = card_grid::pictures(&self.reading.list, keys);
                self.steps.push(Step::Pictures(pictures));
            }
            Event::Focus { index, name, .. } => {
                self.pill = None;
                self.focus_card(index);
                let card = index.and_then(|index| self.card_at(index));
                let id = card.map(|card| card.content_id.clone());
                if let (Some(index), Some(id), None) = (index, id, &self.restoring) {
                    self.grid.place = Place {
                        id: Some(id),
                        index,
                        line,
                    };
                }
                self.ask(Request::Focused { index, name });
            }
            Event::ControlFocus { index, name } => {
                // While the list is read, a pill has focus only because nothing else can take it: not the viewer's choice,
                // so not the one to come back to.
                if self.restoring.is_none() {
                    self.pill = self.pills.get(index).copied();
                }
                self.focus_card(None);
                self.ask(Request::Focused { index: None, name });
            }
            Event::NearEnd { .. } => match &mut self.quiet {
                Some(quiet) => quiet.near_end = true,
                None => {
                    self.read_more(false);
                }
            },
            Event::Retry => self.refresh(),
            Event::RetryMore => {
                self.read_more(true);
            }
            Event::Control { index } => {
                if let Some(pill) = self.pills.get(index) {
                    self.use_pill(*pill);
                }
            }
            Event::Action => self.clear_filters(),
            Event::Press(press) => self.card_pressed(press),
            Event::Letter { entry, from_card } => self.pick_letter(entry, from_card),
            // Of a person's page and Search.
            Event::Above
            | Event::AboveFocus { .. }
            | Event::Person { .. }
            | Event::PersonFocus { .. }
            | Event::Request { .. }
            | Event::RequestFocus { .. } => {}
        }
    }

    fn activate(&mut self, index: usize, id: String, line: usize) {
        // The press may have been for a list that has been replaced since.
        let Some(card) = self.card_at(index).filter(|card| card.content_id == id) else {
            return;
        };
        let request = match self.source.collection(card) {
            Some(source) => Request::Grid { source },
            None => Request::Title {
                content_id: id.clone(),
                kind: Some(card.kind.clone()),
                library: self.source.opens_in().map(str::to_owned),
            },
        };
        self.grid.place = Place {
            id: Some(id),
            index,
            line,
        };
        self.ask(request);
    }

    /// Focus is on this card, or on none.
    fn focus_card(&mut self, card: Option<usize>) {
        self.steps.extend(self.grid.focus(card));
    }

    /// PM-Grid-4: the title of a card that keeps focus for a moment.
    fn read_ahead(&mut self, ticket: u64) {
        if let Some(card) = self.grid.rested(&self.reading.list, ticket) {
            let library = self.source.opens_in().map(str::to_owned);
            let title = TitleArguments::for_page(card.content_id.clone(), library);
            self.steps.push(Step::ReadAhead(title));
        }
    }

    // ---- Small helpers

    fn card_at(&self, index: usize) -> Option<&Card> {
        card_grid::card_at(&self.reading.list, index)
    }

    fn draw(&mut self, draw: Draw) {
        self.steps.push(Step::Draw(draw));
    }

    fn ask(&mut self, request: Request) {
        self.steps.push(Step::Ask(request));
    }
}

impl HasFlagMenu for GridPage {
    fn flag_menu(&mut self) -> &mut FlagMenu {
        &mut self.card_menu
    }

    fn menu_subject(&self) -> Option<Subject> {
        self.grid.menu_subject(&self.reading.list)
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

    // By title, as the list can be another one by the time the server has answered.
    fn set_flags(&mut self, flags: Flags) {
        let id = flags.content_id.clone();
        if let Some(quiet) = &mut self.quiet {
            quiet.reading.list.flag(flags.clone());
        }
        self.reading.list.flag(flags);
        self.show_card(&id);
    }

    fn restore_flags(&mut self, restore: Restore) {
        self.reading.list.restore(&restore);
        if let Some(quiet) = &mut self.quiet {
            quiet.reading.list.restore(&restore);
        }
        self.show_card(&restore.content_id);
    }

    fn push(&mut self, step: Step) {
        self.steps.push(step);
    }
}

impl Page for GridPage {
    type Drawn = grid_content::Event;
    type Draw = Draw;
    type Call = Call;

    fn step(&mut self, event: Event) -> Vec<Step> {
        match event {
            Event::Open { attach, scale } => self.open(*attach, scale),
            Event::Close => self.close(),
            Event::HostFocus(has_focus) => {
                self.steps.extend(self.grid.host_focus(has_focus));
                if !has_focus {
                    self.card_menu.lose_focus();
                }
            }
            // Whatever else is still under way was for a page on screen.
            // A change that the viewer made before leaving goes on.
            Event::Answered {
                call: Call::Card(call),
                answer,
            } => self.card_answered(call, answer),
            _ if !self.is_open => {}
            Event::Drawn { event, place } => self.on_drawn(event, place),
            Event::Answered { call, answer } => self.on_answer(call, answer),
            Event::TimeUp { timer, ticket } => {
                if !self.hold_is_over(timer, ticket) {
                    self.read_ahead(ticket);
                }
            }
            Event::Told(told) => self.on_told(told),
            Event::Field(_) | Event::Outdated => {}
        }
        std::mem::take(&mut self.steps)
    }

    /// The page and its query.
    fn describe(&self) -> String {
        self.described()
    }
}

impl Reading {
    /// Takes the answer to a read. False when it doesn't count any more.
    fn take(&mut self, source: &Source, generation: i32, answer: Result<Read, ApiError>) -> bool {
        match answer {
            Ok(read) => {
                let (total, library_has_items) = (read.total, read.library_has_items);
                let is_first = self.list.awaits() == Some(Part::First);
                if !self.list.take(generation, read) {
                    return false;
                }
                self.total = total;
                self.can_pass = false;
                if is_first {
                    self.library_has_items = library_has_items;
                }
            }
            Err(error) => {
                if !self.list.refuse(generation, source.is_gone(&error)) {
                    return false;
                }
                self.can_pass = error.can_pass();
                let (own, has_server_words) = source.failure();
                self.error = match has_server_words {
                    true => failure_text(&error, own),
                    false => own.to_owned(),
                };
            }
        }
        true
    }
}

#[cfg(test)]
mod tests;
