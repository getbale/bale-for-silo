//! What the way between the pages and the pages themselves want of the app's session (bale_core::app_session): who is signed
//! in, the servers and accounts on this Xbox, and the profile that is open. Here is what each of these wishes means for the
//! session, what comes back, and what waits for a server and therefore needs a thread of its own.
//!
//! The debug server's previews have servers and accounts that are made up: nothing here opens or ends a login for them.

mod accounts;
mod early;
mod profile;
mod wishes;

use std::sync::Arc;

use bale_core::app_session::saved_list::SavedList;
use bale_core::app_session::{AppSession, Opening, Opens, SessionError};

use crate::host::Told;
use crate::navigation::Event;
use crate::navigation::host::{Answer, Call, Lead};

pub use self::early::page_comes;
pub use self::wishes::{From, does};

/// The app's session, and the made-up servers and accounts of the debug server's last preview. Either can be missing: a list
/// that can't be read, and no preview yet.
#[derive(Clone, Default)]
pub struct Sessions {
    pub app: Option<Arc<AppSession>>,
    pub made_up: Option<Arc<SavedList>>,
}

/// What came of a call, and what the caller does with it, in this order.
#[derive(Default)]
pub struct Done {
    /// For the log. There are no names, addresses or logins in it.
    pub notes: Vec<String>,
    /// The same of what failed.
    pub failures: Vec<String>,
    pub answer: Answer,
    pub tells: Vec<(u64, Told)>,
    pub event: Option<Event>,
    /// The rest waits for a server.
    pub later: Option<Later>,
}

/// Runs on a thread of its own, and says what follows on the UI thread.
pub type Later = Box<dyn FnOnce() -> Done + Send>;

impl Done {
    fn answer(answer: Answer) -> Self {
        Self {
            answer,
            ..Self::default()
        }
    }

    fn is(is_done: bool) -> Self {
        Self::answer(Answer {
            is_done,
            ..Answer::default()
        })
    }

    fn well() -> Self {
        Self::is(true)
    }

    fn failed() -> Self {
        Self::answer(Answer {
            has_failed: true,
            ..Answer::default()
        })
    }

    fn note(mut self, note: impl Into<String>) -> Self {
        self.notes.push(note.into());
        self
    }

    fn failure(mut self, failure: impl Into<String>) -> Self {
        self.failures.push(failure.into());
        self
    }

    fn event(mut self, event: Event) -> Self {
        self.event = Some(event);
        self
    }

    fn later(mut self, later: impl FnOnce() -> Self + Send + 'static) -> Self {
        self.later = Some(Box::new(later));
        self
    }

    /// Nobody waits for more than that it was done.
    fn of(what: &str, done: Result<(), SessionError>) -> Self {
        match done {
            Ok(()) => Self::well(),
            Err(error) => Self::default().failure(format!("{what} failed: {error}")),
        }
    }
}

impl Sessions {
    /// The servers and accounts on this Xbox, or the made-up ones. None: the list can't be read.
    pub fn list(&self, is_sample: bool) -> Option<&SavedList> {
        if is_sample {
            return self.made_up.as_deref();
        }
        self.app.as_ref().map(|app| &app.list)
    }

    fn app(&self) -> Result<&Arc<AppSession>, SessionError> {
        self.app.as_ref().ok_or(SessionError::NotOpen)
    }
}

/// Does a call. An error gives back what is not the session's to do: the player, what lies over the pages, and
/// [`Call::OpenPage`], for which the caller opens the session itself ([`page_to_open`]).
pub fn call(call: Call, sessions: &Sessions) -> Result<Done, Box<Call>> {
    Ok(match call {
        Call::OpenSaved { address } => open_saved(sessions, &address),
        Call::AutomaticProfile => profile::automatic(sessions),
        Call::UseProfile { id } => profile::act_as(sessions, id),
        Call::OpenProfile { profile, proof } => profile::open(sessions, profile, proof),
        Call::CloseProfile => profile::close(sessions),
        Call::CheckClosedProfile => profile::check_closed(sessions),
        Call::ForgetClosedProfile => profile::forget_closed(sessions),
        Call::ReopenProfile => profile::reopen(sessions),
        Call::LeaveProfile => profile::leave(sessions),
        Call::PrepareHome => early::prepare_home(sessions),
        Call::ReadHome => early::read_home(sessions),
        Call::IsOpenAccount { account, is_sample } => {
            Done::is(accounts::is_open(sessions.list(is_sample), &account))
        }
        Call::SwitchAccount {
            server,
            account,
            is_sample,
        } => accounts::switch(sessions, server, account, is_sample),
        Call::SignOutAccount {
            account,
            removes_server,
            is_sample,
        } => accounts::sign_out_of(sessions, account, removes_server, is_sample),
        Call::RemoveServer { server, is_sample } => {
            accounts::remove_server(sessions, &server, is_sample)
        }
        Call::AccountsChanged {
            page,
            is_done,
            is_sample,
        } => accounts::changed(sessions, page, is_done, is_sample),
        Call::ApproveHttp { address, is_sample } => {
            accounts::approve_http(sessions, &address, is_sample)
        }
        Call::SaveServer {
            address,
            server,
            is_sample,
        } => accounts::save_server(sessions, &address, server, is_sample),
        Call::ServerReady {
            page,
            address,
            can_go_back,
            is_sample,
        } => accounts::server_ready(sessions, page, &address, can_go_back, is_sample),
        Call::KeepLogin { ticket } => accounts::keep_login(sessions, ticket),
        Call::SignOut { removes_server } => accounts::sign_out(sessions, removes_server),
        other @ (Call::OpenPage
        | Call::ShellComes
        | Call::MakePlayer { .. }
        | Call::LoadPlay { .. }
        | Call::AskToLeave
        | Call::AskToSignOut
        | Call::CloseQuestion) => return Err(Box::new(other)),
    })
}

/// The page that the servers and accounts on this Xbox lead to: at the app's start, and whenever the open account is another
/// one. For an account its login is the open one from now on.
pub fn page_to_open(opening: Result<Opening, SessionError>, app: Option<&AppSession>) -> Done {
    let opening = match opening {
        Ok(opening) => opening,
        Err(error) => return startup_blocked(error),
    };
    let mut notes = Vec::new();
    if let Some(read) = opening.read {
        notes.push(format!(
            "Server registry loaded servers={} accounts={} pruned={}",
            read.servers, read.accounts, read.pruned
        ));
    }
    let (lead, name) = match &opening.opens {
        Opens::ChangeAccount => (Lead::ChangeAccount, "ChangeAccount"),
        Opens::Address => (Lead::Address, "Address"),
        Opens::Login => (Lead::Login, "Login"),
        Opens::Account { .. } => (Lead::Account, "Account"),
    };
    notes.push(format!(
        "Connection route={name} launch={}",
        opening.is_start
    ));
    if let Opens::Account { server } = &opening.opens {
        let connected = app
            .ok_or(SessionError::NotOpen)
            .and_then(|app| app.connect(server));
        if let Err(error) = connected {
            return Done {
                notes,
                ..startup_blocked(error)
            };
        }
    }
    let answer = Answer {
        is_done: true,
        opens: Some(lead),
        ..Answer::default()
    };
    Done {
        notes,
        ..Done::answer(answer)
    }
}

fn startup_blocked(error: SessionError) -> Done {
    Done::failed().failure(format!("Connection startup blocked: {error}"))
}

/// Goes on as the open account of this server, with its saved login. Not done: it has none that still counts, or the viewer
/// has not agreed to use the server without encryption; the login is then kept, and not sent.
fn open_saved(sessions: &Sessions, address: &str) -> Done {
    let open = || {
        let app = sessions.app()?;
        let Some(Opens::Account { server }) = app.open_saved(address)? else {
            return Ok(false);
        };
        app.connect(&server)?;
        Ok(true)
    };
    open().map_or_else(not_selected, Done::is)
}

/// A server that the viewer chose can't be used.
fn not_selected(error: SessionError) -> Done {
    Done::failed().failure(format!("HTTP consent or selection failed: {error}"))
}

#[cfg(test)]
mod tests;
