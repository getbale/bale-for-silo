//! Who does what the window asks for ([`Ask`]): the app in C#, which gets it as JSON, or the program in Rust.
//!
//! Nothing of the window is borrowed while the host is asked: it may call back.

use std::rc::Rc;

use bale_app::navigation::host::Answer;
use bale_app::window::host::Ask;
use ui::log;

use super::{reads, with};

/// Gets [`Ask`]'s JSON.
pub type Asks = extern "C" fn(json: *const u8, length: usize);

/// The program's side.
pub trait WindowHost {
    /// Does it at once. Only [`Ask::Call`] and [`Ask::PlayerBack`] have an answer.
    fn does(&self, ask: &Ask<'_>) -> Option<Answer>;
}

#[derive(Clone)]
pub enum Host {
    /// It says its answer with `bale_app_window_answer`, before it returns.
    App(Asks),
    Program(Rc<dyn WindowHost>),
}

/// Asks the host, and gives what it says.
pub fn ask(ask: &Ask) -> Option<Answer> {
    let host = with(|window| {
        window.answer = None;
        window.host.clone()
    })?;
    reads::window_asks(ask);
    match host {
        Host::App(asks) => ask_app(asks, ask),
        Host::Program(program) => program.does(ask),
    }
}

fn ask_app(asks: Asks, ask: &Ask) -> Option<Answer> {
    let json = serde_json::to_vec(ask).ok()?;
    asks(json.as_ptr(), json.len());
    let said = with(|window| window.answer.take()).flatten()?;
    let read = serde_json::from_str(&said);
    read.inspect_err(|error| {
        // Without what it says: there are names in it.
        let place = (error.line(), error.column());
        log::write(&format!("the host's answer can't be read at {place:?}"));
    })
    .ok()
}
