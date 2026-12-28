//! What the window itself asks the viewer: "Leave Bale?" and whether to sign out. The layer over the pages shows it, and says here
//! what the answer is.

use std::cell::Cell;

use bale_app::navigation::Event;
use bale_app::overlays::dialogs::{Answer, Dialog};
use bale_app::saved_accounts::signing_out_removes_server;
use bale_app::window::host::Ask;
use bale_core::app_session;

use super::{ask, happen};
use crate::abi::app_abi::overlays;
use crate::console;

#[derive(Clone, Copy)]
enum About {
    Leave,
    SignOut,
}

thread_local! {
    /// What was asked last, by the layer's number.
    static ASKED: Cell<Option<(u64, About)>> = const { Cell::new(None) };
}

/// Wherever Back would close the app (behavior-spec BK-1 item 5; a deviation: no official app asks). While it is open already this
/// does nothing (BK-2). False: nothing can ask.
pub fn ask_to_leave() -> bool {
    if !overlays::is_there() {
        return false;
    }
    if asks(Dialog::leave(), About::Leave) {
        log("back: leave prompt");
    }
    true
}

/// Sign out of the open account (ui-components.md B.4): the shell, Settings and Who's watching ask the same.
pub fn ask_to_sign_out() {
    if let Some(app) = app_session::here() {
        asks(Dialog::sign_out(&app.list.state()), About::SignOut);
    }
}

/// The page that it was asked for leaves the screen: the question closes without an answer.
pub fn close() {
    if let Some((number, _)) = ASKED.take() {
        overlays::close_question(number);
    }
}

/// False: it is open already, or can't be. The answer never comes before this returns.
fn asks(dialog: Dialog, about: About) -> bool {
    let number = overlays::ask_for_window(dialog);
    if let Some(number) = number {
        ASKED.set(Some((number, about)));
    }
    number.is_some()
}

pub fn answered(number: u64, answer: Answer) {
    let Some((asked, about)) = ASKED.get() else {
        return;
    };
    if asked != number {
        return;
    }
    ASKED.set(None);
    let is_confirmed = answer == Answer::Confirmed;
    match about {
        About::Leave if is_confirmed => {
            log("back: leave confirmed");
            ask(&Ask::Exit);
        }
        About::Leave => happen(Event::LeaveDeclined),
        About::SignOut => {
            // Read again: an account may have been added or dropped behind the dialog.
            let app = app_session::here().filter(|_| is_confirmed);
            let removes_server = app.map(|app| signing_out_removes_server(&app.list.state()));
            happen(Event::SignOutAnswered { removes_server });
        }
    }
}

fn log(line: &str) {
    if let Some(console) = console::here() {
        console.log(line);
    }
}
