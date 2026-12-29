//! The connection to the server as the window has it: [`ConnectionSpeed`] says when it is read and tested, each time on a thread
//! of its own. The player goes by what is known here, and Settings shows it.
//!
//! What Windows knows of the network is never asked on the UI thread: it takes about 10 ms each time.

use std::sync::{Arc, OnceLock};

use bale_app::host::{Connection, Request, Told};
use bale_app::in_session::player_settings::ReadForPlayer;
use bale_app::navigation::target::Target;
use bale_core::app_storage;
#[cfg(feature = "debug-probes")]
use bale_core::connection_speed::now;
use bale_core::connection_speed::{App, ConnectionSpeed, Known, Network, Whose, Why, failure};
use ui::log;
use ui::win::UiThread;

use super::{coming_back, guarded, run, session, way, with};
use crate::app_log;
use crate::console;
use crate::pages::{calls, tell};

static SPEED: OnceLock<(ConnectionSpeed, UiThread)> = OnceLock::new();

struct Around(UiThread);

impl App for Around {
    fn is_away(&self) -> bool {
        coming_back::is_away()
    }

    fn changed(&self) {
        self.0.post(|| _ = guarded("the connection", pass_on));
    }

    fn log(&self, line: &str) {
        log::write(line);
    }

    fn failed(&self, line: &str) {
        app_log::failure(line);
    }
}

pub fn begin(ui: UiThread) {
    SPEED.get_or_init(|| (ConnectionSpeed::new(Box::new(Around(ui.clone()))), ui));
}

/// On any thread. None: there is no window yet.
fn speed() -> Option<&'static ConnectionSpeed> {
    SPEED.get().map(|(speed, _)| speed)
}

// ---- What happens

pub fn end_test() {
    if let Some(speed) = speed() {
        speed.end_test();
    }
}

/// A film loads, or it is over. On any thread.
pub fn film(is_there: bool) {
    match speed() {
        Some(speed) if is_there => speed.film_starts(),
        Some(speed) => speed.film_ends(),
        None => {}
    }
}

/// From the first shell on, Bale hears of every other network.
pub fn follow_network() {
    let follow = || {
        if let Some(console) = console::here() {
            console.follow_network(network_changed);
        }
    };
    if let Err(error) = calls::on_a_thread(follow) {
        app_log::failed("the network isn't followed", &error);
    }
}

/// The system says that the network is another one. On any thread.
fn network_changed() {
    if let Some((_, ui)) = SPEED.get() {
        ui.post(|| _ = guarded("the network", || check(Why::Network)));
    }
}

/// Reads the connection for the profile that is open, and tests it if that is due.
pub fn check(why: Why) {
    let has_profile = session::viewer().is_some_and(|viewer| viewer.profile.is_some());
    let Some(session) = session::open().filter(|_| has_profile) else {
        return;
    };
    // A start says whether the server's learned limit counts, and waits for neither.
    let settings = ReadForPlayer::new(Arc::clone(&session));
    beside("the player's settings", move |_, _| {
        if let Err(error) = settings.read(app_storage::here()) {
            let kind = failure(&error);
            app_log::failure(&format!("connection speed: settings read failed ({kind})"));
        }
    });
    beside("a check", move |speed, network| {
        speed.check(&session, network, why);
    });
}

/// Runs `work` on a thread of its own, with what the system says of the network now.
fn beside(what: &str, work: impl FnOnce(&ConnectionSpeed, Network) + Send + 'static) {
    let Some(speed) = speed() else {
        return;
    };
    if let Err(error) = calls::on_a_thread(move || work(speed, network())) {
        app_log::failed(&format!("connection speed: no thread for {what}"), &error);
    }
}

/// A network that the system says nothing of isn't metered.
fn network() -> Network {
    let console = console::here();
    console.map(console::Console::network).unwrap_or_default()
}

// ---- Who hears of it

/// What is known, if it is about whoever is here.
pub fn known_here() -> Option<Known> {
    let session = session::open()?;
    let known = speed()?.known();
    (known.whose == Whose::of(&session)).then_some(known)
}

/// Something is new: Settings shows it.
fn pass_on() {
    let Some(known) = known_here() else {
        return;
    };
    let page = with(|window| window.stage.page().map(|page| page.app)).flatten();
    let is_settings = |page: &u64| {
        way(|way| matches!(way.target(*page), Some(Target::Settings))).unwrap_or_default()
    };
    if let Some(page) = page.filter(is_settings) {
        tell(page, Told::Connection(Box::new(shown_of(&known))));
    }
}

/// What Settings begins with.
pub fn shown() -> Connection {
    known_here().as_ref().map(shown_of).unwrap_or_default()
}

fn shown_of(known: &Known) -> Connection {
    let state = known.state.as_ref();
    let learned_at = state.and_then(|state| state.limit_learned_at());
    let day = learned_at.and_then(|time| console::here()?.month_and_day(time));
    Connection {
        state: state.map(|state| state.shown(day)),
        offered: known.schedule.is_some(),
        metered: known.is_metered,
        is_testing: known.is_testing,
    }
}

// ---- What Settings asks for

/// Does what a page wants of the connection. False: it wants something else.
pub fn does(page: u64, is_current: bool, request: &Request) -> bool {
    let is_about_it = matches!(
        request,
        Request::ReadConnection | Request::TestSpeed | Request::ResetLearnedLimit
    );
    let session = run::session_of(page).filter(|_| is_about_it && is_current);
    let Some(session) = session else {
        return is_about_it;
    };
    match request {
        Request::ReadConnection => beside("a read", move |speed, network| {
            speed.read(&session, network);
        }),
        Request::TestSpeed => beside("a test", move |speed, network| {
            let whose = Whose::of(&session);
            let notice = speed.test_for_settings(&session, network);
            // The page on screen: the viewer may have left Settings and come again while the test ran.
            let on_screen = || with(|window| window.stage.page().map(|page| page.app)).flatten();
            tell_viewer(whose, on_screen, Told::SpeedTested { notice });
        }),
        _ => beside("a reset", move |speed, _| {
            let whose = Whose::of(&session);
            let is_done = speed.reset_limit(&session);
            tell_viewer(
                whose,
                move || Some(page),
                Told::LearnedLimitReset { is_done },
            );
        }),
    }
    true
}

/// Tells a page something on the UI thread, if the viewer is still the one who asked for it.
fn tell_viewer(
    whose: Option<Whose>,
    page: impl FnOnce() -> Option<u64> + Send + 'static,
    told: Told,
) {
    let Some((_, ui)) = SPEED.get() else {
        return;
    };
    let tells = move || {
        let is_here = whose.is_some() && whose == session::open().as_deref().and_then(Whose::of);
        if let Some(page) = page().filter(|_| is_here) {
            tell(page, told);
        }
    };
    ui.post(move || _ = guarded("the connection", tells));
}

// ---- The debug server

/// What is known of the connection, line by line. Asks nothing. UI thread.
#[cfg(feature = "debug-probes")]
pub fn describe() -> String {
    if session::open().is_none() {
        return "no server\n".to_owned();
    }
    known_here().unwrap_or_default().lines(now())
}

/// Has the connection read. From any thread.
#[cfg(feature = "debug-probes")]
pub fn check_for_debugging() {
    if let Some((_, ui)) = SPEED.get() {
        ui.post(|| _ = guarded("the connection", || check(Why::Debug)));
    }
}

/// Tests its speed exactly and waits for the end. Not on the UI thread. False: there was no test.
#[cfg(feature = "debug-probes")]
pub fn test_for_debugging() -> bool {
    let Some((speed, ui)) = SPEED.get() else {
        return false;
    };
    let (found, finds) = std::sync::mpsc::channel();
    ui.post(move || {
        if let Some(Some(session)) = guarded("the connection", session::open) {
            _ = found.send(session);
        }
    });
    finds
        .recv()
        .is_ok_and(|session| speed.test_for_debugging(&session, network()))
}
