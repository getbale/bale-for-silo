//! What the pages ask for: some of it leads to another page, some is about the window, and the rest is the host's to do.

use std::sync::Arc;

use bale_app::host::Request;
use bale_app::navigation::{Event, Navigation};
use bale_app::session_calls::{self, From};
use bale_app::window::host::{Ask, is_for_reading};

use super::{ask, connection, guarded, happen, screens, session, this_xbox, way};
use crate::abi::app_abi::run;
use crate::abi::player;

/// A page has asked for this, as it was drawn as `handle`. Its visit may be over by now.
pub fn asked(app: u64, handle: u64, request: Arc<Request>) {
    guarded("a request", || carry_out(app, handle, request));
}

fn carry_out(app: u64, handle: u64, request: Arc<Request>) {
    let is_on_screen =
        run::app_of(handle) == Some(app) && run::shown(app, |shown| shown.is_left) == Some(false);
    if is_on_screen && screens::does(app, &request) {
        return;
    }
    if Navigation::takes(&request) {
        // Nobody else has it: only what the page says of its focus is said twice.
        if let Some(request) = Arc::into_inner(request) {
            let request = Box::new(request);
            happen(Event::Asked { page: app, request });
        }
        return;
    }
    let is_over = is_for_reading(&request)
        || matches!(
            *request,
            Request::FocusPage | Request::OpenAgain | Request::OverShell { .. }
        );
    if !is_on_screen && is_over {
        return;
    }
    if does(app, handle, is_on_screen, &request) {
        return;
    }
    let viewer = session::viewer();
    let is_current = way(|way| way.visit(app, viewer.as_ref()).is_current);
    let is_current = is_current.unwrap_or_default();
    if connection::does(app, is_current, &request)
        || this_xbox::does(app, is_on_screen, is_current, &request)
    {
        return;
    }
    if matches!(*request, Request::PreparePlayer) {
        return player::prepared::begin_head_start();
    }
    ask(&Ask::Request {
        page: app,
        is_on_screen,
        is_current,
        request: &request,
    });
}

/// Does what a page wants of the session. False: the host has something to do.
fn does(app: u64, handle: u64, is_on_screen: bool, request: &Request) -> bool {
    let viewer = session::viewer();
    let about = way(|way| Some((way.target(app)?.clone(), way.visit(app, viewer.as_ref()))));
    let (Some((target, visit)), Some(session)) = (about.flatten(), run::session_of(app)) else {
        return false;
    };
    let stop = run::visit(handle);
    let from = From {
        page: app,
        target: &target,
        session: &session,
        is_on_screen,
        is_current: visit.is_current,
        stop: &stop,
    };
    let Some(done) = session_calls::does(request, &from, &session::sessions()) else {
        return false;
    };
    let is_done = session::finish(done).is_done;
    // The host has the colours of the server that the page is about now.
    !(is_done && matches!(request, Request::Connect { .. }))
}
