//! Leaving Bale and coming back as the window does it: [`bale_app::coming_back`] says what is due, and the pages, the way
//! between them and the session are here. The player, the memory that .NET frees and the system's own waiting are the host's.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use bale_app::coming_back::{ComingBack, Event, Step};
use bale_app::host::Told;
use bale_app::navigation::Event as Happened;
use bale_app::overlays::host::Ask as LayerAsk;
use bale_app::window::host::Ask;
use bale_core::app_session;
use bale_core::connection_speed::Why;
use bale_core::film_reader::known_servers;
use ui::log;

use super::{ask, connection, fades, ground, guarded, happen, with};
use crate::abi::app_abi::{calls, overlays, tell};
use crate::abi::{bale_ui_resume, bale_ui_suspend};
use crate::console;

thread_local! {
    /// Beside the window: the system speaks before there is one, too.
    static COMING_BACK: RefCell<ComingBack> = RefCell::default();
}

/// [`ComingBack::is_away`] for every thread.
static IS_AWAY: AtomicBool = AtomicBool::new(false);

pub fn is_away() -> bool {
    IS_AWAY.load(Ordering::Relaxed)
}

/// The system said something, or a step is done. False: there is no window yet, and nobody to do more than remember it.
pub fn hear(event: Event) -> bool {
    let steps = COMING_BACK.with_borrow_mut(|coming_back| {
        let steps = coming_back.step(event, Instant::now());
        IS_AWAY.store(coming_back.is_away(), Ordering::Relaxed);
        steps
    });
    let has_window = with(|_| ()).is_some();
    for step in steps {
        // The host may say more in the middle of a step: nothing is borrowed here.
        if has_window || matches!(step, Step::SearchForServer { .. }) {
            guarded("leaving or coming back", || carry_out(step));
        }
    }
    has_window
}

fn carry_out(step: Step) {
    match step {
        Step::Power { is_on } => power(is_on),
        Step::NobodyLooks => happen(Happened::LeftForeground),
        Step::SearchForServer { is_on } => app_session::set_on_screen(is_on),
        Step::PagesRest => rest(),
        Step::PagesWake => wake(),
        Step::SaveFilmServers { leave } => save_film_servers(leave),
        Step::EndSpeedTest => connection::end_test(),
        Step::ClosePlayer { leave } => _ = ask(&Ask::ClosePlayer { leave }),
        Step::Collect { leave, wait } => {
            let wait_ms = u64::try_from(wait.as_millis()).unwrap_or(u64::MAX);
            ask(&Ask::Collect { leave, wait_ms });
        }
        Step::ReleaseIdle { why } => _ = ask(&Ask::ReleaseIdle { why }),
        Step::Left { leave } => _ = ask(&Ask::Left { leave }),
        Step::ReadConnection => connection::check(Why::Foreground),
        Step::ReadAudioOutput => {
            if let Some(console) = console::here() {
                console.read_sound_output();
            }
        }
        Step::PlayerGoesBack => _ = ask(&Ask::PlayerGoesBack),
    }
}

fn power(is_on: bool) {
    for handle in with(|window| window.stage.handles()).unwrap_or_default() {
        if is_on {
            bale_ui_resume(handle);
        } else {
            bale_ui_suspend(handle);
        }
    }
    overlays::guarded(|| overlays::ask(LayerAsk::Power { is_on }));
}

/// The way between the pages hears it again: a fade that ends now may have closed a profile after [`Step::NobodyLooks`].
fn rest() {
    fades::cut_short();
    happen(Happened::LeftForeground);
    with(|window| window.gradient.is_away = true);
    ground::show();
}

fn wake() {
    with(|window| window.gradient.is_away = false);
    ground::show();
    let shell = with(|window| window.stage.shell().map(|shell| shell.app)).flatten();
    if let Some(shell) = shell {
        tell(shell, Told::Foreground);
    }
}

/// Beside the window: it writes a file.
fn save_film_servers(leave: u64) {
    let saved = Event::FilmServersSaved { leave };
    let Some(ui) = with(|window| window.ui.clone()) else {
        return;
    };
    let save = move || {
        known_servers::save();
        ui.post(move || _ = guarded("the films' servers", || hear(saved)));
    };
    if let Err(error) = calls::on_a_thread(save) {
        log::write(&format!("leaving: no thread: {error}"));
        known_servers::save();
        hear(saved);
    }
}
