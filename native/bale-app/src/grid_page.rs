//! A page with a grid of cards: History, Watchlist, Favorites, a row's Explore all, a Collection, a library's Collections
//! and its Browse (ui-pages.md B.2 item 2).
//!
//! The page is a state with one function: [`GridPage::step`] takes an event and says what to do. It reads nothing, draws
//! nothing and keeps no time itself. It lives as long as its place in the navigation, on screen or not, so that a return
//! shows the cards it had, with focus on the one that was left.

pub mod cards;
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
use bale_core::catalog::grid_list::{GridList, Part, Read};
use bale_core::grid_calls::Browse;
use serde::Deserialize;
use ui::grid_content::{self, More, State};

use self::header::Pill;
use self::menu::{Menu, Outcome};
use self::saved::{SavedLists, Shared};
use self::source::Source;
use self::step::{Attach, Draw, Event, Look, Request, Step, Told};
use crate::failure_text::failure_text;
use crate::number::Grouping;

/// What a page starts with, from the host's JSON.
#[derive(Debug, Deserialize)]
pub struct Start {
    pub source: Source,
    /// The session and profile (the host gives the profile), by which the saved lists know their Sort and Filter.
    pub viewer: String,
    /// A library's kept choices, as [`Request::SaveFilter`] gave them.
    #[serde(default)]
    pub filter: Option<String>,
    /// Whether the library keeps its choices.
    #[serde(default)]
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
}

/// The pages of the cards on screen, read again behind them on a return.
struct Quiet {
    reading: Reading,
    /// Focus came near the end meanwhile, which the drawn page says only once.
    near_end: bool,
}

/// The card to come back to.
#[derive(Default)]
struct Place {
    id: Option<String>,
    index: usize,
    line: usize,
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
    look: Look,
    thousands: Grouping,
    scale: f32,

    reading: Reading,
    quiet: Option<Quiet>,
    /// How many of the cards are drawn.
    drawn: usize,
    place: Place,
    restoring: Option<Restoring>,

    /// The title line's, as drawn.
    pills: Vec<Pill>,
    /// The one with focus, which keeps it through a reload.
    pill: Option<Pill>,
    /// The card with focus.
    card: Option<usize>,
    has_host_focus: bool,
    menu: Option<Menu>,

    /// The last ticket given out.
    ticket: u64,
    /// What is waited for.
    writes: Option<u64>,
    facets: Option<u64>,
    rest: Option<u64>,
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
            look: Look::default(),
            thousands: Grouping::default(),
            scale: 1.0,
            reading: Reading {
                serial: 0,
                list: GridList::default(),
                total: None,
                library_has_items: None,
                error: String::new(),
            },
            quiet: None,
            drawn: 0,
            place: Place::default(),
            restoring: None,
            pills: Vec::new(),
            pill: None,
            card: None,
            has_host_focus: false,
            menu: None,
            ticket: 0,
            writes: None,
            facets: None,
            rest: None,
            steps: Vec::new(),
        }
    }

    pub fn source(&self) -> &Source {
        &self.source
    }

    /// The card with focus, for its menu; None on a collection's, which has none.
    pub fn menu_card(&self) -> Option<&Card> {
        let card = self.card.filter(|_| self.pill.is_none())?;
        self.card_at(card).filter(|card| card.collection.is_none())
    }

    /// Takes an event, and says what is to be done, in this order.
    pub fn step(&mut self, event: Event) -> Vec<Step> {
        match event {
            Event::Open { attach, scale } => self.open(attach, scale),
            Event::Close => self.close(),
            Event::HostFocus(has_focus) => {
                self.has_host_focus = has_focus;
                if has_focus {
                    self.rest();
                }
            }
            // Whatever else is still under way was for a page on screen.
            _ if !self.is_open => {}
            Event::Drawn { event, line } => self.on_drawn(event, line),
            Event::Read {
                serial,
                generation,
                answer,
            } => self.on_read(serial, generation, answer),
            Event::Facets { ticket, facets } => self.on_facets(ticket, facets),
            Event::Rested { ticket } => self.on_rested(ticket),
            Event::Told(told) => self.on_told(told),
        }
        std::mem::take(&mut self.steps)
    }

    fn on_told(&mut self, told: Told) {
        match told {
            Told::Look(look) => self.look = *look,
            Told::WritesSettled { ticket } => {
                if self.writes == Some(ticket) {
                    self.writes = None;
                    self.read_quietly_on();
                }
            }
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
            Told::Flags(flags) => self.flag(flags),
            Told::Restore(restore) => self.restore(&restore),
            Told::Reenter { fallback } => {
                self.fallback = fallback;
                self.place = Place::default();
                self.show_header();
                if self.reading.list.count() > 0 {
                    self.draw(Draw::FocusItem(0));
                }
            }
        }
    }

    // ---- On and off the screen

    fn open(&mut self, attach: Attach, scale: f32) {
        self.look = attach.look;
        self.thousands = attach.thousands;
        self.scale = scale;
        self.drawn = 0;
        self.is_open = attach.current;
        let title = self.source.title().to_owned();
        self.ask(Request::Page { title });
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
        } else if self.reading.list.failed().is_none() {
            self.read_more(false);
        }
    }

    fn close(&mut self) {
        self.is_open = false;
        self.reading.list.leave();
        self.quiet = None;
        self.restoring = None;
        self.menu = None;
        self.card = None;
        self.writes = None;
        self.facets = None;
        self.rest = None;
    }

    // ---- Reading

    /// Reads the list from its start, up to the card to come back to, and then puts focus there.
    fn refresh(&mut self) {
        self.quiet = None;
        self.writes = None;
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

    fn read(&mut self, serial: u64, ask: bale_core::catalog::grid_list::Ask) {
        let cards = self.source.cards(self.query.as_ref());
        self.steps.push(Step::Read { serial, cards, ask });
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
        let id = self.place.id.as_deref();
        id.is_none_or(|id| self.index_of(id).is_some())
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
        } else if let Some(index) = self.place_index() {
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
        let serial = self.next_ticket();
        self.quiet = Some(Quiet {
            reading: Reading {
                serial,
                list: self.reading.list.refresh(),
                total: self.reading.total,
                library_has_items: self.reading.library_has_items,
                error: String::new(),
            },
            near_end: false,
        });
        let ticket = self.next_ticket();
        self.writes = Some(ticket);
        self.steps
            .push(Step::Ask(Request::WaitForWrites { ticket }));
    }

    fn read_quietly_on(&mut self) {
        let Some(quiet) = &mut self.quiet else {
            return;
        };
        let Reading { serial, list, .. } = &mut quiet.reading;
        let serial = *serial;
        if let Some(ask) = list.read_again(self.place.id.as_deref()) {
            self.read(serial, ask);
            return;
        }
        let Some(Quiet { reading, near_end }) = self.quiet.take() else {
            return;
        };
        let has_failed = reading.list.failed().is_some();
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
            Event::WantPictures(keys) => self.want_pictures(keys),
            Event::Focus { index, name, .. } => {
                self.pill = None;
                self.focus_card(index);
                let card = index.and_then(|index| self.card_at(index));
                let id = card.map(|card| card.content_id.clone());
                if let (Some(index), Some(id), None) = (index, id, &self.restoring) {
                    self.place = Place {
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
            Event::Letter { entry, from_card } => self.pick_letter(entry, from_card),
            // Of a person's page and Search.
            Event::Above
            | Event::AboveFocus { .. }
            | Event::Person { .. }
            | Event::PersonFocus { .. } => {}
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
                kind: card.kind.clone(),
                library: self.source.opens_in().map(str::to_owned),
            },
        };
        self.place = Place {
            id: Some(id),
            index,
            line,
        };
        self.ask(request);
    }

    fn want_pictures(&mut self, keys: Vec<String>) {
        let cards = self.reading.list.cards();
        let addresses = cards.map(|cards| cards.pictures(&keys)).unwrap_or_default();
        let mut addresses = addresses.into_iter().map(|address| address.cloned());
        let pictures = keys.into_iter();
        let pictures = pictures
            .map(|key| (key, addresses.next().flatten()))
            .collect();
        self.steps.push(Step::Pictures(pictures));
    }

    /// Focus is on this card, or on none.
    fn focus_card(&mut self, card: Option<usize>) {
        self.card = card;
        self.rest();
    }

    /// A card that keeps focus for a moment has its title read ahead.
    fn rest(&mut self) {
        self.rest = self.card.map(|_| self.next_ticket());
        if let Some(ticket) = self.rest {
            self.steps.push(Step::Rest { ticket });
        }
    }

    fn on_rested(&mut self, ticket: u64) {
        if self.rest != Some(ticket) || !self.has_host_focus {
            return;
        }
        let card = self.card.and_then(|card| self.card_at(card));
        if let Some(card) = card.filter(|card| card.collection.is_none()) {
            let request = Request::Preload {
                content_id: card.content_id.clone(),
                library: self.source.opens_in().map(str::to_owned),
            };
            self.ask(request);
        }
    }

    // ---- Edits from the card menu

    // By title, as the list can be another one by the time the server has answered.
    fn flag(&mut self, flags: Flags) {
        let id = flags.content_id.clone();
        if let Some(quiet) = &mut self.quiet {
            quiet.reading.list.flag(flags.clone());
        }
        self.reading.list.flag(flags);
        self.show_card(&id);
    }

    fn restore(&mut self, restore: &Restore) {
        self.reading.list.restore(restore);
        if let Some(quiet) = &mut self.quiet {
            quiet.reading.list.restore(restore);
        }
        self.show_card(&restore.content_id);
    }

    // ---- Small helpers

    fn card_at(&self, index: usize) -> Option<&Card> {
        self.reading.list.cards()?.cards().nth(index)
    }

    fn index_of(&self, id: &str) -> Option<usize> {
        let mut cards = self.reading.list.cards()?.cards();
        cards.position(|card| card.content_id == id)
    }

    /// Where focus comes back to: the title's card, else the one now at the place it had.
    fn place_index(&self) -> Option<usize> {
        let last = self.reading.list.count().checked_sub(1)?;
        let id = self.place.id.as_deref();
        let found = id.and_then(|id| self.index_of(id));
        Some(found.unwrap_or(self.place.index.min(last)))
    }

    fn next_ticket(&mut self) -> u64 {
        self.ticket += 1;
        self.ticket
    }

    fn draw(&mut self, draw: Draw) {
        self.steps.push(Step::Draw(draw));
    }

    fn ask(&mut self, request: Request) {
        self.steps.push(Step::Ask(request));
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
                if is_first {
                    self.library_has_items = library_has_items;
                }
            }
            Err(error) => {
                if !self.list.refuse(generation, source.is_gone(&error)) {
                    return false;
                }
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
