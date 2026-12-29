//! The servers and accounts on this Xbox: which is open, which goes, and which comes.
//!
//! Whoever leaves is gone here before their server hears of it (bale_core::app_session), and only that waits: what the viewer
//! sees next doesn't, but for the account they signed out of.

use std::sync::Arc;

use bale_core::app_session::saved_list::{ListError, SavedList, open_account};
use bale_core::app_session::{AppSession, Left, SessionError};
use bale_core::saved_servers::to_base_url;

use super::{Done, Sessions, not_selected};
use crate::host::{NewServer, ReadyServer, Told};
use crate::in_session::household;
use crate::navigation::Event;
use crate::navigation::host::Answer;

const GONE: SessionError = SessionError::List(ListError::Refused("The account is gone."));

fn list(sessions: &Sessions, is_sample: bool) -> Result<&SavedList, SessionError> {
    let list = sessions.list(is_sample);
    list.ok_or(SessionError::List(ListError::Unreadable))
}

pub fn is_open(list: Option<&SavedList>, account: &str) -> bool {
    list.is_some_and(|list| open_account(&list.state()).is_some_and(|open| open.id == account))
}

/// Makes this account the open one of its server, or none of them, so that somebody new signs in.
pub fn switch(
    sessions: &Sessions,
    server: Option<String>,
    account: Option<String>,
    is_sample: bool,
) -> Done {
    let adds = account.is_none();
    let switch = || {
        let list = list(sessions, is_sample)?;
        let server = server.or_else(|| {
            let state = list.state();
            let mut accounts = state.accounts.iter();
            let saved = accounts.find(|saved| Some(&saved.id) == account.as_ref())?;
            Some(saved.server_id.clone())
        });
        let server = server.ok_or(GONE)?;
        if is_sample {
            list.activate_account(&server, account)?;
        } else {
            sessions.app()?.switch_account(&server, account)?;
        }
        Ok(())
    };
    match switch() {
        Ok(()) if is_sample => Done::well(),
        Ok(()) => Done::well().note(format!("Account switched; add={adds}")),
        Err(error) => Done::failed().failure(change_failed("Account change", error)),
    }
}

fn change_failed(what: &str, error: SessionError) -> String {
    format!("{what} failed: {error}")
}

/// Signs out of the open account: its server stays unless it is removed with it (TvSignOutDialog.kt). The next page comes when
/// the server has heard of it, or can't be reached; what can't be saved leaves the login as it is.
pub fn sign_out(sessions: &Sessions, removes_server: bool) -> Done {
    match left_open(sessions, removes_server) {
        Ok(leaving) => leaving.then(Event::SignedOut),
        Err(error) => {
            let note = change_failed("Sign out", error);
            Done::well().note(note).event(Event::SignedOut)
        }
    }
}

/// Somebody signed out here, which their server doesn't know yet.
struct Leaving {
    note: String,
    app: Arc<AppSession>,
    left: Left,
}

impl Leaving {
    /// `over` waits for the server to hear of whoever signed out, not of the others that a removed server takes along.
    fn then(self, over: Event) -> Done {
        let Self {
            note,
            app,
            mut left,
        } = self;
        let others = left.split_off_others();
        Done::well().note(note).later(move || {
            let done = told(&app, left).event(over);
            match others {
                Some(others) => done.later(move || told(&app, others)),
                None => done,
            }
        })
    }
}

/// Tells the servers, and logs how many didn't hear it.
fn told(app: &AppSession, left: Left) -> Done {
    Done {
        failures: not_heard(app.tell_servers(left)).into_iter().collect(),
        ..Done::default()
    }
}

fn left_open(sessions: &Sessions, removes_server: bool) -> Result<Leaving, SessionError> {
    let app = sessions.app()?.clone();
    let left = app.sign_out(removes_server)?;
    let note = format!(
        "Sign out committed removeServer={removes_server} accounts={}",
        left.accounts
    );
    Ok(Leaving { note, app, left })
}

/// Settings › Accounts Sign Out of any account. One that isn't open leaves this Xbox like the open one.
pub fn sign_out_of(
    sessions: &Sessions,
    account: String,
    removes_server: bool,
    is_sample: bool,
) -> Done {
    let was_open = !is_sample && is_open(sessions.list(false), &account);
    let over = move |is_done| Event::AccountSignedOut { is_done, was_open };
    let sign_out = || -> Result<Option<Leaving>, SessionError> {
        if is_sample {
            list(sessions, true)?.remove_account(&account, removes_server)?;
            return Ok(None);
        }
        if was_open {
            return left_open(sessions, removes_server).map(Some);
        }
        let app = sessions.app()?.clone();
        let left = app.sign_out_account(&account, removes_server)?;
        let note = format!("Account signed out open=false removeServer={removes_server}");
        Ok(Some(Leaving { note, app, left }))
    };
    match sign_out() {
        Ok(None) => Done::well().event(over(true)),
        Ok(Some(leaving)) => leaving.then(over(true)),
        Err(error) => {
            let note = change_failed("Account sign-out", error);
            Done::well().note(note).event(over(false))
        }
    }
}

fn not_heard(count: usize) -> Option<String> {
    (count > 0).then(|| format!("Background sign-out unavailable accounts={count}"))
}

/// Remove Server signs out of every account on it, then forgets it (TvAccountsViewModel.kt onRemoveServer).
pub fn remove_server(sessions: &Sessions, server: &str, is_sample: bool) -> Done {
    let failed = |error| Done::failed().failure(change_failed("Saved server removal", error));
    let removed = |was_open| {
        Done::answer(Answer {
            is_done: true,
            was_open,
            ..Answer::default()
        })
    };
    if is_sample {
        let gone = list(sessions, true).and_then(|list| Ok(list.remove_server(server)?));
        return gone.map_or_else(failed, |_| removed(false));
    }
    let remove = || {
        let app = sessions.app()?.clone();
        let left = app.remove_server(server)?;
        Ok((app, left))
    };
    match remove() {
        Ok((app, left)) => told_later(app, left, removed),
        Err(error) => failed(error),
    }
}

fn told_later(app: Arc<AppSession>, left: Left, removed: impl FnOnce(bool) -> Done) -> Done {
    let (was_active, accounts) = (left.was_active, left.accounts);
    removed(was_active)
        .note(format!(
            "Saved server removed active={was_active} accounts={accounts}"
        ))
        .later(move || told(&app, left))
}

pub fn changed(sessions: &Sessions, page: u64, is_done: bool, is_sample: bool) -> Done {
    let mut done = Done::well();
    if let Some(list) = sessions.list(is_sample) {
        done.tells = vec![
            (page, Told::Saved(Box::new((*list.state()).clone()))),
            (page, Told::AccountsChanged { is_done }),
        ];
    }
    done
}

// ---- The server that sign-in chose

pub fn approve_http(sessions: &Sessions, address: &str, is_sample: bool) -> Done {
    let approved = list(sessions, is_sample).and_then(|list| Ok(list.approve_http(address)?));
    approved.map_or_else(not_selected, |()| {
        Done::well().note(format!(
            "HTTP exact-origin consent saved preview={is_sample}"
        ))
    })
}

/// Saves the server, which the app works with from now on.
pub fn save_server(sessions: &Sessions, address: &str, server: NewServer, is_sample: bool) -> Done {
    let NewServer { name, id } = server;
    if is_sample {
        let saved = list(sessions, true).and_then(|list| {
            list.add_and_activate(address, name, id)?;
            Ok(())
        });
        return saved.map_or_else(not_selected, |()| Done::well());
    }
    let activated = sessions
        .app()
        .and_then(|app| app.activate_server(address, name, id));
    activated.map_or_else(not_selected, |is_open| {
        Done::well().note(format!(
            "Server selection committed; account open={is_open}"
        ))
    })
}

pub fn server_ready(
    sessions: &Sessions,
    page: u64,
    address: &str,
    can_go_back: bool,
    is_sample: bool,
) -> Done {
    let list = match list(sessions, is_sample) {
        Ok(list) => list,
        Err(error) => return not_selected(error),
    };
    let address = to_base_url(address);
    let name = (sessions.app.as_deref()).and_then(|app| household::server_name(app, &address));
    let ready = ReadyServer {
        address,
        name,
        can_go_back,
    };
    let mut done = Done::well();
    done.tells = vec![
        (page, Told::Saved(Box::new((*list.state()).clone()))),
        (page, Told::ServerReady(ready)),
    ];
    done
}

/// Saves the login that waits under this ticket: a saved account signing in again is refreshed, and anyone else is saved as
/// another account. Only for the server that is open.
pub fn keep_login(sessions: &Sessions, ticket: u64) -> Done {
    match sessions.app().and_then(|app| app.keep_sign_in(ticket)) {
        Ok(()) => Done::well().note("Sign-in session saved; applying profile launch policy"),
        Err(error) => Done::failed().failure(change_failed("Sign-in save", error)),
    }
}
