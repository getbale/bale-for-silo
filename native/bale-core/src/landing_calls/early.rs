//! Home's rows and the badges of its cards, asked for as soon as a profile is open: the shell comes first, and Home only once
//! the libraries are known.

use std::sync::Arc;

use super::read_home;
use crate::api::{ApiError, Stop};
use crate::api_session::ApiSession;
use crate::page_calls::Widths;
use crate::sign_in::{ActingAs, Asking, Renewal};

/// From now on Home's next read takes the answer to this one, or waits for it. A failure that it waited for is its own; one
/// from before it came is asked again. It is made by calling the result, on a thread, and for this profile only: whoever acts
/// after it asks again (`Memory::forget_viewer`). None: nobody acts.
pub fn read_home_early(
    session: Arc<ApiSession>,
    widths: Widths,
) -> Option<impl FnOnce() -> Result<(), ApiError> + Send + 'static> {
    let sign_in = session.sign_in()?.clone();
    let known = sign_in.known();
    known.profile?;
    let acting = ActingAs::Viewer(known.viewer);
    let question = session.memory.early_home.begin();
    Some(move || {
        let memory = &session.memory;
        let asking = Asking {
            server: &session.server,
            acting: &acting,
            stop: question.stop(),
            renewal: Renewal::Once,
        };
        let (contract, limit) = (&memory.settings_contract, &memory.item_limit);
        let read = sign_in.ask(asking, |api| read_home(api, contract, limit, &widths));
        let mut answer = read.map_err(|why| why.for_page());
        // Another viewer isn't a failure that anybody should hear of.
        if question.stop().is_stopped() {
            answer = Err(ApiError::Stopped);
        }
        let end = answer.as_ref().map(|_| ()).map_err(Clone::clone);
        question.answer(answer);
        end
    })
}

/// The badges, which the shell asks for as well: it waits for these (look.rs). Made and called as [`read_home_early`].
pub fn read_badges_early(
    session: Arc<ApiSession>,
) -> Option<impl FnOnce() -> Result<(), ApiError> + Send + 'static> {
    let sign_in = session.sign_in()?.clone();
    let known = sign_in.known();
    known.profile?;
    let acting = ActingAs::Viewer(known.viewer);
    Some(move || {
        let asking = Asking {
            server: &session.server,
            acting: &acting,
            stop: &Stop::default(),
            renewal: Renewal::Once,
        };
        let read = sign_in.ask(asking, |api| session.memory.look.read_badges(api, true));
        read.map_err(|why| why.for_page())
    })
}

#[cfg(test)]
mod tests;
