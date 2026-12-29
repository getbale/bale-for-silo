//! The page of a title that can be requested (ui-pages.md B.2 item 11; behavior-spec.md PM-Req; TvRequestDetailScreen.kt):
//! what the server says of it, the viewer's request for it, and "More like this".

mod actions;
mod calls;
mod show;

use bale_core::api::ApiError;
use bale_core::request_calls::{RequestedTitle, Shown, TitleArguments};
use ui::detail_content::{self, State};
use ui::detail_event::{About, Subject};
use ui::detail_loading::LoadingShape;

use crate::detail_cards::Draw;
use crate::host::{Attach, Request, Told};
use crate::page::{self, Page, Tickets};
use crate::title_page::focus_on_page;

use self::actions::Changes;
pub use self::calls::{Answer, Call};
use self::show::{Day, Focused};

pub type Event = page::Event<detail_content::Event, Call>;
pub type Step = page::Step<Draw, Call>;

/// What a page starts with.
#[derive(Debug)]
pub struct Start {
    /// Whose requests: the host counts the viewers, and every call says whose it is.
    pub viewer: u64,
    /// "movie" or "series".
    pub media_type: String,
    pub tmdb_id: i64,
}

/// Where focus comes back to when a page opened over this one is left.
#[derive(Debug, PartialEq)]
enum Place {
    /// The first button, whatever it is by then.
    Primary,
    Cancel,
    Follow,
    Synopsis,
    /// Of "More like this", by its key.
    Card(String),
}

pub struct RequestTitlePage {
    start: Start,
    /// None while the page is off the screen: it is always read again.
    title: Option<RequestedTitle>,
    /// The read on its way.
    reading: Option<u64>,
    /// The error stands in place of the title.
    has_failed: bool,
    /// The last read failed, and may not the next time.
    can_pass: bool,
    /// The title as it was last drawn: what the buttons do.
    drawn: Shown,
    /// Why the last action failed; empty for none. It stays until the next one.
    alert: String,
    changes: Changes,
    /// Of the viewer's request.
    day: Day,

    place: Place,
    /// Focus is to be put on `place` with the next drawing, the first of a visit.
    returns: bool,
    /// What has focus, for the debug server.
    focused: Focused,

    is_open: bool,
    tickets: Tickets,
    steps: Vec<Step>,
}

impl RequestTitlePage {
    pub fn new(start: Start) -> Self {
        Self {
            start,
            title: None,
            reading: None,
            has_failed: false,
            can_pass: false,
            drawn: Shown::default(),
            alert: String::new(),
            changes: Changes::default(),
            day: Day::default(),
            place: Place::Primary,
            returns: true,
            focused: Focused::Nothing,
            is_open: false,
            tickets: Tickets::default(),
            steps: Vec::new(),
        }
    }

    // ---- On and off the screen

    fn open(&mut self, attach: &Attach) {
        self.is_open = attach.current;
        self.ask(Request::Page {
            title: "Request detail".to_owned(),
        });
        if attach.current {
            self.read();
        }
    }

    /// Only the place focus was in stays. A change on its way goes on, and nobody hears how it ends.
    fn close(&mut self) {
        self.is_open = false;
        self.title = None;
        self.reading = None;
        self.has_failed = false;
        self.can_pass = false;
        self.drawn = Shown::default();
        self.alert.clear();
        self.changes = Changes::default();
        self.day = Day::default();
        self.returns = true;
        self.focused = Focused::Nothing;
    }

    // ---- Reading

    /// The title and the viewer's own requests, both read anew. What is shown stays meanwhile.
    fn read(&mut self) {
        let ticket = self.tickets.issue();
        self.reading = Some(ticket);
        self.has_failed = false;
        self.can_pass = false;
        self.call(Call::Title {
            ticket,
            arguments: TitleArguments {
                viewer: self.start.viewer,
                media_type: self.start.media_type.clone(),
                id: self.start.tmdb_id,
                force: true,
            },
        });
    }

    /// In place of the error.
    fn retry(&mut self) {
        self.draw(Draw::State(State::Loading(LoadingShape::Movie)));
        self.read();
    }

    fn on_title(&mut self, ticket: u64, answer: Result<Answer, ApiError>) {
        if self.reading.take_if(|reading| *reading == ticket).is_none() {
            return;
        }
        match answer {
            Ok(Answer::Title(title)) => {
                self.title = Some(*title);
                self.show();
            }
            // Another viewer came, whose page this isn't.
            Err(ApiError::Stopped) | Ok(_) => {}
            Err(error) => {
                self.can_pass = error.can_pass();
                self.show_failure(&error);
            }
        }
    }

    fn on_answer(&mut self, call: Call, answer: Result<Answer, ApiError>) {
        match call {
            Call::Title { ticket, .. } => self.on_title(ticket, answer),
            Call::Create { ticket, .. } => self.on_requested(ticket, answer),
            Call::Cancel { ticket, .. } => self.on_cancelled(ticket, answer),
            Call::Follow { ticket, arguments } => self.on_followed(ticket, arguments.on, answer),
        }
    }

    // ---- The drawn page's events

    fn on_drawn(&mut self, event: detail_content::Event) {
        use detail_content::Event;
        match event {
            Event::Focus(subject) => self.on_focus(subject),
            Event::Action { kind, .. } => match kind {
                "cancel" => self.press_cancel(),
                "follow" => self.press_follow(),
                _ => self.press_primary(),
            },
            Event::Card(subject) => self.open_card(&subject),
            Event::Synopsis => self.open_reader(),
            Event::WantPictures(keys) => {
                let pictures = match &self.title {
                    Some(title) => title.pictures(keys),
                    None => keys.into_iter().map(|key| (key, None)).collect(),
                };
                self.steps.push(Step::Pictures(pictures));
            }
            // Retry.
            Event::Button => self.retry(),
            // There are no seasons here, and no card has a menu.
            Event::Tab(_) | Event::Edge(_) | Event::Press(_) => {}
        }
    }

    fn on_focus(&mut self, subject: Subject) {
        const NOTHING: i32 = -5;
        if subject.first == NOTHING {
            // Nothing on the page takes focus (PM-Req-1).
            self.focused = Focused::Above;
            self.ask(Request::FocusAbove);
            return;
        }
        self.ask(focus_on_page(&subject));
        let index = usize::try_from(subject.second).unwrap_or_default();
        self.focused = match subject.about {
            About::Card { item, column, .. } => {
                self.place = Place::Card(item.unwrap_or_default());
                Focused::Card(column)
            }
            About::Action(kind) => {
                self.place = Place::of_action(kind);
                Focused::Action(index, kind)
            }
            About::Synopsis => {
                self.place = Place::Synopsis;
                Focused::Synopsis
            }
            About::Tab(_) | About::Nothing => Focused::Retry,
        };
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

impl Place {
    fn of_action(kind: &str) -> Self {
        match kind {
            "cancel" => Self::Cancel,
            "follow" => Self::Follow,
            _ => Self::Primary,
        }
    }
}

impl Page for RequestTitlePage {
    type Drawn = detail_content::Event;
    type Draw = Draw;
    type Call = Call;

    fn step(&mut self, event: Event) -> Vec<Step> {
        match event {
            Event::Open { attach, .. } => self.open(&attach),
            Event::Close => self.close(),
            _ if !self.is_open => {}
            Event::Drawn { event, .. } => self.on_drawn(event),
            Event::Answered { call, answer } => self.on_answer(call, answer),
            Event::Told(Told::Day { time, day }) => self.on_day(time, day),
            Event::Told(Told::ServerBack) if self.can_pass => match self.title {
                Some(_) => self.read(),
                None => self.retry(),
            },
            Event::HostFocus(_)
            | Event::TimeUp { .. }
            | Event::Told(_)
            | Event::Field(_)
            | Event::Outdated => {}
        }
        std::mem::take(&mut self.steps)
    }

    fn describe(&self) -> String {
        self.description()
    }
}

#[cfg(test)]
mod tests;
