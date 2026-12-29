//! What this Xbox knows of whoever is signed in and of their server, for the pages that say it: Who's watching, Settings, the
//! shell's bar and sign-in. It is all in the app's session and its stores; no server is asked.

use bale_core::api_session::ApiSession;
use bale_core::app_session::AppSession;
use bale_core::app_session::saved_list::{active, open_account};
use bale_core::app_storage::{device, server};
use bale_core::saved_servers::{authority, id_for, server_display_name, to_base_url};

use crate::host::{Attach, LastViewer, SignIn, SignInDevice};
use crate::navigation::target::{Facts, Target};
use crate::session_calls::Sessions;

/// What the server calls itself, as it last said: also after everybody signed out of it (SignInServer.kt).
pub fn server_name(app: &AppSession, address: &str) -> Option<String> {
    let (state, id) = (app.list.state(), id_for(address));
    let saved = state.entries.iter().find(|server| server.id == id);
    let name = saved.and_then(|server| server.fetched_name.clone());
    // What can't be read is as if it had never been said.
    name.or_else(|| server::name(app.stores(), &to_base_url(address)).ok()?)
}

/// The number of whoever may request something: another one for another viewer.
pub fn requests_viewer(session: &ApiSession) -> u64 {
    let sign_in = session.sign_in();
    sign_in.map_or(0, |sign_in| sign_in.known().viewer.number())
}

/// The same of whoever the server takes requests from, as it last said; None: it takes none from this viewer.
pub fn requester(session: &ApiSession) -> Option<u64> {
    let viewer = requests_viewer(session);
    let is_on = session.memory.requests.are_on(viewer);
    is_on.then_some(viewer)
}

/// Completes what a new page starts with.
pub fn start(target: &Target, facts: &mut Facts, session: &ApiSession, app: Option<&AppSession>) {
    match target {
        Target::Requests { .. } | Target::RequestTitle { .. } => {
            facts.requests_viewer = requests_viewer(session);
        }
        Target::Shell => {
            let Some(app) = app else {
                return;
            };
            let shown = app.shown();
            facts.name = shown
                .name
                .or_else(|| username(session))
                .unwrap_or("?".into());
            facts.server = active(&app.list.state()).map_or_else(
                || host_name(session.shown_address()),
                |server| {
                    let own = server.user_override_name.as_deref();
                    server_display_name(&server.url, server.fetched_name.as_deref(), own)
                },
            );
            facts.picture = shown.picture;
        }
        _ => {}
    }
}

/// Completes what the host said for a page that comes on screen. `session`: the page's own.
pub fn attach(
    target: &Target,
    attach: &mut Attach,
    session: &ApiSession,
    sessions: &Sessions,
    device: &SignInDevice,
) {
    let is_sample = target.is_sample_connection();
    let app = sessions.app.as_deref();
    let saved = || Some((*sessions.list(is_sample)?.state()).clone());
    match target {
        Target::Shell => attach.viewer = requests_viewer(session),
        Target::Search => attach.requester = requester(session),
        Target::Settings => {
            if let Some(app) = app {
                on_this_xbox(attach, session, app);
            }
        }
        Target::Profiles {
            is_sample: false,
            opened,
            ..
        } => attach.last_viewer = app.map(|app| last_viewer(session, app, opened.clone())),
        Target::Accounts { .. } | Target::ChangeAccount { .. } => attach.saved = saved(),
        Target::SignIn { .. } => {
            attach.saved = saved();
            let name = |app: &AppSession| {
                let open = active(&app.list.state()).map(|server| server.url.clone())?;
                server_name(app, &open)
            };
            attach.sign_in = Some(SignIn {
                device: device.clone(),
                server_name: app.filter(|_| !is_sample).and_then(name),
            });
        }
        _ => {}
    }
}

/// The account's name, as the server gave it since the app started.
fn username(session: &ApiSession) -> Option<String> {
    session.sign_in()?.known().account?.username
}

/// `closed`: a switch of the profile has closed it already.
fn last_viewer(session: &ApiSession, app: &AppSession, closed: Option<String>) -> LastViewer {
    let known = session.sign_in().map(|sign_in| sign_in.known());
    let (profile, account) = known.map_or((None, None), |known| (known.profile, known.account));
    let state = app.list.state();
    let saved = open_account(&state);
    let was_asked = device::remember_offer_answered(app.stores());
    LastViewer {
        profile: profile
            .or_else(|| saved.and_then(|saved| saved.profile_id.clone()))
            .or(closed),
        reads_account: account.is_none(),
        account: (account.and_then(|account| account.username))
            .or_else(|| saved.and_then(|saved| saved.username.clone())),
        // Nobody is asked twice, also when that can't be read.
        is_offer_open: !was_asked.unwrap_or(true),
    }
}

fn on_this_xbox(attach: &mut Attach, session: &ApiSession, app: &AppSession) {
    let Some(xbox) = &mut attach.on_this_xbox else {
        return;
    };
    let address = session.shown_address();
    xbox.server_name = server_name(app, address).unwrap_or_else(|| host_name(address));
    xbox.server_address = with_path(address);
    xbox.profile_name = app.shown().name;
    xbox.username = username(session);
    let state = app.list.state();
    xbox.saved_username = open_account(&state).and_then(|open| open.username.clone());
}

/// A server without a name of its own has its address's, without the port.
fn host_name(address: &str) -> String {
    let authority = authority(address).unwrap_or_default();
    match authority.rsplit_once(':') {
        // An IPv6 address has its colons in brackets.
        Some((host, port)) if !port.ends_with(']') => host.to_owned(),
        _ => authority,
    }
}

/// The address as an address bar shows it: with a slash where its path would be.
fn with_path(address: &str) -> String {
    let has_path = (address.split_once("://")).is_some_and(|(_, rest)| rest.contains('/'));
    if has_path {
        address.to_owned()
    } else {
        format!("{address}/")
    }
}

#[cfg(test)]
mod tests;
