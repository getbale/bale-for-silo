//! What the pages ask for: some of it leads to another page, some is about the window, the session or this Xbox, and what a
//! screen reader reads and the player needs is the host's to do.

use std::sync::Arc;

use bale_app::host::{Request, Told};
use bale_app::navigation::target::Target;
use bale_app::navigation::{Event, Navigation};
use bale_app::session_calls::{self, From};
use bale_app::window::host::{Ask, is_for_reading};

use super::{
    ask, colours, connection, guarded, happen, kept_settings, log_refused, screens, session,
    this_xbox, way,
};
use crate::abi::app_abi::{run, tell};
use crate::abi::player;
use crate::console;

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
        || kept_settings::does(app, is_current, &request)
    {
        return;
    }
    if let Request::Link { url } = &*request {
        let is_title = way(|way| matches!(way.target(app), Some(Target::Title(_))));
        if is_on_screen && is_current && is_title == Some(true) {
            open_link(app, url);
        }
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
    if is_done && is_on_screen && matches!(request, Request::Connect { .. }) {
        // The server is the open one by now: its colours count.
        match colours::look(true) {
            Ok(look) => tell(app, Told::Look(Box::new(look))),
            Err(error) => log_refused(error),
        }
    }
    true
}

/// A trailer goes to the app that opens its link, which is never logged. The page says when there is none.
fn open_link(app: u64, url: &str) {
    let Some(console) = console::here() else {
        return;
    };
    console.open_link(url, move |opened| {
        if let Err(code) = opened {
            console.log(&format!("Rust page: link hr=0x{code:08X}"));
        }
        let opened = opened.unwrap_or_default();
        tell(app, Told::Link { opened });
    });
}
