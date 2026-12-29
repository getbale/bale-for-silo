//! The error's text and Retry in the place of the film.

use super::closing::StopAttempt;
use super::errors::Trouble;
use super::order::Order;
use super::pipeline::{Flow, Input, Next, Until, Wait, Who};
use super::world::ControlsNews;
use super::{PlayerFlow, Shows, Turn};

/// How often the controls are asked whether their sign of a wait is gone.
const LOOKS_EVERY: i64 = 50;

pub struct ShowError {
    message: String,
    /// It was the connection: the film may go on by itself.
    is_connection: bool,
    step: ErrorStep,
}

enum ErrorStep {
    Begin,
    HasRoom,
    Stopped,
    Looks,
}

impl ShowError {
    pub fn of(message: impl Into<String>) -> Box<dyn Flow> {
        Self::because(message, false)
    }

    /// The server was asked, and this came of it.
    pub fn after(message: impl Into<String>, trouble: &Trouble) -> Box<dyn Flow> {
        // Only an answer that never came: one that nobody waits for any more has no error.
        Self::because(message, trouble.can_pass || trouble.is_cancelled)
    }

    pub fn because(message: impl Into<String>, is_connection: bool) -> Box<dyn Flow> {
        Box::new(Self {
            message: message.into(),
            is_connection,
            step: ErrorStep::Begin,
        })
    }

    /// The sign of a wait stays for its shortest time before the error takes its place.
    fn show_once_free(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>) -> Next {
        if !flows.is_here() || flows.is_spared_error(turn) {
            return Next::DONE;
        }
        if flows.has_controls && turn.world.shows_wait() {
            self.step = ErrorStep::Looks;
            return Next::Wait(Wait::pause(turn, LOOKS_EVERY));
        }
        flows.has_error = true;
        turn.world.order(Order::ShowError(self.message.clone()));
        Next::DONE
    }
}

impl Flow for ShowError {
    fn who(&self) -> Who {
        Who::Stopping
    }

    fn go(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, _input: Input) -> Next {
        match self.step {
            // A start can fail while the page still fades in.
            ErrorStep::Begin => {
                flows.note_error(turn, self.is_connection);
                self.step = ErrorStep::HasRoom;
                Next::Wait(Wait::new(Until::Room))
            }
            ErrorStep::HasRoom => {
                flows.shows = Shows::Error;
                flows.error_text.clone_from(&self.message);
                flows.set_loading(turn, false);
                self.step = ErrorStep::Stopped;
                Next::Call(Box::new(StopAttempt::default()))
            }
            ErrorStep::Stopped => {
                flows.set_display_active(turn, false);
                self.show_once_free(flows, turn)
            }
            ErrorStep::Looks => {
                flows.tell(turn, ControlsNews::WaitChanged);
                self.show_once_free(flows, turn)
            }
        }
    }
}
