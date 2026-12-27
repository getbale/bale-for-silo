//! A person's page: the info box, the media types and the titles they are in (ui-pages.md B.2 item 7;
//! TvPersonDetailViewModel.kt, TvPersonDetailScreen.kt).

mod show;

use std::collections::HashMap;

use bale_core::api::{Api, ApiError};
use bale_core::catalog::card::Card;
use bale_core::catalog::grid_list::{Ask, GridList, Part, Read};
use bale_core::catalog::wire::Date;
use bale_core::grid_calls::{self, Cards, Profile, Source};
use bale_core::page_calls::Widths;
use bale_core::session_memory::Memory;
use serde::Deserialize;
use ui::grid_content::{self, More, State};

use crate::card_grid::{self, CardGrid, Draw, Place};
use crate::host::{Attach, Request, Told};
use crate::number::Grouping;
use crate::page::{self, Page};

pub type Event = page::Event<grid_content::Event, Call>;
pub type Step = page::Step<Draw, Call>;

/// The title of the drawn page, on the first row's line.
pub const HEADING: &str = "In Your Library";

/// What a page starts with, from the host's JSON.
#[derive(Debug, Deserialize)]
pub struct Start {
    pub person_id: String,
}

/// The titles to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Media {
    All,
    Movies,
    Series,
    Audiobooks,
    Music,
}

impl Media {
    const EVERY: [Self; 5] = [
        Self::All,
        Self::Movies,
        Self::Series,
        Self::Audiobooks,
        Self::Music,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Movies => "Movies",
            Self::Series => "Series",
            Self::Audiobooks => "Audiobooks",
            Self::Music => "Music",
        }
    }

    /// The server's name of it; None for all.
    fn kind(self) -> Option<&'static str> {
        match self {
            Self::All => None,
            Self::Movies => Some("movie"),
            Self::Series => Some("series"),
            Self::Audiobooks => Some("audiobook"),
            Self::Music => Some("music"),
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Call {
    Profile {
        person_id: String,
        today: Date,
    },
    /// The media types the page offers.
    Types {
        person_id: String,
        show_audiobooks: bool,
    },
    Titles {
        cards: Cards,
        ask: Ask,
    },
}

#[derive(Debug)]
pub enum Answer {
    Profile(Profile),
    Types(Vec<Option<&'static str>>),
    Titles(Read),
}

impl page::Call for Call {
    type Answer = Answer;

    fn name(&self) -> &'static str {
        match self {
            Self::Profile { .. } => "a person",
            Self::Types { .. } => "a person's media types",
            Self::Titles { .. } => "a person's titles",
        }
    }

    fn make(&self, api: Api, _: &Memory) -> Result<Answer, ApiError> {
        match self {
            Self::Profile { person_id, today } => {
                grid_calls::profile(api, person_id, *today).map(Answer::Profile)
            }
            Self::Types {
                person_id,
                show_audiobooks,
            } => grid_calls::media_types(api, person_id, *show_audiobooks).map(Answer::Types),
            Self::Titles { cards, ask } => grid_calls::read(api, cards, ask).map(Answer::Titles),
        }
    }
}

pub struct PersonPage {
    person_id: String,
    /// None until it is read.
    profile: Option<Profile>,
    /// The pills, and whether the server has said which there are.
    offered: Vec<Media>,
    is_offer_known: bool,
    chosen: Media,
    /// How many titles there are, once known.
    counts: HashMap<Media, i64>,
    /// For the next pill's titles; those on screen keep what they were asked for with.
    show_audiobooks: bool,

    titles: GridList,
    /// Where they come from.
    cards: Cards,
    total: i64,
    grid: CardGrid,

    is_open: bool,
    /// The page shows that there is no such person, or none who can be read.
    is_unreadable: bool,
    today: Option<Date>,
    thousands: Grouping,
    steps: Vec<Step>,
}

impl PersonPage {
    pub fn new(start: Start) -> Self {
        Self {
            cards: cards(&start.person_id, Media::All, true),
            person_id: start.person_id,
            profile: None,
            offered: vec![Media::All, Media::Movies, Media::Series],
            is_offer_known: false,
            chosen: Media::All,
            counts: HashMap::new(),
            show_audiobooks: true,
            titles: GridList::default(),
            total: 0,
            grid: CardGrid::default(),
            is_open: false,
            is_unreadable: false,
            today: None,
            thousands: Grouping::default(),
            steps: Vec::new(),
        }
    }

    // ---- On and off the screen

    fn open(&mut self, attach: Attach, scale: f32) {
        self.grid.look = attach.look;
        self.grid.scale = scale;
        self.grid.drawn = 0;
        self.thousands = attach.thousands;
        self.today = Some(attach.today);
        self.is_open = attach.current;
        self.is_unreadable = !attach.current;
        self.tell_title();
        self.show_person();
        self.show_header();
        if !attach.current {
            self.show_unreadable();
            return;
        }
        // PM-Grid-1: a person's page opens on its first pill. Back from a title goes to its card instead.
        if !self.titles.is_loaded() {
            self.draw(Draw::FocusControl(0));
        }
        if !self.is_offer_known {
            // TvPersonDetailViewModel.kt: audiobooks wait for Settings › General › Show Audiobooks.
            self.show_audiobooks = attach.audiobooks;
            self.call(Call::Types {
                person_id: self.person_id.clone(),
                show_audiobooks: self.show_audiobooks,
            });
        }
        if self.profile.is_none() {
            self.read_profile();
        } else if self.titles.is_loaded() {
            self.show(false);
        } else {
            self.read_titles();
        }
    }

    fn close(&mut self) {
        self.is_open = false;
        self.titles.leave();
        self.grid.leave();
    }

    // ---- Reading

    fn read_profile(&mut self) {
        let Some(today) = self.today else {
            return;
        };
        self.draw(Draw::Action(None));
        self.draw(Draw::State(State::Loading));
        let person_id = self.person_id.clone();
        self.call(Call::Profile { person_id, today });
    }

    /// Reads the chosen titles from their start.
    fn read_titles(&mut self) {
        self.cards = cards(&self.person_id, self.chosen, self.show_audiobooks);
        self.total = 0;
        let ask = self.titles.read_first();
        self.grid.drawn = 0;
        self.show_cards();
        self.draw(Draw::State(State::Loading));
        self.read(ask);
    }

    fn read_more(&mut self, retry: bool) {
        if let Some(ask) = self.titles.read_next(retry) {
            self.draw(Draw::More(More::Loading));
            self.read(ask);
        }
    }

    fn read(&mut self, ask: Ask) {
        let cards = self.cards.clone();
        self.call(Call::Titles { cards, ask });
    }

    fn on_answer(&mut self, call: Call, answer: Result<Answer, ApiError>) {
        match (call, answer) {
            (Call::Profile { .. }, Ok(Answer::Profile(profile))) => {
                self.profile = Some(profile);
                self.tell_title();
                self.show_person();
                self.read_titles();
            }
            (Call::Profile { .. }, Err(_)) => self.show_unreadable(),
            (Call::Types { .. }, Ok(Answer::Types(types))) => self.offer(&types),
            // The pills stay as they are, and are asked for on the next visit.
            (Call::Types { .. }, Err(_)) => {}
            (Call::Titles { ask, .. }, Ok(Answer::Titles(read))) => {
                let total = read.total;
                let is_append = self.titles.awaits() == Some(Part::More);
                if self.titles.take(ask.generation, read) {
                    self.total = total.unwrap_or(0);
                    self.show(is_append);
                }
            }
            (Call::Titles { ask, .. }, Err(_)) => {
                let is_append = self.titles.awaits() == Some(Part::More);
                if self.titles.refuse(ask.generation, false) {
                    self.show(is_append);
                }
            }
            _ => {}
        }
    }

    /// The media types the server has titles of.
    fn offer(&mut self, types: &[Option<&str>]) {
        let offered = Media::EVERY.into_iter();
        self.offered = offered
            .filter(|media| types.contains(&media.kind()))
            .collect();
        self.is_offer_known = true;
        self.show_audiobooks = self.offered.contains(&Media::Audiobooks);
        if self.offered.contains(&self.chosen) {
            self.show_header();
        } else {
            self.choose(Media::All);
        }
    }

    /// Other titles; focus stays on the pill.
    fn choose(&mut self, media: Media) {
        if media == self.chosen && self.titles.failed().is_none() {
            return;
        }
        self.chosen = media;
        self.grid.place = Place::default();
        self.show_header();
        self.read_titles();
    }

    // ---- The drawn page's events

    fn on_drawn(&mut self, event: grid_content::Event, line: usize) {
        use grid_content::Event;
        match event {
            Event::Activate { index, id } => {
                // The press may have been for titles that have been replaced since.
                let card = card_grid::card_at(&self.titles, index);
                if let Some(card) = card.filter(|card| card.content_id == id) {
                    let request = Request::Title {
                        content_id: id.clone(),
                        kind: card.kind.clone(),
                        library: None,
                    };
                    self.remember(id, index, line);
                    self.ask(request);
                }
            }
            Event::Focus { index, name, .. } => {
                self.steps.extend(self.grid.focus(index));
                if let Some(index) = index
                    && let Some(card) = card_grid::card_at(&self.titles, index)
                {
                    let id = card.content_id.clone();
                    self.remember(id, index, line);
                }
                self.ask(Request::Focused { index, name });
            }
            Event::ControlFocus { name, .. } | Event::AboveFocus { name } => {
                self.steps.extend(self.grid.focus(None));
                self.ask(Request::Focused { index: None, name });
            }
            Event::Control { index } => {
                if let Some(media) = self.offered.get(index) {
                    self.choose(*media);
                }
            }
            Event::Above => self.read_bio(),
            Event::WantPictures(keys) => {
                let mut pictures = card_grid::pictures(&self.titles, keys);
                let photo = self
                    .profile
                    .as_ref()
                    .and_then(|person| person.photo.as_ref());
                for (key, address) in &mut pictures {
                    if photo.is_some_and(|photo| photo.key() == key) {
                        *address = photo.cloned();
                    }
                }
                self.steps.push(Step::Pictures(pictures));
            }
            Event::NearEnd { .. } => self.read_more(false),
            Event::Retry if self.profile.is_none() => {
                self.is_unreadable = false;
                self.show_header();
                self.draw(Draw::FocusControl(0));
                self.read_profile();
            }
            Event::Retry => self.read_titles(),
            Event::RetryMore => self.read_more(true),
            // Of other pages.
            Event::Action
            | Event::Letter { .. }
            | Event::Person { .. }
            | Event::PersonFocus { .. } => {}
        }
    }

    fn remember(&mut self, id: String, index: usize, line: usize) {
        self.grid.place = Place {
            id: Some(id),
            index,
            line,
        };
    }

    /// The whole bio, over the page.
    fn read_bio(&mut self) {
        let Some(person) = &self.profile else {
            return;
        };
        let Some(bio) = &person.bio else {
            return;
        };
        self.ask(Request::Reader {
            title: person.name.clone(),
            facts: Some(show::facts(person)).filter(|facts| !facts.is_empty()),
            text: bio.clone(),
        });
    }

    fn on_told(&mut self, told: Told) {
        let changed = match told {
            Told::Look(look) => {
                self.grid.look = *look;
                return;
            }
            Told::Flags(flags) => {
                let id = flags.content_id.clone();
                self.titles.flag(flags);
                id
            }
            Told::Restore(restore) => {
                self.titles.restore(&restore);
                restore.content_id
            }
            _ => return,
        };
        let card = self.grid.draw_again(&self.titles, &changed);
        self.steps.extend(card.map(Step::Draw));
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

impl Page for PersonPage {
    type Drawn = grid_content::Event;
    type Draw = Draw;
    type Call = Call;

    fn step(&mut self, event: Event) -> Vec<Step> {
        match event {
            Event::Open { attach, scale } => self.open(*attach, scale),
            Event::Close => self.close(),
            Event::HostFocus(has_focus) => self.steps.extend(self.grid.host_focus(has_focus)),
            _ if !self.is_open => {}
            Event::Drawn { event, place } => self.on_drawn(event, place),
            Event::Answered { call, answer } => self.on_answer(call, answer),
            Event::TimeUp { ticket, .. } => {
                let ahead = self.grid.rested(&self.titles, ticket, None);
                self.steps.extend(ahead.map(Step::ReadAhead));
            }
            Event::Told(told) => self.on_told(told),
        }
        std::mem::take(&mut self.steps)
    }

    fn menu_card(&self) -> Option<&Card> {
        self.grid.menu_card(&self.titles)
    }

    fn describe(&self) -> String {
        format!(
            "person={} type={}",
            self.person_id,
            self.chosen.kind().unwrap_or("all")
        )
    }
}

fn cards(person_id: &str, media: Media, show_audiobooks: bool) -> Cards {
    Cards::Titles {
        source: Source::Person {
            person_id: person_id.to_owned(),
            media_type: media.kind().map(str::to_owned),
            show_audiobooks,
        },
        widths: Widths::GRID,
    }
}

#[cfg(test)]
mod tests;
