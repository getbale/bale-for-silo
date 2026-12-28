//! The debug server (`bale_app::debug_server`): what of it needs Windows. One thread listens, and each request has one of its own,
//! so that a command that takes long keeps no other from its answer. For a console on a trusted network: it has no sign-in.

mod abilities;
mod going;
pub mod graphics;
pub mod host;
mod injector;
mod listener;
pub mod machine;
pub mod media;
pub mod memory;
pub mod notes;
mod packet_library;
mod playing;
pub mod screen;
mod sound;
pub mod stage;
pub mod threads;
mod ui_thread;

use std::sync::Arc;
use std::thread;
use std::time::Duration;

use bale_app::debug_server::Around;
use bale_app::debug_server::answer::Answer;
use bale_app::debug_server::history::{History, player_step};
use bale_app::debug_server::keys::Input;
use bale_app::debug_server::media::Media;
use bale_app::debug_server::network_limits::NetworkLimits;
use bale_app::debug_server::player_switches::PlayerSwitches;
use bale_app::debug_server::request::Request;
use bale_app::debug_server::screen::Screen;
use bale_app::player_flow::debug::Hang;
use bale_app::player_host::debug::Settings;
use ui::win::{UiThread, ms_since_process_start};

use self::host::Host;
use crate::abi::app_abi::calls::fault;
use crate::abi::app_abi::window::connection;
use crate::app_log;
use crate::film::ffmpeg_log;

/// What `navlog` tells.
static HISTORY: History = History::new();
static NETWORK_LIMITS: NetworkLimits = NetworkLimits::new();
static SWITCHES: PlayerSwitches = PlayerSwitches::new();

/// An entry for `navlog`: ids and names only. From any thread.
pub fn note(kind: &str, detail: &str) {
    HISTORY.add(app_log::utc_now(), kind, detail);
}

/// What is set here for an attempt that begins.
pub fn settings() -> Settings {
    let mut settings = Settings {
        ignores_limits: NETWORK_LIMITS.are_ignored(),
        ..Settings::default()
    };
    SWITCHES.put_into(&mut settings, || packet_library::packets().clone());
    media::put_into(&mut settings);
    settings
}

/// How the next film hangs, once.
pub fn take_hang() -> Option<Hang> {
    SWITCHES.take_hang()
}

/// Whether the next seek never lands, once.
pub fn take_seek_hang() -> bool {
    SWITCHES.take_seek_hang()
}

/// What the log is told of the player belongs in the history too.
pub fn heard(line: &str) {
    if let Some(step) = player_step(line) {
        note("player", step);
    }
}

/// What a request finds in this program.
struct Server {
    host: Option<Host>,
    /// The window's.
    ui: UiThread,
}

/// The host answers what isn't Rust's yet; a program without one has none of that. On the window's thread.
pub fn start(host: Option<Host>) -> windows_core::Result<()> {
    let ui = UiThread::current()?;
    // From here on, so that rav1g's lines are there even when it is made ready before any film.
    ffmpeg_log::begin();
    machine::watch_events();
    ui.post(injector::set_up);
    listener::start(Arc::new(Server { host, ui }));
    Ok(())
}

impl Around for Server {
    fn log(&self, line: &str) {
        app_log::info(line);
    }

    fn log_since(&self, since: i64) -> (Vec<String>, i64) {
        app_log::log().since(since)
    }

    fn history(&self) -> &History {
        &HISTORY
    }

    fn note(&self, kind: &str, detail: &str) {
        note(kind, detail);
    }

    fn screen(&self, with_rows: bool) -> Result<Screen, Answer> {
        ui_thread::ask(&self.ui, move || screen::look(with_rows))
    }

    fn press(&self, input: Input) -> Result<bool, Answer> {
        ui_thread::ask(&self.ui, move || injector::press(&input))?
            .map_err(|error| Answer::failed(error.code().0))
    }

    fn artwork_loads(&self, clears: bool) -> Result<String, Answer> {
        ui_thread::ask(&self.ui, move || notes::artwork_loads(clears))
    }

    fn network_limits(&self) -> &NetworkLimits {
        &NETWORK_LIMITS
    }

    fn switches(&self) -> &PlayerSwitches {
        &SWITCHES
    }

    fn media(&self) -> &dyn Media {
        self
    }

    fn packet_library(&self) -> String {
        let library = packet_library::packets();
        format!("{} {}", packet_library::FILE, library.detail)
    }

    fn connection(&self) -> Result<String, Answer> {
        ui_thread::ask(&self.ui, connection::describe)
    }

    fn check_connection(&self) {
        connection::check_for_debugging();
    }

    fn test_connection(&self) -> bool {
        connection::test_for_debugging()
    }

    fn fail_next_call(&self, name: &str, is_empty: bool) {
        fault::arm(name.to_owned(), is_empty);
    }

    fn now_ms(&self) -> u64 {
        ms_since_process_start() as u64
    }

    fn sleep(&self, ms: u64) {
        thread::sleep(Duration::from_millis(ms));
    }

    fn ask_host(&self, request: &Request) -> Option<Answer> {
        self.host.map(|host| host.ask(request))
    }
}
