//! Who does what the window asks for ([`Ask`]): the program. Nothing of the window is borrowed while it is asked: it may call
//! back.

use std::rc::Rc;

use bale_app::navigation::host::Answer;
use bale_app::window::host::Ask;

use super::{reads, with};

pub trait WindowHost {
    /// Does it at once. Only [`Ask::Call`] has an answer.
    fn does(&self, ask: &Ask<'_>) -> Option<Answer>;
}

/// Asks the host, and gives what it says.
pub fn ask(ask: &Ask) -> Option<Answer> {
    let host = with(|window| Rc::clone(&window.host))?;
    reads::window_asks(ask);
    host.does(ask)
}
