//! The player as the viewer has it: one owner for each visit ([`visit::Visit`]), which holds its film, its subtitles, its
//! controls and its play, tells `bale_app::player_flow` what happens to them, and does what that orders. What only
//! the program has, it is asked for ([`host`]). Everything here is on the UI thread, unless it says otherwise.
//!
//! A thread, a timer or the page knows a visit only by its number, so that nothing keeps one that is over.

mod attempt;
mod controls;
#[cfg(feature = "debug-probes")]
mod debug;
#[cfg(feature = "debug-probes")]
pub mod debug_commands;
mod drawing;
pub mod error_screen;
mod films;
pub mod from_host;
pub mod host;
pub mod keys;
pub mod layer;
mod opening;
mod orders;
pub mod outside;
pub mod prepared;
mod questions;
pub mod session;
mod start;
mod stats;
pub mod subtitle_place;
mod subtitles;
mod visit;
mod world;

use std::cell::RefCell;
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use bale_app::player_flow::order::{Answer, Event, Leave};

use crate::app_log;
use crate::pages::window::coming_back;
#[cfg(feature = "debug-probes")]
pub use debug::{
    coming, draw_subtitles, drawn_texts, frame_trace, pane_key, reset_layer, rows, says,
    show_other_rows, show_sample_notice, shown,
};
use visit::Visit;

#[derive(Default)]
struct Visits {
    last: u64,
    open: HashMap<u64, Rc<Visit>>,
    /// The one that the window shows. Another may still end what it has begun.
    on_screen: Option<u64>,
}

thread_local! {
    static VISITS: RefCell<Visits> = RefCell::default();
}

/// A panic ends here. The app goes on, and so does whatever else the player does.
fn guarded<T>(work: impl FnOnce() -> T) -> Option<T> {
    let done = catch_unwind(AssertUnwindSafe(work));
    done.inspect_err(|_| app_log::failure("the player panicked"))
        .ok()
}

/// The visit with this number. None: it is over.
fn visit(number: u64) -> Option<Rc<Visit>> {
    VISITS.with_borrow(|visits| visits.open.get(&number).cloned())
}

/// Something of a visit, if there still is one.
fn with<T>(number: u64, work: impl FnOnce(&Rc<Visit>) -> T) -> Option<T> {
    let visit = visit(number)?;
    guarded(|| work(&visit))
}

fn happen(number: u64, event: Event) {
    with(number, |visit| visit.happen(event));
}

/// The next visit's number. It takes the screen as it opens.
fn next_number() -> u64 {
    VISITS.with_borrow_mut(|visits| {
        visits.last += 1;
        visits.last
    })
}

fn add(visit: Rc<Visit>) {
    VISITS.with_borrow_mut(|visits| {
        visits.on_screen = Some(visit.number);
        visits.open.insert(visit.number, visit);
    });
}

/// Nothing more comes of this one.
fn forget(number: u64) {
    let visit = VISITS.with_borrow_mut(|visits| visits.open.remove(&number));
    #[cfg(feature = "debug-probes")]
    debug_commands::over(number);
    // Outside the borrow: what it still holds may have something to say as it goes.
    drop(visit);
}

fn on_screen() -> Option<u64> {
    VISITS.with_borrow(|visits| visits.on_screen)
}

fn is_on_screen(number: u64) -> bool {
    on_screen() == Some(number)
}

/// This one's page is gone, whatever the window shows now.
fn left(number: u64) {
    VISITS.with_borrow_mut(|visits| visits.on_screen.take_if(|shown| *shown == number));
}

// ---- What the window tells the player that is on screen

/// The viewer went back. False: there is no player.
pub fn takes_back() -> bool {
    let player = on_screen();
    player
        .inspect(|player| happen(*player, Event::Back))
        .is_some()
}

/// The server answers, and nobody knew that it does: a film that lost its connection may go on.
pub fn server_is_back() {
    if let Some(player) = on_screen() {
        happen(player, Event::ServerBack);
    }
}

/// Nothing fades any more: the films that waited for it can open.
pub fn settled() {
    let visits: Vec<_> = VISITS.with_borrow(|visits| visits.open.values().cloned().collect());
    for visit in visits {
        for number in visit.questions.settled() {
            guarded(|| visit.answer(number, Answer::Done));
        }
    }
}

/// Something else takes the screen.
pub fn leaves_screen() {
    let player = VISITS.with_borrow_mut(|visits| visits.on_screen.take());
    if let Some(player) = player {
        happen(player, Event::LeaveScreen);
    }
}

/// The app was left, by the window's number for it. The film ends, and the window hears when it has.
pub fn close(leave: u64) {
    match on_screen().and_then(visit) {
        Some(player) => player.happen(Event::Suspend(Leave::Background(leave))),
        None => closed(leave),
    }
}

fn closed(leave: u64) {
    coming_back::hear(bale_app::coming_back::Event::PlayerClosed { leave });
}

/// The app is back. What was closed meanwhile leaves the screen.
pub fn goes_back() {
    if let Some(player) = on_screen() {
        let is_in_background = coming_back::is_away();
        happen(player, Event::Resume { is_in_background });
    }
}
