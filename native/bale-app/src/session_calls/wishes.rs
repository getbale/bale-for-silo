//! What a page on screen wants of the session, besides going somewhere: names, numbers, and what is kept on this Xbox about a
//! server and about who uses Bale.

use std::sync::Arc;

use bale_core::api::{ApiError, Stop};
use bale_core::api_session::ApiSession;
use bale_core::app_session::{AppSession, SessionError};
use bale_core::app_storage::{self, StoreError, Stores, device};
use bale_core::saved_servers::to_base_url;
use bale_core::server_probe::Branding;
use bale_core::sign_in::{ActingAs, Asking, Renewal};

use super::{Done, Sessions, profile};
use crate::failure_text::failure_kind;
use crate::host::{Request, Setting, Told};
use crate::navigation::target::Target;

/// The page that asks, and how it stands with it.
pub struct From<'a> {
    pub page: u64,
    pub target: &'a Target,
    /// The page's own login.
    pub session: &'a Arc<ApiSession>,
    /// The viewer hasn't left the page.
    pub is_on_screen: bool,
    /// It is for the viewer who is here.
    pub is_current: bool,
    /// The page is closed: what it asked for ends with it.
    pub stop: &'a Arc<Stop>,
}

/// Does what is the session's to do, for the pages that may ask for it. None: it is the host's, or nobody's.
pub fn does(request: &Request, from: &From, sessions: &Sessions) -> Option<Done> {
    match from.target {
        Target::Accounts { .. } | Target::ChangeAccount { .. } | Target::SignIn { .. } => {
            of_nobodys_page(request, from, sessions)
        }
        Target::Settings => matches!(request, Request::ReadAccount)
            .then(|| read_account_if(from.is_current, from, sessions)),
        _ => of_the_viewers_page(request, from, sessions),
    }
}

/// Of a page that is the account's or the profile's.
fn of_the_viewers_page(request: &Request, from: &From, sessions: &Sessions) -> Option<Done> {
    let may = from.is_on_screen && from.is_current && !from.target.is_sample_household();
    let app = sessions.app.as_ref().filter(|_| may);
    let of = |what, change: &dyn Fn(&AppSession) -> Result<(), SessionError>| {
        app.map_or_else(Done::default, |app| Done::of(what, change(app)))
    };
    Some(match request {
        Request::ReadAccount => read_account_if(may, from, sessions),
        Request::ProfileCount { count } => of("Profile count save", &|app| {
            let count = i32::try_from(*count).unwrap_or(i32::MAX);
            let sign_in = from.session.sign_in().ok_or(SessionError::NotOpen)?;
            app.record_profile_count(sign_in, count)
        }),
        Request::ProfileSaved { profile } => of("Keeping a changed profile", &|app| {
            app.keep_saved_profile(&profile.id, profile::shown(profile))
        }),
        Request::ProfileDeleted { id } => of("Forgetting a deleted profile", &|app| {
            app.forget_deleted_profile(id)
        }),
        // Who's watching offers it once, and takes no for an answer.
        Request::SaveSetting {
            setting: Setting::OpensLastProfile,
            value,
        } => of("Keeping how Bale starts", &|app| {
            device::set_opens_last_profile(app.stores(), value.as_deref() == Some("true"))?;
            Ok(device::set_remember_offer_answered(app.stores(), true)?)
        }),
        _ => return None,
    })
}

/// Of a page about the servers and accounts, or of sign-in.
fn of_nobodys_page(request: &Request, from: &From, sessions: &Sessions) -> Option<Done> {
    let is_sample = from.target.is_sample_connection();
    let known = matches!(
        request,
        Request::ReadProfileCounts
            | Request::ForgetServer { .. }
            | Request::Connect { .. }
            | Request::KeepBranding { .. }
    );
    if !known {
        return None;
    }
    if !from.is_on_screen {
        return Some(Done::default());
    }
    Some(match request {
        Request::ReadProfileCounts => read_profile_counts(sessions, is_sample, from.stop.clone()),
        Request::ForgetServer { server } => forget_server(sessions, server, is_sample),
        // A sample never gets this far: its page asks no server and signs nobody in.
        _ if is_sample => Done::default(),
        Request::Connect { address } => connect(sessions, address),
        Request::KeepBranding { address, branding } => {
            let app = sessions.app.as_deref();
            app.map_or_else(Done::default, |app| {
                Done::of(
                    "Keeping how a server looks",
                    keep_branding(app, address, branding),
                )
            })
        }
        _ => return None,
    })
}

/// The client that a login on this server will be for. Not before the viewer agreed to use one without encryption. Done: the
/// server's colour counts from now on.
fn connect(sessions: &Sessions, address: &str) -> Done {
    let Some(app) = &sessions.app else {
        return Done::default();
    };
    if app.list.requires_http_approval(address) {
        return Done::default();
    }
    let address = to_base_url(address);
    if app
        .client()
        .is_some_and(|client| client.shown_address() == address)
    {
        return Done::well();
    }
    Done::of("Connecting", app.connect(&address).map(drop))
}

/// SignInServer.kt and ServerBranding.kt keep how a server presents itself, also after signing out. No colour is kept as well:
/// the server was asked, and has none.
fn keep_branding(app: &AppSession, address: &str, branding: &Branding) -> Result<(), SessionError> {
    let (stores, address): (&Stores, _) = (app.stores(), to_base_url(address));
    let store = || -> Result<(), StoreError> {
        if let Some(name) = &branding.server_name {
            app_storage::server::keep_name(stores, &address, name)?;
        }
        app_storage::server::keep_mark(stores, &address, branding.mark_url.as_deref())?;
        app_storage::server::keep_accent(stores, &address, branding.accent_color.as_deref())
    };
    store()?;
    if let Some(name) = &branding.server_name {
        app.list.learn_name(&address, name)?;
    }
    Ok(())
}

/// Android 0a387afa0: the next start opens on the address, and not on the code of a server that nobody signed in to. A failed
/// write leaves it saved, as before.
fn forget_server(sessions: &Sessions, server: &str, is_sample: bool) -> Done {
    let Some(list) = sessions.list(is_sample) else {
        return Done::default();
    };
    match list.remove_server(server) {
        Ok(_) => Done::well().note("Change server: forgot a server without an account"),
        Err(error) => Done::default().failure(format!("Change server forget failed: {error}")),
    }
}

/// TvChangeAccountViewModel.kt init: reads every account's profiles once, each with its own login. A server that can't be
/// reached or refuses the login keeps the last count: nobody is signed out or asked for anything. The page hears of the new
/// ones as of every change of the list.
fn read_profile_counts(sessions: &Sessions, is_sample: bool, stop: Arc<Stop>) -> Done {
    let sessions = sessions.clone();
    let has_list = sessions.list(is_sample).is_some();
    if !has_list {
        return Done::default();
    }
    Done::well().later(move || {
        let changed = if is_sample {
            read_made_up_counts(&sessions, &stop)
        } else {
            (sessions.app).map_or(0, |app| app.read_profile_counts(&stop))
        };
        Done::well().note(format!(
            "Account profile counts refreshed changed={changed}"
        ))
    })
}

#[cfg(any(test, feature = "debug-probes"))]
fn read_made_up_counts(sessions: &Sessions, stop: &Stop) -> usize {
    use bale_core::app_session::preview;
    let made_up = sessions.made_up.as_deref();
    made_up.map_or(0, |list| preview::read_counts(list, stop))
}

#[cfg(not(any(test, feature = "debug-probes")))]
fn read_made_up_counts(_: &Sessions, _: &Stop) -> usize {
    0
}

fn read_account_if(may: bool, from: &From, sessions: &Sessions) -> Done {
    let Some(app) = sessions.app.clone().filter(|_| may) else {
        return Done::default();
    };
    let session = from.session.clone();
    // Who's watching is the account's, whichever profile is open.
    let profile = matches!(from.target, Target::Settings).then(|| acting(&session));
    let (page, stop) = (from.page, from.stop.clone());
    Done::well().later(move || {
        let asking = Asking {
            server: &session.server,
            acting: &ActingAs::Current,
            stop: &stop,
            renewal: Renewal::Once,
        };
        let answer = session.read_account(asking).map_err(|why| why.for_page());
        let is_for_viewer = app.client().is_some_and(|open| open.id() == session.id())
            && profile.is_none_or(|profile| profile == acting(&session));
        if stop.is_stopped() {
            return Done::default();
        }
        match answer {
            Ok(_) if !is_for_viewer => Done::default(),
            Ok(account) => {
                let username = account.and_then(|account| account.username);
                let kept = app.learn_username(username.as_deref());
                let mut done = Done::of("Keeping the account's name", kept);
                done.tells = vec![(page, Told::Account { username })];
                done
            }
            // The page stays without the account's name, such as when there is no connection. Of a login that is over the
            // viewer hears otherwise.
            Err(ApiError::Refused(refusal)) if refusal.status == 401 => Done::default(),
            Err(error) => {
                Done::default().failure(format!("Account name: {}", failure_kind(&error)))
            }
        }
    })
}

fn acting(session: &ApiSession) -> Option<String> {
    session.sign_in()?.known().profile
}
