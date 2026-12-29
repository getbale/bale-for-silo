//! What Home needs, asked for before Home is there: the shell comes first, and reads the libraries before it opens Home. Home
//! then takes the answer, or waits for it (bale_core::early_answer).

use std::sync::Arc;
use std::thread;

use bale_core::api::ApiError;
use bale_core::api_session::ApiSession;
use bale_core::app_storage::server;
use bale_core::artwork_settings::read_contract_early;
use bale_core::landing_calls::{open_connections, read_badges_early, read_home_early};
use bale_core::page_calls::Widths;
use bale_core::saved_servers::to_base_url;

use super::{Done, Sessions};
use crate::failure_text::failure_kind;
use crate::navigation::target::Target;

/// Nobody is chosen yet. Of what Home asks first, the server answers only this without a profile: the number of cards that a
/// row may have (`home/capabilities`) is refused then. Then the connections are opened that the choice will need, after the
/// list of profiles has had the line.
pub fn prepare_home(sessions: &Sessions) -> Done {
    let Some(session) = sessions.app.as_ref().and_then(|app| app.client()) else {
        return Done::well();
    };
    let contract = read_contract_early(session.clone());
    Done::well().later(move || {
        let done = contract.map_or_else(Done::well, |read| said("what the settings are", read()));
        open_connections(&session);
        done
    })
}

/// The profile that is open is one that the viewer chose, or that opens by itself.
pub fn read_home(sessions: &Sessions) -> Done {
    let Some(app) = &sessions.app else {
        return Done::well();
    };
    let Some(session) = app.client() else {
        return Done::well();
    };
    let (stores, server) = (app.stores(), to_base_url(&session.server));
    // What this Xbox can't read or keep is asked for once more, and nothing else.
    let kept = server::row_limit(stores, &server).ok().flatten();
    session.memory.item_limit.expect(kept);
    let badges = read_badges_early(session.clone());
    let read = read_home_early(session.clone(), Widths::TV).map(|read| {
        move || {
            // What becomes of the badges is the shell's to say: it asks for them too, and waits for these. Without a thread
            // it reads them itself.
            let end = thread::scope(|scope| {
                let badges = move || badges.map(|read| read());
                _ = thread::Builder::new().spawn_scoped(scope, badges);
                read()
            });
            if let Some(said) = session
                .memory
                .item_limit
                .said()
                .filter(|said| kept != Some(*said))
            {
                _ = server::keep_row_limit(stores, &server, said);
            }
            end
        }
    });
    later("Home's rows", read)
}

fn later(
    what: &'static str,
    read: Option<impl FnOnce() -> Result<(), ApiError> + Send + 'static>,
) -> Done {
    let Some(read) = read else {
        return Done::well();
    };
    Done::well().later(move || said(what, read()))
}

fn said(what: &str, end: Result<(), ApiError>) -> Done {
    match &end {
        Ok(()) => Done::well().note(format!("Early, {what}: read")),
        Err(ApiError::Stopped) => Done::well(),
        Err(error) => Done::well().failure(format!("Early, {what}: {}", failure_kind(error))),
    }
}

/// A page is made. Before Home is there, the viewer can open one from the avatar's menu and change there what Home shows: then
/// Home asks for itself.
pub fn page_comes(target: &Target, session: &Arc<ApiSession>) {
    if !matches!(target, Target::Shell | Target::Home) {
        session.memory.early_home.forget();
    }
}
