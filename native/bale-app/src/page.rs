//! What a page is: a state with one function, [`Page::step`]. An event goes in, and what is to be done comes out, in its
//! order. A page reads nothing, draws nothing and keeps no time itself; native/bale-native does that for it, the same way
//! for every page (`app_abi`). It lives as long as its place in the navigation, on screen or not, so that a return shows
//! what it had.

use std::sync::Arc;
use std::time::Duration;

use bale_core::api::{Api, ApiError};
use bale_core::catalog::address::Address;
use bale_core::catalog::title::Title;
use bale_core::session_memory::Memory;
use bale_core::title_calls::{TitleArguments, TitleMemory, Write};

use ui::input::Action;
use ui::text_entry::Notice;

use crate::host::{Attach, Request, Told};
use crate::text_fields;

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

    /// How often the viewer has changed something of a title so far (`TitleMemory::changes`): told before every event, for a
    /// page that has to know whether what it shows may be old.
    fn title_changes(&mut self, _changes: u64) {}

    /// Takes an event, and says what is to be done.
    fn step(&mut self, event: Event<Self::Drawn, Self::Call>) -> Vec<Step<Self::Draw, Self::Call>>;

    /// The viewer pressed a direction: told before the drawn page moves the focus.
    fn direction_pressed(&mut self) -> Vec<Step<Self::Draw, Self::Call>> {
        Vec::new()
    }

    /// Focus is in a text field that the drawn page has no focus on of its own, or on something beside that: the drawn page
    /// shows no focus, and the page gets the keys that the field doesn't use ([`Self::key_beside`]).
    fn is_beside(&self) -> bool {
        false
    }

    /// Back is the page's wherever its focus is ([`Self::key_beside`]), before the drawn page has it.
    fn takes_back(&self) -> bool {
        false
    }

    /// A press while [`Self::is_beside`], or a direction that is held; Back while [`Self::takes_back`]. None: the page has no
    /// use for it, and Up or Back leaves the page.
    fn key_beside(&mut self, _key: Action) -> Option<Vec<Step<Self::Draw, Self::Call>>> {
        None
    }

    /// Up from the top of what is drawn, or Back where nothing drawn goes back. None: it leaves the page.
    fn leave(&mut self, _key: Action) -> Option<Vec<Step<Self::Draw, Self::Call>>> {
        None
    }

    /// Select acts again and again while it is held, as a direction does.
    fn repeats_select(&self) -> bool {
        false
    }

    /// The Menu key while [`Self::is_beside`]. None: the page has no use for it.
    fn menu_beside(&mut self) -> Option<Vec<Step<Self::Draw, Self::Call>>> {
        None
    }

    /// For a page that is on screen around another one: that one had no use for Back. `has_focus`: focus is on it. None:
    /// this page has none either, and Back leaves it.
    fn back_from_below(&mut self, _has_focus: bool) -> Option<Vec<Step<Self::Draw, Self::Call>>> {
        None
    }

    /// The bar of a page that comes before there is a shell ([`BackBar::of_its_own`](crate::back_bar::BackBar::of_its_own)), and
    /// whether it has Back from the start; else [`Request::BackButton`] says when. None: the page has the shell's bar over it,
    /// or one with Back where it covers the shell.
    fn own_bar(&self) -> Option<bool> {
        None
    }

    /// Bale's start screen is over the page until it says what it has ([`Request::Cover`]).
    fn starts_covered(&self) -> bool {
        false
    }

    /// The title that the page has just asked the host to do something with ([`Request::OpenPlayer`], [`Request::WarmDecoder`]).
    fn handed_title(&self, _id: &str) -> Option<&Arc<Title>> {
        None
    }

    /// What it asks the viewer to be told ([`Request::Toast`]) is still said once the viewer has left it.
    fn speaks_once_left(&self) -> bool {
        true
    }

    /// The page and what it shows, for the debug server.
    fn describe(&self) -> String;
}

/// A call to the server, with everything it needs. It comes back with its answer, by which the page knows it.
pub trait Call: Send + 'static {
    type Answer: Send + 'static;

    /// What the log calls it.
    fn name(&self) -> &'static str;

    /// What the log says of its answer; mostly nothing. A failure is logged for every call.
    fn report(&self, _answer: &Self::Answer) -> Option<String> {
        None
    }

    /// Waits for the server, on a worker. It is made once more when the server refuses the login. `memory`: what the
    /// calls to this server share.
    fn make(&self, api: Api, memory: &Memory) -> Result<Self::Answer, ApiError>;

    /// Its answer may be in the session already. Then [`Self::at_hand`] is asked first.
    fn may_be_at_hand(&self) -> bool {
        false
    }

    /// The answer that the session has: the page gets it before anything is on screen. None: it has none, and the call is
    /// made. It doesn't wait.
    fn at_hand(&self, _api: Api, _memory: &Memory) -> Option<Self::Answer> {
        None
    }

    /// A write that what is known of the titles depends on begins, before anything is sent: a title that is asked for
    /// after the press waits for it. It is over when the value is dropped.
    fn begin_write(&self, _titles: &TitleMemory) -> Option<Write> {
        None
    }

    /// What it waits for before it asks for the login, on a worker.
    fn prepare(&self, _memory: &Memory) {}

    /// It goes on when the page leaves the screen, and its answer comes all the same: a write, or a read whose answer the
    /// page keeps for its return. Any other call ends with the visit, and has no answer after it.
    fn outlives_the_visit(&self) -> bool {
        false
    }

    /// Of the calls that outlive the visit: it ends when there is no way back to the page. Not for a write.
    fn ends_with_the_page(&self) -> bool {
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
    /// From a text field of the page ([`Step::Fields`]), or the keyboard.
    Field(Notice),
    /// What the page follows ([`Step::Follow`]) has changed: read again.
    Outdated,
}

#[derive(Debug, PartialEq)]
pub enum Step<Draw, C> {
    Draw(Draw),
    Call(C),
    /// For the page's text fields.
    Fields(text_fields::Change),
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
