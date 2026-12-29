//! The landings: Home, a library's Recommended and For You (ui-pages.md B.1; TvHomeScreen.kt, TvLibraryDetailScreen.kt,
//! TvRecommendationsScreen.kt). Their rows and their order are the server's.

mod calls;
mod feed_reads;
mod hero;
mod home;
mod home_reads;
mod menu;
mod open;
mod show;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use bale_core::api::ApiError;
use bale_core::card_overlay::CardOverlayPreferencesData;
use bale_core::catalog::landing::{Landing, Position, Target};
use bale_core::catalog::rows::Row;
use bale_core::landing_calls::{ForYouArguments, LandingAnswer, LibraryArguments};
use bale_core::page_calls::Widths;
use ui::landing_content::{self, State};

use crate::card_menu::hold::{CardHold, HOLD_TIMER};
use crate::host::{Attach, Look, Request, Told, focus_in_rows};
use crate::landing_cards::Draw;
use crate::landing_rows::RowPlace;
use crate::page::{self, Page, Tickets};

use self::calls::Pressed;
pub use self::calls::{Answer, Call};
use self::feed_reads::FeedReads;
use self::hero::Hero;
use self::home::Home;

pub type Event = page::Event<landing_content::Event, Call>;
pub type Step = page::Step<Draw, Call>;

/// Whose rows the page shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Feed {
    Home {
        /// The profile whose watch state it follows; None: it has none, and nothing to follow.
        profile: Option<String>,
    },
    /// A library's Recommended.
    Library {
        library_id: String,
        /// "movie" or "series" on a page of a mixed library that shows only those.
        media_scope: Option<String>,
        title: String,
    },
    ForYou,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Shown {
    Loading,
    Empty,
    Rows,
    Failure,
}

struct Content {
    landing: Arc<Landing>,
    /// Of the answer it is; None once a card was changed.
    digest: Option<String>,
}

pub struct LandingPage {
    feed: Feed,
    /// None before the first answer.
    content: Option<Content>,
    reads: FeedReads,
    /// The last read of a library or of For You failed, or part of it, and may not the next time.
    can_pass: bool,
    home: Home,
    shown: Shown,
    /// The rows on screen and the badges they were drawn with.
    drawn: Option<(Arc<Landing>, Option<CardOverlayPreferencesData>)>,

    /// Where focus comes back to.
    target: Option<Target>,
    /// Where each row was left, by its id.
    places: HashMap<String, RowPlace>,
    /// The row and the column of the card with focus.
    focused: Option<(usize, usize)>,
    hero: Option<Hero>,

    hold: CardHold<String>,
    /// The card whose menu is open.
    pressed: Option<Pressed>,
    /// The titles with a change on its way.
    changing: HashSet<String>,
    /// The title that is read for the reader over the page.
    details: Option<u64>,
    /// Under a library's rows, and what the host shows of it.
    warning: Option<String>,
    told_warning: Option<(String, bool)>,

    look: Look,
    scale: f32,
    is_open: bool,
    tickets: Tickets,
    steps: Vec<Step>,
}

impl LandingPage {
    pub fn new(feed: Feed) -> Self {
        Self {
            feed,
            content: None,
            reads: FeedReads::default(),
            can_pass: false,
            home: Home::default(),
            shown: Shown::Loading,
            drawn: None,
            target: None,
            places: HashMap::new(),
            focused: None,
            hero: None,
            hold: CardHold::default(),
            pressed: None,
            changing: HashSet::new(),
            details: None,
            warning: None,
            told_warning: None,
            look: Look::default(),
            scale: 1.0,
            is_open: false,
            tickets: Tickets::default(),
            steps: Vec::new(),
        }
    }

    fn landing(&self) -> Option<&Arc<Landing>> {
        Some(&self.content.as_ref()?.landing)
    }

    fn rows(&self) -> &[Row] {
        self.landing().map_or(&[], |landing| &landing.rows)
    }

    fn has_rows(&self) -> bool {
        !self.rows().is_empty()
    }

    // ---- On and off the screen

    fn open(&mut self, attach: Attach, scale: f32) {
        self.look = attach.look;
        self.scale = scale;
        self.is_open = attach.current;
        let title = match &self.feed {
            Feed::Home { .. } => "Home",
            Feed::Library { title, .. } => title,
            Feed::ForYou => "For You",
        };
        self.ask(Request::Page {
            title: title.to_owned(),
        });
        self.draw(Draw::TimeCards);
        if !attach.current {
            return;
        }
        if self.is_home() {
            self.open_home(attach.artwork);
            return;
        }
        if !self.has_rows() {
            self.read(false);
            return;
        }
        self.show_rows();
        self.tell_warning();
        // What was watched since moves a library's progress rows (TvLibraryDetailViewModel.kt onRecommendedShown), and
        // what is recommended (RT-4).
        self.read(true);
    }

    fn close(&mut self) {
        self.is_open = false;
        self.reads.leave();
        self.close_home();
        self.drawn = None;
        self.focused = None;
        self.hero = None;
        self.hold.forget();
        self.pressed = None;
        self.details = None;
        self.told_warning = None;
    }

    // ---- Reading

    /// `is_quiet`: what is on screen stays until the answer.
    fn read(&mut self, is_quiet: bool) {
        if !self.is_open {
            return;
        }
        if !is_quiet && !self.has_rows() {
            self.shown = Shown::Loading;
            self.draw(Draw::State(State::Loading));
        }
        if let Some(call) = self.feed_call()
            && self.reads.begin()
        {
            self.can_pass = false;
            self.call(call);
        }
    }

    /// None: Home has a rule of its own (home_reads.rs).
    fn feed_call(&self) -> Option<Call> {
        let widths = Widths::TV;
        let shown = self.shown_digest();
        Some(match &self.feed {
            Feed::Home { .. } => return None,
            Feed::Library {
                library_id,
                media_scope,
                ..
            } => Call::Library(LibraryArguments {
                widths,
                library_id: library_id.clone(),
                media_scope: media_scope.clone(),
                shown,
            }),
            Feed::ForYou => Call::ForYou(ForYouArguments { widths, shown }),
        })
    }

    /// By which the server's answer is known to be the same.
    fn shown_digest(&self) -> Option<String> {
        self.content.as_ref()?.digest.clone()
    }

    fn on_rows(&mut self, answer: Result<Answer, ApiError>) {
        match answer {
            Ok(Answer::Rows(answer)) if self.reads.takes() => {
                let is_incomplete = answer.facts.incomplete;
                self.can_pass = is_incomplete;
                self.take(answer);
                self.show(is_incomplete);
                self.warn_of(is_incomplete);
            }
            // Another viewer came, whose page this isn't.
            Ok(_) | Err(ApiError::Stopped) => {}
            Err(error) => {
                self.can_pass = error.can_pass();
                self.show_failure(&error);
            }
        }
        if self.reads.end() {
            self.read(true);
        }
    }

    /// An unchanged answer has no rows: those on screen stay.
    fn take(&mut self, answer: LandingAnswer) {
        if let Some(landing) = answer.page {
            self.content = Some(Content {
                landing: Arc::new(landing),
                digest: Some(answer.facts.digest),
            });
        }
    }

    fn on_answer(&mut self, call: Call, answer: Result<Answer, ApiError>) {
        match call {
            Call::Flag { pressed, flag } => self.on_flag_written(&pressed, flag.flag, answer),
            Call::Dismiss { pressed, .. } => self.on_dismissed(&pressed, answer),
            Call::Home { read, .. } => self.on_home_rows(read, answer),
            _ if !self.is_open => {}
            Call::Library(_) | Call::ForYou(_) => self.on_rows(answer),
            Call::Title { ticket, .. } => self.on_hero_title(ticket, answer),
            Call::Details { ticket, card, .. } => self.on_details(ticket, &card, answer),
        }
    }

    // ---- The drawn page's events

    fn on_drawn(&mut self, event: landing_content::Event, slot: usize) {
        use landing_content::Event;
        match event {
            Event::Focus {
                row,
                column,
                name,
                in_row,
            } => {
                self.on_focus(row, column, slot);
                self.ask(focus_in_rows(row, column, name, in_row));
                self.tell_warning();
            }
            Event::Hero { row, column, id } => self.read_hero(row, column, &id),
            Event::Activate { row, column, id } => self.open_card(row, column, &id),
            Event::WantPictures(keys) => {
                let addresses = match self.landing() {
                    Some(landing) => landing.pictures(&keys),
                    None => vec![None; keys.len()],
                };
                let addresses = addresses.into_iter().map(|address| address.cloned());
                let pictures = keys.into_iter().zip(addresses).collect();
                self.steps.push(Step::Pictures(pictures));
            }
            // Retry, or Refresh on an empty Home.
            Event::Button if self.is_home() => self.begin_home(),
            Event::Button => self.read(false),
            Event::Press(press) => self.on_press(press),
        }
    }

    fn on_focus(&mut self, row: Option<usize>, column: usize, slot: usize) {
        self.focused = row.map(|row| (row, column));
        let at = row.map(|row| Position::new(row, column));
        if let (Some(at), Some(landing)) = (at, self.landing())
            && let Some(target) = landing.target(at)
        {
            let place = RowPlace {
                key: target.item_id.clone(),
                slot,
            };
            self.places.insert(target.section_id.clone(), place);
            self.target = Some(target);
        }
    }

    // ---- The host

    fn on_told(&mut self, told: Told) {
        match told {
            Told::Look(look) => self.on_look(*look),
            Told::CardChosen { action } => self.on_chosen(action),
            Told::CardMenuLeft => self.pressed = None,
            Told::WarningRetry => {
                self.warn(None);
                self.read(true);
            }
            Told::ServerBack if self.is_home() => self.retry_home(),
            Told::ServerBack if self.can_pass => self.read(self.has_rows()),
            _ => {}
        }
    }

    /// Other badges come with the next rows; the first ones at once, on the cards that were there before them.
    fn on_look(&mut self, look: Look) {
        let had_badges = self.look.badges.is_some();
        self.look = look;
        if !had_badges && self.drawn.is_some() {
            self.show_rows();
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

impl Page for LandingPage {
    type Drawn = landing_content::Event;
    type Draw = Draw;
    type Call = Call;

    fn step(&mut self, event: Event) -> Vec<Step> {
        match event {
            Event::Open { attach, scale } => self.open(*attach, scale),
            Event::Close => self.close(),
            Event::Answered { call, answer } => self.on_answer(call, answer),
            _ if !self.is_open => {}
            Event::Drawn { event, place } => self.on_drawn(event, place),
            Event::Told(told) => self.on_told(told),
            Event::TimeUp {
                timer: HOLD_TIMER,
                ticket,
            } => self.on_hold_over(ticket),
            Event::TimeUp { ticket, .. } => self.on_time_up(ticket),
            Event::Field(_) => {}
            Event::Outdated => self.on_outdated(),
            Event::HostFocus(false) => self.hold.forget(),
            Event::HostFocus(true) => {}
        }
        std::mem::take(&mut self.steps)
    }

    fn describe(&self) -> String {
        let cards = self.rows().iter().map(|row| row.cards.len());
        format!(
            "landing={} state={} rows={} cards={} focus={}{}",
            match &self.feed {
                Feed::Home { .. } => "home",
                Feed::Library { .. } => "library",
                Feed::ForYou => "for_you",
            },
            match self.shown {
                Shown::Loading => "loading",
                Shown::Empty => "empty",
                Shown::Rows => "content",
                Shown::Failure => "error",
            },
            self.rows().len(),
            cards.sum::<usize>(),
            self.focused
                .map_or("none".to_owned(), |(row, column)| format!("{row}/{column}")),
            if self.warning.is_some() {
                " warning"
            } else {
                ""
            },
        )
    }
}

#[cfg(test)]
mod tests;
