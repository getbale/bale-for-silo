//! One visit to the player: what it has, and how what happens to it reaches the flows one after another.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use bale_app::player_flow::order::{Event, Number};
use bale_app::player_flow::request::PlayRequest;
use bale_app::player_flow::{PlayerFlow, Turn};
use bale_app::player_host::Ask;
use bale_core::abi_api::ApiSession;
use bale_core::catalog::title::Title;
use ui::log;
use ui::win::UiThread;
use windows::Foundation::TypedEventHandler;
use windows::System::{DispatcherQueue, DispatcherQueueTimer};

use super::super::app_abi::timers::Waiting;
use super::attempt::Attempts;
use super::controls::{Controls, FaceWork};
use super::error_screen::ErrorScreen;
use super::films::Films;
use super::host::{Host, HostFacts};
use super::outside::Outside;
use super::questions::Questions;
use super::stats::Statistics;
use super::subtitles::Subtitles;
use super::world::Hands;
use super::{forget, guarded, happen, is_on_screen};
use crate::console::{self, Console};
use crate::film;

/// As often as the controls and the watchdogs look at the film.
const TICK: Duration = Duration::from_millis(100);
/// A visit's questions begin at its number times this, so that no two visits have the same one.
const NUMBERS_OF_A_VISIT: u32 = 32;

pub enum Happened {
    Flow(Event),
    /// Something that concerns only the controls, until they ask for more.
    Controls(FaceWork),
}

pub struct Visit {
    pub number: u64,
    pub host: Host,
    pub ui: UiThread,
    /// Of the login that the visit began with.
    pub session: Arc<ApiSession>,
    /// Another one once a debug file has said what it is.
    pub title: RefCell<Arc<Title>>,
    /// The library that the title was opened from.
    pub library: Option<String>,
    pub request: PlayRequest,
    flow: RefCell<PlayerFlow>,
    happened: RefCell<VecDeque<Happened>>,
    is_busy: Cell<bool>,
    /// What the page said before the step at hand.
    facts: Cell<HostFacts>,
    wake: RefCell<Wake>,
    clock: RefCell<Option<Clock>>,
    pub attempts: Attempts,
    pub controls: Controls,
    pub error: ErrorScreen,
    pub films: Films,
    pub outside: Outside,
    pub questions: Questions,
    pub statistics: Statistics,
    pub subtitles: Subtitles,
}

/// What a visit begins with.
pub struct Beginning {
    pub number: u64,
    pub host: Host,
    pub ui: UiThread,
    pub session: Arc<ApiSession>,
    pub title: Arc<Title>,
    pub library: Option<String>,
    pub request: PlayRequest,
    pub controls: Controls,
    pub subtitles: Subtitles,
}

/// Milliseconds on the clock that the films have too.
pub fn now_ms() -> i64 {
    (film::seconds() * 1000.0) as i64
}

impl Visit {
    pub fn new(begins: Beginning, server: Option<String>) -> Self {
        let flow = PlayerFlow::new(
            Arc::clone(&begins.title),
            server,
            begins.request.clone(),
            begins.number << NUMBERS_OF_A_VISIT,
        );
        Self {
            number: begins.number,
            host: begins.host,
            ui: begins.ui,
            session: begins.session,
            title: RefCell::new(begins.title),
            library: begins.library,
            request: begins.request,
            flow: RefCell::new(flow),
            happened: RefCell::default(),
            is_busy: Cell::default(),
            facts: Cell::default(),
            wake: RefCell::default(),
            clock: RefCell::default(),
            attempts: Attempts::default(),
            controls: begins.controls,
            error: ErrorScreen::default(),
            films: Films::default(),
            outside: Outside::default(),
            questions: Questions::default(),
            statistics: Statistics::default(),
            subtitles: begins.subtitles,
        }
    }

    /// Something happened. It has its effect now, or right after the step that is under way.
    pub fn happen(self: &Rc<Self>, event: Event) {
        self.note(Happened::Flow(event));
        self.carry_on();
    }

    /// The same for the controls.
    pub fn tell_controls(self: &Rc<Self>, work: FaceWork) {
        self.note(Happened::Controls(work));
        self.carry_on();
    }

    /// For later in the turn that is under way.
    pub fn note(&self, happened: Happened) {
        self.happened.borrow_mut().push_back(happened);
    }

    pub fn carry_on(self: &Rc<Self>) {
        let Some(busy) = Busy::begin(&self.is_busy) else {
            return;
        };
        loop {
            let next = self.happened.borrow_mut().pop_front();
            let Some(next) = next else {
                break;
            };
            guarded(|| self.hear(next));
        }
        guarded(|| self.wait());
        drop(busy);
        if self.is_over() {
            forget(self.number);
            self.host.ask(&Ask::Over);
        }
    }

    fn hear(self: &Rc<Self>, next: Happened) {
        self.facts.set(self.host.facts());
        match next {
            Happened::Flow(event) => {
                self.flow(|flow, turn| flow.handle_safely(turn, event));
            }
            Happened::Controls(work) => self.work_on_controls(work),
        }
    }

    /// Something of the flows, with everything they need. Not from within a step of theirs.
    pub fn flow<T>(self: &Rc<Self>, work: impl FnOnce(&mut PlayerFlow, &mut Turn<'_>) -> T) -> T {
        let mut hands = Hands(Rc::clone(self));
        let mut turn = Turn {
            ms: now_ms(),
            is_offline: console::here().is_some_and(Console::is_offline),
            world: &mut hands,
        };
        work(&mut self.flow.borrow_mut(), &mut turn)
    }

    /// A question that has to be answered before this returns. None: a step is under way, and nothing can be asked.
    pub fn at_once<T>(self: &Rc<Self>, work: impl FnOnce(&Rc<Self>) -> T) -> Option<T> {
        let busy = Busy::begin(&self.is_busy)?;
        self.facts.set(self.host.facts());
        let answer = guarded(|| work(self));
        drop(busy);
        self.carry_on();
        answer
    }

    /// What the page said last.
    pub fn facts(&self) -> HostFacts {
        self.facts.get()
    }

    // ---- Time

    pub fn run_clock(&self, runs: bool) {
        let clock = runs.then(|| Clock::start(self.number));
        *self.clock.borrow_mut() = clock.and_then(|clock| {
            clock
                .inspect_err(|error| log::write(&format!("the player has no clock: {error}")))
                .ok()
        });
    }

    /// Waits for what the flows wait for.
    fn wait(&self) {
        let next = self.flow.borrow().next_wake();
        let waits = self.wake.borrow_mut().until(self.number, next);
        if let Err(error) = waits {
            log::write(&format!("the player can't wait: {error}"));
        }
    }

    /// The flows have to look again at what they wait for.
    pub fn woke(self: &Rc<Self>) {
        self.wake.borrow_mut().at = None;
        self.happen(Event::Woke);
    }

    /// The subtitles have something to do on this thread.
    pub fn step_subtitles(self: &Rc<Self>) {
        self.at_once(|visit| {
            let now = visit.flow(|flow, turn| flow.moment(turn));
            visit.subtitles.step(&now);
        });
    }

    /// The page has another size.
    pub fn lay_out_subtitles(self: &Rc<Self>) {
        self.at_once(|visit| visit.subtitles.lay_out(visit.films.picture_size()));
    }

    /// Nothing more comes, and the window has something else.
    fn is_over(&self) -> bool {
        self.happened.borrow().is_empty()
            && self.flow.try_borrow().is_ok_and(|flow| flow.is_over())
            && !is_on_screen(self.number)
            && self.films.are_gone()
    }

    pub fn answer(self: &Rc<Self>, number: Number, answer: bale_app::player_flow::order::Answer) {
        self.happen(Event::Answered(number, answer));
    }
}

/// The one wait for whatever the flows wait for next.
#[derive(Default)]
struct Wake {
    timer: Option<Waiting>,
    at: Option<i64>,
}

impl Wake {
    fn until(&mut self, visit: u64, at: Option<i64>) -> windows_core::Result<()> {
        if at == self.at {
            return Ok(());
        }
        self.at = at;
        let Some(at) = at else {
            self.timer = None;
            return Ok(());
        };
        let mut timer = match self.timer.take() {
            Some(timer) => timer,
            None => Waiting::new(move || {
                super::with(visit, Visit::woke);
            })?,
        };
        let after = u64::try_from(at - now_ms()).unwrap_or_default().max(1);
        timer.start(0, Duration::from_millis(after))?;
        self.timer = Some(timer);
        Ok(())
    }
}

/// Ticks until it is dropped.
struct Clock(DispatcherQueueTimer);

impl Clock {
    fn start(visit: u64) -> windows_core::Result<Self> {
        let timer = DispatcherQueue::GetForCurrentThread()?.CreateTimer()?;
        timer.SetInterval(TICK.into())?;
        timer.Tick(&TypedEventHandler::new(move |_, _| {
            happen(visit, Event::Tick);
            Ok(())
        }))?;
        timer.Start()?;
        Ok(Self(timer))
    }
}

impl Drop for Clock {
    fn drop(&mut self) {
        if let Err(error) = self.0.Stop() {
            log::write(&format!("the player's clock doesn't stop: {error}"));
        }
    }
}

/// While this lives, what happens waits.
struct Busy<'a>(&'a Cell<bool>);

impl<'a> Busy<'a> {
    fn begin(is_busy: &'a Cell<bool>) -> Option<Self> {
        (!is_busy.replace(true)).then_some(Self(is_busy))
    }
}

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.set(false);
    }
}
