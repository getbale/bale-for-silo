//! The profile that is open: chosen, closed for a while, opened again or gone.

use std::sync::Arc;

use bale_core::app_session::{AppSession, SessionError, Shown};

use super::{Done, Sessions};
use crate::failure_text::failure_kind;
use crate::host::Viewer;
use crate::navigation::Event;
use crate::navigation::host::Answer;
use crate::text_fields::Text;

/// How a profile is shown from now on.
pub fn shown(profile: &Viewer) -> Shown {
    Shown {
        name: Some(profile.name.clone()),
        picture: profile.picture.clone(),
    }
}

fn which(what: &str, profile: Result<Option<String>, SessionError>) -> Done {
    match profile {
        Ok(profile) => Done::answer(Answer {
            is_done: true,
            profile,
            ..Answer::default()
        }),
        Err(error) => Done::default().failure(format!("{what} failed: {error}")),
    }
}

/// The launch policy of this Xbox: Who's watching, also offline; only an explicit Yes opens Home.
pub fn automatic(sessions: &Sessions) -> Done {
    let profile = sessions.app().and_then(|app| app.automatic_profile());
    which("The profile to start with", profile)
}

pub fn act_as(sessions: &Sessions, id: Option<String>) -> Done {
    let done = sessions.app().and_then(|app| app.use_profile(id));
    Done::of("Another profile", done)
}

pub fn open(sessions: &Sessions, profile: Viewer, proof: Option<Text>) -> Done {
    let open = |app: &Arc<AppSession>| {
        let proof = proof.as_ref().map(|proof| proof.0.clone());
        app.open_profile(&profile.id, proof, shown(&profile))
    };
    Done::of("Opening a profile", sessions.app().and_then(open))
}

/// AppRouter.swift switchProfile: temporarily closes the viewer.
pub fn close(sessions: &Sessions) -> Done {
    let closed = sessions.app().and_then(|app| app.close_profile());
    which("Closing the profile", closed)
}

/// Asks the server whether the closed profile may be opened again. Whatever it says, an answer comes.
pub fn check_closed(sessions: &Sessions) -> Done {
    let checked = |is_valid| Event::ClosedProfileChecked { is_valid };
    let Some(app) = sessions.app.clone() else {
        return Done::well().event(checked(false));
    };
    let Some(check) = app.check_closed_profile() else {
        return Done::well().event(checked(false));
    };
    Done::well().later(move || {
        let (is_valid, note) = match check.ask() {
            Ok(is_valid) => (is_valid, None),
            Err(error) => (false, Some(failure_kind(&error))),
        };
        if !is_valid {
            app.refuse_closed_profile(&check);
        }
        let done = Done::well().event(checked(is_valid));
        match note {
            Some(why) => done.failure(format!("Switch Profile return failed: {why}")),
            None => done,
        }
    })
}

pub fn forget_closed(sessions: &Sessions) -> Done {
    if let Some(app) = &sessions.app {
        app.forget_closed_profile();
    }
    Done::well()
}

pub fn reopen(sessions: &Sessions) -> Done {
    match sessions.app().and_then(|app| app.reopen_profile()) {
        Ok(is_open) => Done::is(is_open),
        Err(error) => Done::failed().failure(format!("Switch Profile return failed: {error}")),
    }
}

/// Apple b5c73e3a (ContentView.swift siloProfileSelectionRequired): the active profile was deleted, so nobody acts any more.
pub fn leave(sessions: &Sessions) -> Done {
    let left = sessions.app().and_then(|app| app.leave_profile());
    let mut done = Done::of("Leaving the profile", left);
    done.notes
        .insert(0, "Active profile deleted: Who's watching".to_owned());
    done
}
