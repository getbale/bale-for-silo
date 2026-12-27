//! What a page is: a state with one function, [`Page::step`]. An event goes in, and what is to be done comes out, in its
//! order. A page reads nothing, draws nothing and keeps no time itself; native/bale-native does that for it, the same way
//! for every page (`app_abi`). It lives as long as its place in the navigation, on screen or not, so that a return shows
//! what it had.

use std::time::Duration;

use bale_core::api::{Api, ApiError};
use bale_core::catalog::address::Address;
use bale_core::catalog::card::Card;
use bale_core::session_memory::Memory;
use bale_core::title_calls::{TitleArguments, TitleMemory, Write};

use crate::card_menu::CardMenu;
use crate::host::{Attach, Request, Told};

/// How long a card keeps focus before its title is read ahead (behavior-spec TM-5).
pub const REST: Duration = Duration::from_millis(150);

pub trait Page: 'static {
    /// What the drawn page tells.
    type Drawn;
    /// A change of the drawn page.
    type Draw;
    type Call: Call;

    /// The time it is, in Unix seconds: told before every event, for a page whose pictures' addresses run out.
    fn clock(&mut self, _now: i64) {}

    /// Takes an event, and says what is to be done.
    fn step(&mut self, event: Event<Self::Drawn, Self::Call>) -> Vec<Step<Self::Draw, Self::Call>>;

    /// The card with focus, for its menu; None where there is none.
    fn menu_card(&self) -> Option<&Card> {
        None
    }

    /// The menu of the card with focus, for a page that says itself what its rows are and does what they say
    /// ([`Told::CardMenuOpened`], [`Told::CardChosen`]).
    fn card_menu(&self) -> Option<CardMenu> {
        None
    }

    /// The page and what it shows, for the debug server.
    fn describe(&self) -> String;
}

/// A call to the server, with everything it needs. It comes back with its answer, by which the page knows it.
pub trait Call: Send + 'static {
    type Answer: Send + 'static;

    /// What the log calls it.
    fn name(&self) -> &'static str;

    /// Waits for the server, on a worker. It is made once more when the server refuses the login. `memory`: what the
    /// calls to this server share.
    fn make(&self, api: Api, memory: &Memory) -> Result<Self::Answer, ApiError>;

    /// A write that what is known of the titles depends on begins, before anything is sent: a title that is asked for
    /// after the press waits for it. It is over when the value is dropped.
    fn begin_write(&self, _titles: &TitleMemory) -> Option<Write> {
        None
    }

    /// It goes on when the page leaves the screen, and its answer comes all the same: a write, or a read whose answer the
    /// page keeps for its return. Any other call ends with the visit, and has no answer after it.
    fn outlives_the_visit(&self) -> bool {
        false
    }

    /// A number for the calls that the page ends together, before the visit's end ([`Step::End`]). Not for one that outlives
    /// the visit.
    fn group(&self) -> Option<u8> {
        None
    }

    /// The answer of a server that has nothing to show, for the debug server. None: this call has no such answer.
    #[cfg(any(test, feature = "debug-probes"))]
    fn empty_answer(&self) -> Option<Self::Answer> {
        None
    }
}

#[derive(Debug)]
pub enum Event<Drawn, C: Call> {
    /// The page goes on screen, for the first time or again. `scale`: physical pixels to an epx.
    Open {
        attach: Box<Attach>,
        scale: f32,
    },
    /// It left the screen.
    Close,
    /// The host's keyboard focus came to the page or left it.
    HostFocus(bool),
    /// From the drawn page. `place`: where the focused card rests, the line of a grid or the slot of a row.
    Drawn {
        event: Drawn,
        place: usize,
    },
    Answered {
        call: C,
        answer: Result<C::Answer, ApiError>,
    },
    /// The time of [`Step::Wait`] is over.
    TimeUp {
        timer: u8,
        ticket: u64,
    },
    Told(Told),
    /// What the page follows ([`Step::Follow`]) has changed: read again.
    Outdated,
}

#[derive(Debug, PartialEq)]
pub enum Step<Draw, C> {
    Draw(Draw),
    Call(C),
    /// End the calls with this number that are on their way ([`Call::group`]): they have no answer.
    End(u8),
    /// Get these pictures for the drawn page; None: there is none.
    Pictures(Vec<(String, Option<Address>)>),
    /// Answer with [`Event::TimeUp`]. It replaces what the same timer of this page waited for; the page ignores a ticket
    /// that it doesn't wait for any more.
    Wait {
        timer: u8,
        ticket: u64,
        after: Duration,
    },
    /// Read a title's page ahead (behavior-spec PM-Grid-4).
    ReadAhead(TitleArguments),
    /// Follow what changes for this profile on other devices, until the visit ends: [`Event::Outdated`] tells it.
    Follow(String),
    /// Only for a page on screen.
    Ask(Request),
}

/// Numbers that tell what a page waits for from what it waited for before.
#[derive(Debug, Default)]
pub struct Tickets(u64);

impl Tickets {
    pub fn issue(&mut self) -> u64 {
        self.0 += 1;
        self.0
    }

    /// The one that was issued last; 0 before the first.
    pub fn last(&self) -> u64 {
        self.0
    }
}
