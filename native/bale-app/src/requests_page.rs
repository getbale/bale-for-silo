//! The Requests page: the viewer's own requests, then shelves of titles to request (ui-pages.md B.2 item 12;
//! behavior-spec.md PM-ReqList; TvRequestsPage.kt).

mod actions;
mod calls;
mod show;

use std::time::Duration;

use bale_core::api::ApiError;
use bale_core::catalog::address::Address;
use bale_core::request_calls::{
    CardFocus, ListFocus, LoadedTitle, Outcome, RequestCard, RequestList, TitleArguments,
    ViewerArguments,
};
use serde::Deserialize;
use ui::card_press::CardPress;
use ui::landing_content::{self, State};

use crate::host::{Attach, Request, Told};
use crate::landing_cards::Draw;
use crate::page::{self, Page, Tickets};

use self::actions::{Question, Removal};
pub use self::calls::{Answer, Call};

pub type Event = page::Event<landing_content::Event, Call>;
pub type Step = page::Step<Draw, Call>;

/// A Select held this long asks what can be done with the card.
const HOLD: Duration = Duration::from_millis(500);
const HOLD_TIMER: u8 = 0;

/// What a page starts with, from the host's JSON.
#[derive(Debug, Deserialize)]
pub struct Start {
    /// Whose requests: the host counts the viewers, and every call says whose it is.
    pub viewer: u64,
    /// Built-in rows, of which nothing is sent (debug server).
    #[serde(default, rename = "sample")]
    pub is_sample: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Shown {
    Loading,
    Empty,
    Rows,
    Failure,
}

/// A Select on its way.
struct Press {
    card: CardKeys,
    /// Of the time it is held; None once that is over.
    hold: Option<u64>,
}

/// A card by what a list that is read again has too: the keys of its row and its own.
#[derive(Clone, Debug, PartialEq)]
struct CardKeys {
    row: String,
    card: String,
}

/// The title behind the hero, being read.
struct Hero {
    ticket: u64,
    /// The card's.
    key: String,
    /// In the library, where its logo comes from.
    library: Option<String>,
    /// None until the server has answered; then the logo is on its way.
    title: Option<LoadedTitle>,
}

pub struct RequestsPage {
    viewer: u64,
    is_sample: bool,
    list: RequestList,
    /// The read on its way.
    reading: Option<u64>,
    shown: Shown,

    /// Where focus comes back to.
    focus: ListFocus,
    /// The row and the column of the card with focus.
    focused: Option<(usize, usize)>,
    has_host_focus: bool,
    /// The page takes focus when the list is read: it may have been on nothing meanwhile.
    wants_focus: bool,

    press: Option<Press>,
    question: Option<Question>,
    /// Said once the list is read again.
    removal: Option<Removal>,
    hero: Option<Hero>,

    is_open: bool,
    /// A title's page is being opened over this one.
    is_leaving: bool,
    tickets: Tickets,
    steps: Vec<Step>,
}

impl RequestsPage {
    pub fn new(start: Start) -> Self {
        Self {
            viewer: start.viewer,
            is_sample: start.is_sample,
            list: RequestList::default(),
            reading: None,
            shown: Shown::Loading,
            focus: ListFocus::default(),
            focused: None,
            has_host_focus: false,
            wants_focus: false,
            press: None,
            question: None,
            removal: None,
            hero: None,
            is_open: false,
            is_leaving: false,
            tickets: Tickets::default(),
            steps: Vec::new(),
        }
    }

    // ---- On and off the screen

    /// The rows it had, then always what the server has now.
    fn open(&mut self, attach: &Attach) {
        self.is_open = attach.current;
        self.is_leaving = false;
        self.draw(Draw::TimeCards);
        self.ask(Request::Page {
            title: "Requests".to_owned(),
        });
        if !attach.current {
            return;
        }
        if !self.list.rows().is_empty() {
            self.show_rows();
        }
        self.wants_focus = true;
        self.read();
    }

    /// The rows stay, without what was read for the hero.
    fn close(&mut self) {
        self.is_open = false;
        self.reading = None;
        self.focused = None;
        self.press = None;
        self.question = None;
        self.removal = None;
        self.hero = None;
        self.list.forget_titles();
    }

    /// The profile menu's Requests, chosen while the page is there: from the first card, and read again.
    fn enter_again(&mut self) {
        self.focus.restart();
        // The host gives it with this.
        self.has_host_focus = true;
        if !self.list.rows().is_empty() {
            self.draw(Draw::FocusCard { row: 0, column: 0 });
        }
        self.wants_focus = true;
        self.read();
    }

    // ---- Reading

    fn read(&mut self) {
        // The read it waited for ends here.
        self.say_removal();
        let ticket = self.tickets.issue();
        self.reading = Some(ticket);
        if self.list.rows().is_empty() {
            self.shown = Shown::Loading;
            self.draw(Draw::State(State::Loading));
        }
        self.call(self.list_call(ticket));
    }

    fn list_call(&self, ticket: u64) -> Call {
        #[cfg(any(test, feature = "debug-probes"))]
        if self.is_sample {
            return Call::Sample { ticket };
        }
        Call::List {
            ticket,
            arguments: ViewerArguments {
                viewer: self.viewer,
            },
        }
    }

    fn on_answer(&mut self, call: Call, answer: Result<Answer, ApiError>) {
        match call {
            #[cfg(any(test, feature = "debug-probes"))]
            Call::Sample { ticket } => self.on_list(ticket, answer),
            Call::List { ticket, .. } => self.on_list(ticket, answer),
            Call::Title { ticket, .. } => {
                if let Ok(Answer::Title(title)) = answer {
                    self.on_title(ticket, title.loaded_title(None));
                }
            }
            Call::Cancel(_) => self.on_cancelled(written(answer)),
            Call::Remove(request) => self.on_removed(request.id, written(answer)),
        }
    }

    fn on_list(&mut self, ticket: u64, answer: Result<Answer, ApiError>) {
        if self.reading.take_if(|reading| *reading == ticket).is_none() {
            return;
        }
        match answer {
            Ok(Answer::List(list)) => {
                self.list = list;
                self.hero = None;
                self.show_rows();
            }
            // Another viewer came, whose page this isn't.
            Err(ApiError::Stopped) => return,
            Err(error) => self.show_failure(&error),
            Ok(_) => {}
        }
        if std::mem::take(&mut self.wants_focus) && !self.is_leaving && self.question.is_none() {
            self.ask(Request::TakeFocus);
        }
        self.say_removal();
    }

    // ---- The hero

    /// Focus rests on a card: its title says more than the list does.
    fn read_hero(&mut self, row: usize, column: usize, id: &str) {
        let card = self.list.card(row, column).filter(|card| card.key == id);
        let Some(card) = card.filter(|_| !self.is_sample) else {
            return;
        };
        let arguments = TitleArguments {
            viewer: self.viewer,
            media_type: card.id.media_type.clone(),
            id: card.id.tmdb_id,
            force: false,
        };
        let ticket = self.tickets.issue();
        self.hero = Some(Hero {
            ticket,
            key: card.key.clone(),
            library: card.library().map(str::to_owned),
            title: None,
        });
        self.call(Call::Title { ticket, arguments });
    }

    fn on_title(&mut self, ticket: u64, title: LoadedTitle) {
        let Some(mut hero) = self.hero.take_if(|hero| hero.ticket == ticket) else {
            return;
        };
        hero.title = Some(title);
        match hero.library.clone() {
            Some(content_id) => {
                self.hero = Some(hero);
                self.ask(Request::Logo { content_id });
            }
            None => self.show_hero(hero),
        }
    }

    fn on_logo(&mut self, content_id: &str, url: Option<&str>) {
        let is_awaited =
            |hero: &mut Hero| hero.title.is_some() && hero.library.as_deref() == Some(content_id);
        let Some(mut hero) = self.hero.take_if(is_awaited) else {
            return;
        };
        if let Some(title) = &mut hero.title {
            title.logo = url.and_then(Address::web);
        }
        self.show_hero(hero);
    }

    // ---- The drawn page's events

    fn on_drawn(&mut self, event: landing_content::Event, slot: usize) {
        use landing_content::Event;
        match event {
            Event::Focus { row, column, name } => {
                self.focused = row.map(|row| (row, column));
                let index = self.focused_index();
                self.ask(Request::Focused { index, name });
                self.remember(slot);
            }
            Event::Press(press) => self.on_press(press),
            Event::Hero { row, column, id } => self.read_hero(row, column, &id),
            Event::WantPictures(keys) => {
                let pictures = self.list.pictures(keys);
                self.steps.push(Step::Pictures(pictures));
            }
            // Retry.
            Event::Button => {
                self.wants_focus = true;
                self.read();
            }
            // The page times its cards.
            Event::Activate { .. } => {}
        }
    }

    fn focused_card(&self) -> Option<&RequestCard> {
        let (row, column) = self.focused?;
        self.list.card(row, column)
    }

    fn focused_keys(&self) -> Option<CardKeys> {
        let card = self.focused_card()?.key.clone();
        let row = self.list.rows().get(self.focused?.0)?.key.clone();
        Some(CardKeys { row, card })
    }

    /// Its place among all cards.
    fn focused_index(&self) -> Option<usize> {
        let (row, column) = self.focused?;
        let before = self.list.rows().get(..row)?.iter();
        self.focused_card()?;
        Some(before.map(|row| row.cards.len()).sum::<usize>() + column)
    }

    /// The viewer's own moves are what to come back to, not those of new rows while focus is elsewhere.
    fn remember(&mut self, slot: usize) {
        if !self.has_host_focus || self.is_leaving {
            return;
        }
        if let (Some(keys), Some((_, column))) = (self.focused_keys(), self.focused) {
            let card = CardFocus {
                key: Some(keys.card),
                column,
                slot,
            };
            self.focus.moved_to(&keys.row, card);
        }
    }

    // ---- Select

    fn on_press(&mut self, press: CardPress) {
        match press {
            CardPress::Down => {
                let Some(card) = self.focused_keys() else {
                    return;
                };
                let ticket = self.tickets.issue();
                self.press = Some(Press {
                    card,
                    hold: Some(ticket),
                });
                self.steps.push(Step::Wait {
                    timer: HOLD_TIMER,
                    ticket,
                    after: HOLD,
                });
            }
            CardPress::Up => {
                let press = self.press.take().filter(|press| press.hold.is_some());
                if press.is_some_and(|press| self.focused_keys() == Some(press.card)) {
                    self.open_card();
                }
            }
            CardPress::Off => self.press = None,
            CardPress::Menu => self.offer(),
        }
    }

    fn on_time_up(&mut self, ticket: u64) {
        let focused = self.focused_keys();
        let Some(press) = &mut self.press else {
            return;
        };
        if press.hold.take_if(|hold| *hold == ticket).is_some()
            && focused.as_ref() == Some(&press.card)
        {
            self.offer();
        }
    }

    // ---- The host

    fn on_host_focus(&mut self, has_focus: bool) {
        self.has_host_focus = has_focus;
        if has_focus {
            self.is_leaving = false;
            self.wants_focus |= self.reading.is_some();
        } else {
            // The viewer went to the top bar, or a question is open: focus isn't to be taken from there.
            self.wants_focus = false;
            self.press = None;
        }
    }

    fn on_told(&mut self, told: Told) {
        match told {
            Told::Reenter { .. } => self.enter_again(),
            Told::Confirmed => self.on_confirmed(),
            Told::Dismissed => self.question = None,
            Told::Logo { content_id, url } => self.on_logo(&content_id, url.as_deref()),
            _ => {}
        }
    }

    // ---- Small helpers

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

fn written(answer: Result<Answer, ApiError>) -> Result<Outcome, ApiError> {
    match answer? {
        Answer::Written(outcome) => Ok(outcome),
        _ => Err(ApiError::Unreadable),
    }
}

impl Page for RequestsPage {
    type Drawn = landing_content::Event;
    type Draw = Draw;
    type Call = Call;

    fn step(&mut self, event: Event) -> Vec<Step> {
        match event {
            Event::Open { attach, .. } => self.open(&attach),
            Event::Close => self.close(),
            Event::HostFocus(has_focus) => self.on_host_focus(has_focus),
            // The answer to a change too: it is said to a viewer who is still here.
            _ if !self.is_open => {}
            Event::Drawn { event, place } => self.on_drawn(event, place),
            Event::Answered { call, answer } => self.on_answer(call, answer),
            Event::TimeUp { ticket, .. } => self.on_time_up(ticket),
            Event::Told(told) => self.on_told(told),
        }
        std::mem::take(&mut self.steps)
    }

    fn describe(&self) -> String {
        let cards = self.list.rows().iter().map(|row| row.cards.len());
        format!(
            "requests state={} rows={} cards={} focus={} question={}{}",
            match self.shown {
                Shown::Loading => "loading",
                Shown::Empty => "empty",
                Shown::Rows => "content",
                Shown::Failure => "error",
            },
            self.list.rows().len(),
            cards.sum::<usize>(),
            self.focused
                .map_or("none".to_owned(), |(row, column)| format!("{row}/{column}")),
            self.question.as_ref().map_or("none", Question::name),
            if self.is_sample { " sample" } else { "" },
        )
    }
}

#[cfg(test)]
mod tests;
