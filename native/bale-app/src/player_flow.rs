//! Who may do what when in the player: starting, mounting, recovering, seeking, changing tracks and quality, the watchdogs,
//! reconnecting, renewing a lost session, the end of a film, leaving (docs/player-flows.md).
//!
//! One event goes in with the time, and what is to be done comes out as orders ([`order::Order`]). Nothing here waits, has a
//! thread or calls Windows: what takes a while is an order with a number, and its answer another event. One flow at a time has
//! the pipeline ([`pipeline`]).

mod adoption;
mod attempt;
mod audio_report;
mod beside;
mod closing;
mod connection_lost;
mod controls;
#[cfg(any(test, feature = "debug-probes"))]
pub mod debug;
#[cfg(any(test, feature = "debug-probes"))]
pub mod debug_file;
#[cfg(any(test, feature = "debug-probes"))]
pub mod described;
mod ending;
mod error_screen;
pub mod errors;
mod film_news;
pub mod films;
mod guarded;
mod leaving;
mod mounting;
mod opening;
pub mod order;
mod pipeline;
mod place;
pub mod playback_control;
mod quality;
mod quality_change;
#[cfg(any(test, feature = "debug-probes"))]
mod quality_debug;
mod quality_meters;
mod reanchoring;
mod reconnecting;
mod recovering;
mod remounting;
mod renewing;
pub mod request;
mod room;
mod seek_watch;
mod seeking;
mod skips;
mod start_limit;
mod starting;
mod tick;
pub mod timeline;
mod tracks;
mod tracks_mount;
#[cfg(not(any(test, feature = "debug-probes")))]
pub mod viewer_build;
pub mod world;

#[cfg(test)]
mod tests;

// What only the debug server needs, under one name with the fixed answers that stand for it in a viewer's build.
#[cfg(any(test, feature = "debug-probes"))]
use debug as build;
#[cfg(not(any(test, feature = "debug-probes")))]
use viewer_build as build;

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::sync::Arc;

use bale_core::catalog::title::Title;

use attempt::Attempt;
use audio_report::AudioReport;
use beside::Pending;
use connection_lost::Lost;
use errors::Trouble;
use leaving::AfterEnd;
use order::{Event, Number, Order, Question};
use pipeline::Pipeline;
use quality::Quality;
use renewing::Renewals;
use request::PlayRequest;
use room::Room;
use seek_watch::WatchedSeek;
use skips::Skips;
use world::World;

/// One call into the state.
pub struct Turn<'a> {
    /// A clock that only goes forward, in milliseconds.
    pub ms: i64,
    /// The console has no network.
    pub is_offline: bool,
    pub world: &'a mut dyn World,
}

/// What the film does, as the controls and the subtitles hear it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shows {
    /// Until the first picture, and while another film is mounted.
    Loading,
    Playing,
    Paused,
    Buffering,
    /// The error screen.
    Error,
}

/// What waits until the state is done with what it is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Later {
    /// The film was told to play or pause, and does.
    FilmRuns(u64),
    /// Nothing followed the place where this film opened.
    EndsEmpty(u64),
    RenewSession,
    /// The change of quality or tracks that the queue of skips waited for is through.
    GoOnSkipping,
    /// The server came back before the error of a lost connection showed.
    GoOn,
}

/// The player of one visit.
pub struct PlayerFlow {
    title: Arc<Title>,
    /// The server's address. None: nobody is signed in.
    server: Option<String>,
    request: PlayRequest,
    /// It hasn't begun to shut down.
    is_active: bool,
    /// The page behind comes back, or the next episode's player takes its place.
    is_leaving: bool,
    /// The viewer left the app.
    is_suspended: bool,
    is_in_background: bool,
    /// The window still has this player.
    is_on_screen: bool,
    /// What waits for the visit's end. None: it is through.
    after_end: Option<Vec<AfterEnd>>,
    has_controls: bool,
    is_starting: bool,
    is_loading: bool,
    /// A seek runs, or a change of tracks or quality mounts another film.
    is_seeking: bool,
    /// Such a change does: its loading is a reload, not a seek.
    is_remounting: bool,
    /// The viewer paused the film, and whatever takes its place after a failure stays so.
    is_kept_paused: bool,
    shows: Shows,
    has_error: bool,
    error_text: String,
    lost: Option<Lost>,
    is_display_active: bool,
    has_resources: bool,
    /// The connection check knows that media plays.
    is_media_told: bool,
    delivery: Option<String>,
    duration: Option<f64>,
    /// Where the film is, or was when its attempt ended.
    position: f64,
    /// The last attempt has shown a picture, for a retry.
    has_played: bool,
    /// Some attempt of the visit has.
    film_began: bool,
    attempts: u64,
    attempt: Option<Attempt>,
    pipeline: Pipeline,
    room: Room,
    /// Every film that was made and not told to close.
    open_films: BTreeSet<u64>,
    /// Films that were told to close and haven't said yet that they are gone.
    closing: HashSet<u64>,
    head_start: Option<Number>,
    /// What went out for the next episode as soon as it was clear that it follows.
    next_head_start: Option<Number>,
    skips: Skips,
    /// The film that a seek or a change mounted, once it can be used.
    replacement: Option<u64>,
    watched_seek: Option<WatchedSeek>,
    quality: Quality,
    audio_reports: Vec<AudioReport>,
    renewals: Renewals,
    sampled_at: i64,
    last_number: Number,
    /// What the flow that has the pipeline asked for and waits for.
    asked: Option<Number>,
    pending: HashMap<Number, Pending>,
    /// Questions whose answer nobody waits for any more.
    called_off: HashSet<Number>,
    later: VecDeque<Later>,
    #[cfg(any(test, feature = "debug-probes"))]
    debug: debug::DebugState,
    /// How often something in here panicked.
    panics: u32,
}

impl PlayerFlow {
    /// Its numbers begin after `last_number`, so that no other visit has the same.
    pub fn new(
        title: Arc<Title>,
        server: Option<String>,
        request: PlayRequest,
        last_number: Number,
    ) -> Self {
        Self {
            title,
            server,
            last_number,
            request,
            is_active: true,
            is_leaving: false,
            is_suspended: false,
            is_in_background: false,
            is_on_screen: true,
            after_end: Some(Vec::new()),
            has_controls: true,
            is_starting: false,
            is_loading: false,
            is_seeking: false,
            is_remounting: false,
            is_kept_paused: false,
            shows: Shows::Loading,
            has_error: false,
            error_text: String::new(),
            lost: None,
            is_display_active: false,
            has_resources: false,
            is_media_told: false,
            delivery: None,
            duration: None,
            position: 0.0,
            has_played: false,
            film_began: false,
            attempts: 0,
            attempt: None,
            pipeline: Pipeline::default(),
            room: Room::default(),
            open_films: BTreeSet::new(),
            closing: HashSet::new(),
            head_start: None,
            next_head_start: None,
            skips: Skips::default(),
            replacement: None,
            watched_seek: None,
            quality: Quality::default(),
            audio_reports: Vec::new(),
            renewals: Renewals::default(),
            sampled_at: 0,
            asked: None,
            pending: HashMap::new(),
            called_off: HashSet::new(),
            later: VecDeque::new(),
            #[cfg(any(test, feature = "debug-probes"))]
            debug: debug::DebugState::default(),
            panics: 0,
        }
    }

    /// One thing happened. What follows from it is done when this returns, up to what has to be waited for. The owner calls
    /// [`Self::handle_safely`].
    fn handle(&mut self, turn: &mut Turn<'_>, event: Event) {
        self.hear(turn, event);
        self.settle(turn);
    }

    fn hear(&mut self, turn: &mut Turn<'_>, event: Event) {
        match event {
            Event::Loaded => self.loaded(turn),
            Event::Tick => self.tick(turn),
            Event::Woke => {}
            Event::Answered(number, answer) => self.hear_answer(turn, number, answer),
            Event::Film(film, news) => self.hear_of_film(turn, film, news),
            Event::FilmClosed(film) => self.film_closed(film),
            Event::Controls(requests) => self.carry_all(turn, requests),
            Event::Back => self.back(turn),
            Event::Suspend(leave) => self.suspend(turn, leave),
            Event::Resume { is_in_background } => self.resume(turn, is_in_background),
            Event::LeaveScreen => self.leave_screen(turn),
            Event::ServerBack => self.server_is_back(turn),
            #[cfg(any(test, feature = "debug-probes"))]
            Event::Debug(number, command) => self.debug_command(turn, number, command),
        }
    }

    fn settle(&mut self, turn: &mut Turn<'_>) {
        self.wake_beside(turn);
        self.advance(turn);
        while let Some(later) = self.later.pop_front() {
            match later {
                Later::FilmRuns(film) => self.film_runs(turn, film),
                Later::EndsEmpty(film) => self.end_empty_film(turn, film),
                Later::RenewSession => self.go_on_renewing(turn),
                Later::GoOnSkipping => self.go_on_skipping(turn),
                Later::GoOn => self.go_on(turn),
            }
            self.advance(turn);
        }
        self.send_debug_replies(turn);
    }

    /// When the state has to hear [`Event::Woke`], if nothing else happens before.
    pub fn next_wake(&self) -> Option<i64> {
        let beside = self.next_wake_beside();
        self.pipeline.limit().into_iter().chain(beside).min()
    }

    /// The visit has ended, and nothing that it asked for is still to be heard of.
    pub fn is_over(&self) -> bool {
        let is_waiting = !self.pending.is_empty() || !self.called_off.is_empty();
        self.after_end.is_none() && !is_waiting && !self.pipeline.is_busy()
    }

    fn loaded(&mut self, turn: &mut Turn<'_>) {
        if self.is_here() {
            turn.world.order(Order::RunClock(true));
            self.start(turn);
        }
    }

    /// The viewer sees this player, and it goes on.
    fn is_here(&self) -> bool {
        self.is_active && !self.is_leaving && !self.is_suspended
    }

    /// This film plays or opens, and what happens to it counts.
    fn is_current(&self, mount: u64) -> bool {
        self.is_here()
            && (self.attempt.as_ref()).is_some_and(|a| !a.is_cancelled && a.mount(mount).is_some())
    }

    /// The attempt goes on. A flow that waited has to ask, since the viewer may have left meanwhile.
    fn is_attempt_over(&self) -> bool {
        self.attempt.as_ref().is_none_or(|a| a.is_cancelled)
    }

    fn say(&self, turn: &mut Turn<'_>, line: impl Into<String>) {
        turn.world.order(Order::Log(line.into()));
    }

    fn say_trouble(&self, turn: &mut Turn<'_>, operation: &str, trouble: &Trouble) {
        self.say(turn, trouble.line(operation));
    }

    fn next_number(&mut self) -> Number {
        self.last_number += 1;
        self.last_number
    }

    /// Asks for what the flow that has the pipeline waits for next.
    fn ask(&mut self, turn: &mut Turn<'_>, question: Question) -> Number {
        let number = self.next_number();
        self.asked = Some(number);
        turn.world.order(Order::Ask(number, Box::new(question)));
        number
    }

    fn set_loading(&mut self, turn: &mut Turn<'_>, is_loading: bool) {
        self.is_loading = is_loading;
        self.tell(turn, world::ControlsNews::WaitChanged);
    }

    /// Another film is on its way.
    fn begin_loading(&mut self, turn: &mut Turn<'_>) {
        self.shows = Shows::Loading;
        self.set_loading(turn, true);
    }

    fn set_display_active(&mut self, turn: &mut Turn<'_>, is_active: bool) {
        if std::mem::replace(&mut self.is_display_active, is_active) != is_active {
            turn.world.order(Order::SetDisplayActive(is_active));
        }
    }
}

/// The debug server's scripts read lines and answers that a viewer's build leaves out.
const fn is_debug_build() -> bool {
    cfg!(any(test, feature = "debug-probes"))
}

/// Yes and no as the log's readers know them.
const fn capital(is_so: bool) -> &'static str {
    if is_so { "True" } else { "False" }
}
