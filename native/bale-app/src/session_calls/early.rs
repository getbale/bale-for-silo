//! What Home needs, asked for before Home is there: the shell comes first, and reads the libraries before it opens Home. Home
//! then takes the answer, or waits for it (bale_core::early_answer).

use std::sync::Arc;

use bale_core::abi_api::ApiSession;
use bale_core::api::ApiError;
use bale_core::artwork_settings::read_contract_early;
use bale_core::landing_calls::read_home_early;
use bale_core::page_calls::Widths;

use super::{Done, Sessions};
use crate::failure_text::failure_kind;
use crate::navigation::target::Target;

/// Nobody is chosen yet. Of what Home asks first, the server answers only this without a profile: the number of cards that a
/// row may have (`home/capabilities`) is refused then.
pub fn prepare_home(sessions: &Sessions) -> Done {
    let session = sessions.app.as_ref().and_then(|app| app.client());
    later(
        "what the settings are",
        session.and_then(read_contract_early),
    )
}

/// The profile that is open is one that the viewer chose, or that opens by itself.
pub fn read_home(sessions: &Sessions) -> Done {
    let session = sessions.app.as_ref().and_then(|app| app.client());
    let read = session.and_then(|session| read_home_early(session, Widths::TV));
    later("Home's rows", read)
}

fn later(
    what: &'static str,
    read: Option<impl FnOnce() -> Result<(), ApiError> + Send + 'static>,
) -> Done {
    let Some(read) = read else {
        return Done::well();
    };
    Done::well().later(move || {
        let end = match read() {
            Ok(()) => "read",
            Err(ApiError::Stopped) => return Done::well(),
            Err(error) => &failure_kind(&error),
        };
        Done::well().note(format!("Early, {what}: {end}"))
    })
}

/// A page is made. Before Home is there, the viewer can open one from the avatar's menu and change there what Home shows: then
/// Home asks for itself.
pub fn page_comes(target: &Target, session: &Arc<ApiSession>) {
    if !matches!(target, Target::Shell | Target::Home) {
        session.memory.early_home.forget();
    }
}
