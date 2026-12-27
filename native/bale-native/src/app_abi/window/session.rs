//! What the way between the pages asks for in the middle of a step: who is signed in, new pages, the session's calls, and whether
//! something on screen has a use for Back.

use std::sync::Arc;

use bale_app::navigation::host::{Answer, Call, Host, Taken, Taker, Viewer};
use bale_app::navigation::target::{Facts, Target};
use bale_app::window::host::Ask;
use bale_core::abi_api::ApiSession;
use ui::log;

use super::{answer, call, keys, run, with};
use crate::abi::app_abi::create;

pub struct Session;

/// The open login and its profile; None when no server is open.
pub fn viewer() -> Option<Viewer> {
    let session = with(|window| window.session.clone())??;
    let known = session.sign_in().map(|sign_in| sign_in.known());
    Some(Viewer {
        session: session.id(),
        profile: known.and_then(|known| known.profile),
    })
}

impl Host for Session {
    fn viewer(&self) -> Option<Viewer> {
        viewer()
    }

    fn make(&mut self, target: &Target, from: Option<u64>) -> Option<u64> {
        let session = session_for(target, from)?;
        let needs = target.needs().map(Ask::Facts);
        let facts: Facts = needs.and_then(|needs| answer(&needs)).unwrap_or_default();
        let profile = viewer().and_then(|viewer| viewer.profile);
        let made = create(session, target.start(profile.as_deref(), facts));
        made.inspect_err(|error| log::write(&format!("no page {}: {error}", target.kind())))
            .ok()
    }

    fn call(&mut self, call: Call) -> Answer {
        self::call(call)
    }

    fn takes_back(&mut self, whose: Taker) -> Taken {
        let is_taken = match whose {
            Taker::Layer => keys::layer_takes_back(),
            Taker::Page(page) => return keys::page_takes_back(page),
            Taker::Player => {
                answer::<Answer>(&Ask::PlayerBack).is_some_and(|answer| answer.is_done)
            }
            Taker::Menu(shell) => run::back(shell, true, false),
            Taker::Bar(shell) => run::back(shell, false, keys::page_has_focus()),
        };
        if is_taken { Taken::Yes } else { Taken::No }
    }
}

/// The login that a page reads with. Pages about accounts have none, and made-up profiles are nobody's.
fn session_for(target: &Target, from: Option<u64>) -> Option<Arc<ApiSession>> {
    let of_opener = || from.and_then(run::session_of);
    if target.is_nobodys() {
        return Some(Arc::new(ApiSession::of_nobody()));
    }
    if target.is_sample_household() {
        // A profile's form shares the household of the page that opened it.
        return Some(of_opener().unwrap_or_else(|| Arc::new(ApiSession::of_nobody())));
    }
    of_opener().or_else(|| with(|window| window.session.clone()).flatten())
}
