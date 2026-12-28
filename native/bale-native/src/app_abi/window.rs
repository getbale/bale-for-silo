//! The one window that everything of Bale is in, but for the player. It has the way between the pages
//! ([`bale_app::navigation`]), and carries out what that says: `screens.rs` opens and closes the pages, `stage.rs` has their
//! places, `fades.rs` leads from one to the next, `focus.rs` and `keys.rs` say whose the focus and the keys are, and
//! `ground.rs` draws what is behind the pages. `coming_back.rs` is about leaving Bale, `connection.rs` about the connection to the server, and
//! `this_xbox.rs` about the console. `kept_settings.rs` is what pages keep on it, `colours.rs` the viewer's accent, and
//! `questions.rs` what the window asks the viewer. What it can't do itself it asks the host for ([`Ask`]).
//!
//! Everything here is on the UI thread. The host may call back while it is asked something: nothing of the window is borrowed
//! then, and what happens meanwhile waits until the step at hand is done.

mod abi;
mod colours;
pub mod coming_back;
pub mod connection;
mod fades;
mod focus;
mod ground;
mod kept_settings;
mod keys;
mod questions;
mod requests;
mod screens;
pub mod session;
mod stage;
mod this_xbox;

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;

use bale_app::host::SignInDevice;
use bale_app::navigation::{Event, Navigation, Step};
use bale_app::shell::root::Entry;
use bale_app::window::focus::Focus;
use bale_app::window::host::{Ask, Holder};
use bale_app::window::keys::Keys;
use bale_core::app_storage::StoreError;
use serde::de::DeserializeOwned;
use ui::log;
use ui::win::{UiThread, ms_since_process_start};
use windows::UI::Composition::Compositor;

use self::fades::Fades;
use self::ground::Gradient;
use self::session::Session;
use self::stage::{Size, Stage};
use super::run;
use crate::console;

pub use self::colours::{highlight, mark};
pub use self::focus::{layer_closes, layer_opens};
pub use self::questions::answered;
pub use self::requests::asked;
pub use self::this_xbox::tell_display;

/// Asks the host for something, as [`Ask`]'s JSON.
pub type Asks = extern "C" fn(json: *const u8, length: usize);

struct Window {
    asks: Asks,
    /// What the host says to the question it is being asked.
    answer: Option<String>,
    compositor: Compositor,
    /// The app's own files.
    assets: PathBuf,
    ui: UiThread,
    /// What a server gets to know of this Xbox.
    device: Option<SignInDevice>,
    /// Whom the host's player goes by.
    told: Option<session::Whose>,
    size: Size,
    /// The accent that the pages draw their focus with, as ARGB; before the first page comes, they have their own.
    highlight: Option<u32>,
    stage: Stage,
    gradient: Gradient,
    fades: Fades,
    focus: Focus,
    keys: Keys,
    /// Whose names a screen reader finds in the host's element.
    reads: Option<Holder>,
}

thread_local! {
    static WINDOW: RefCell<Option<Window>> = const { RefCell::new(None) };
    /// Beside the window, because its rules ask the host in the middle of a step.
    static WAY: RefCell<Navigation> = RefCell::default();
    static HAPPENED: RefCell<VecDeque<Event>> = RefCell::default();
    static IS_BUSY: Cell<bool> = const { Cell::new(false) };
}

/// Something of the window; None before there is one. Nothing that calls the host or a page belongs in `work`.
fn with<T>(work: impl FnOnce(&mut Window) -> T) -> Option<T> {
    WINDOW.with_borrow_mut(|window| window.as_mut().map(work))
}

/// A panic ends here: the window goes on with whatever is on screen.
fn guarded<T>(what: &str, work: impl FnOnce() -> T) -> Option<T> {
    let done = catch_unwind(AssertUnwindSafe(work));
    done.inspect_err(|_| log::write(&format!("the window: {what} panicked")))
        .ok()
}

/// Runs `work` later on this thread: after the input that waits already, if `is_idle`.
fn later(is_idle: bool, what: &'static str, work: impl FnOnce() + Send + 'static) {
    let Some(ui) = with(|window| window.ui.clone()) else {
        return;
    };
    let work = move || _ = guarded(what, work);
    if is_idle {
        ui.post_idle(work);
    } else {
        ui.post(work);
    }
}

pub fn ui() -> Option<UiThread> {
    with(|window| window.ui.clone())
}

fn now() -> u64 {
    ms_since_process_start() as u64
}

fn is_failure(what: &str, done: windows_core::Result<()>) -> bool {
    done.inspect_err(|error| log::write(&format!("the window: {what}: {error}")))
        .is_err()
}

/// What this Xbox keeps can't be read, or takes nothing more: what was to be done with it doesn't happen.
fn log_refused(StoreError(code): StoreError) {
    if let Some(console) = console::here() {
        console.log(&format!("what the window asks: 0x{code:08X}"));
    }
}

// ---- The host

/// Asks the host, and gives what it says.
fn ask(ask: &Ask) -> Option<String> {
    let asks = with(|window| {
        window.answer = None;
        window.asks
    })?;
    let json = serde_json::to_vec(ask).ok()?;
    asks(json.as_ptr(), json.len());
    with(|window| window.answer.take()).flatten()
}

/// The same, for a question that has an answer.
fn answer<T: DeserializeOwned>(question: &Ask) -> Option<T> {
    let said = ask(question)?;
    let read = serde_json::from_str(&said);
    read.inspect_err(|error| {
        // Without what it says: there are names in it.
        let place = (error.line(), error.column());
        log::write(&format!("the host's answer can't be read at {place:?}"));
    })
    .ok()
}

// ---- The way between the pages

/// Something happened. It has its effect now, or right after the step that is being carried out.
pub fn happen(event: Event) {
    HAPPENED.with_borrow_mut(|happened| happened.push_back(event));
    carry_on();
}

fn carry_on() {
    let Some(_busy) = Busy::begin() else {
        return;
    };
    while let Some(event) = HAPPENED.with_borrow_mut(VecDeque::pop_front) {
        let step = || WAY.with_borrow_mut(|way| way.step(event, &mut Session));
        all(guarded("a step", step).unwrap_or_default());
    }
}

/// Back, wherever it comes from. False: nothing had a use for it.
fn back() -> bool {
    let is_taken = {
        let Some(_busy) = Busy::begin() else {
            return true;
        };
        let step = || WAY.with_borrow_mut(|way| way.back(&mut Session));
        let (is_taken, steps) = guarded("back", step).unwrap_or((true, Vec::new()));
        all(steps);
        is_taken
    };
    carry_on();
    is_taken
}

/// While this lives, what happens waits.
struct Busy;

impl Busy {
    fn begin() -> Option<Self> {
        (!IS_BUSY.replace(true)).then_some(Self)
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        IS_BUSY.set(false);
    }
}

fn all(steps: Vec<Step>) {
    for step in steps {
        guarded("what follows", || carry_out(step));
    }
}

fn carry_out(step: Step) {
    match step {
        Step::Show {
            screen,
            is_back,
            is_at_once,
        } => screens::show(screen, is_back, is_at_once),
        Step::ShowUnderBar { page } => screens::show_under_bar(page),
        Step::Enter { page, entry } => focus::enter(page, entry),
        Step::Tell { page, told } => super::tell(page, told),
        Step::Call(call) => _ = session::does(call),
        Step::End(pages) => pages.into_iter().for_each(run::free),
    }
}

/// Reads the way. None while a step is being worked out.
pub fn way<T>(read: impl FnOnce(&Navigation) -> T) -> Option<T> {
    WAY.with(|way| Some(read(&*way.try_borrow().ok()?)))
}

/// The viewer comes to a page, or tries it again.
fn enter_again(page: u64) {
    focus::enter(page, Entry::Down);
}
