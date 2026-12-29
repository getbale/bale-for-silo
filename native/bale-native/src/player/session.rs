//! What the players have with the server beyond one visit: who watches, with the journal of their sessions, and what went out
//! for starts that will come.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use bale_app::player_flow::errors::Trouble;
use bale_app::player_flow::order::Number;
use bale_core::api_session::ApiSession;
use bale_core::app_session;
use bale_core::app_storage::{self, names, profile};
use bale_core::http;
use bale_core::player_session::error::SessionError;
use bale_core::player_session::keeper::{
    Around, Deferred, HeadStart, Keeper, PROGRESS_REPORT_INTERVAL,
};
use ui::log;

use crate::app_log;
use crate::pages::calls;
use crate::pages::window::session as login;

/// The film's first requests go out at once: its beginning, its index and the place it plays from.
const CONNECTIONS_OF_A_START: usize = 3;
/// The keeper numbers its own from here, above every question of a visit.
const FIRST_HEAD_START: u64 = 1 << 62;

struct App;

impl Around for App {
    fn session(&self) -> Option<Arc<ApiSession>> {
        login::open()
    }

    fn login_id(&self) -> Result<String, SessionError> {
        let list = app_session::here().map(|app| app.list.state());
        let account = list.as_ref().and_then(|list| {
            app_session::saved_list::open_account(list).map(|account| account.server_scope())
        });
        let account = account.ok_or(SessionError::Impossible("Playback needs a saved account."))?;
        let login = profile::playback_login(app_storage::here(), &account);
        login.map_err(|_| SessionError::Broken("The playback login can't be read."))
    }

    fn journal(&self) -> Result<Option<PathBuf>, SessionError> {
        let folder = app_storage::here().folder.as_ref();
        let folder = folder.map_err(|_| SessionError::Broken("The app has no folder."))?;
        Ok(Some(folder.join(names::JOURNAL_FILE)))
    }

    fn deferred(&self, when: Deferred, error: SessionError) {
        // Never the error's own text: a request's may have a signed address in it.
        let name = Trouble::from(error).name;
        write(&match when {
            Deferred::AtAStart => format!("Playback recovery deferred type={name}"),
            Deferred::AtTheLaunch => format!("Playback launch recovery deferred type={name}"),
        });
    }
}

/// A line for the app's log. From any thread.
pub fn write(line: &str) {
    app_log::info(line);
}

pub fn keeper() -> &'static Keeper {
    static KEEPER: OnceLock<Keeper> = OnceLock::new();
    KEEPER.get_or_init(|| Keeper::new(Box::new(App), PROGRESS_REPORT_INTERVAL, FIRST_HEAD_START))
}

/// The stops that are left from before the app's start go out.
pub fn replay_at_launch() {
    if let Err(error) = calls::on_a_thread(|| keeper().replay_at_launch()) {
        log::write(&format!("the player: no thread for the journal: {error}"));
    }
}

/// A connection to the open server that the next request finds ready.
pub fn warm_connection() {
    if let Some(session) = login::open() {
        http::warm(format!("{}/api/v1/health", session.address()));
    }
}

/// The film's connection was lost: whether the server is there isn't left to the next look.
pub fn ask_for_server() {
    if let Some(app) = app_session::here() {
        app.got_no_answer();
    }
}

// ---- Head starts

thread_local! {
    static HEAD_STARTS: RefCell<HeadStarts> = RefCell::default();
}

#[derive(Default)]
struct HeadStarts {
    /// Of those that a page begins, before there is a visit. A visit's own numbers are above them all.
    last: Number,
    begun: HashMap<Number, HeadStart>,
}

/// The server hears of a start that will come, whose page is still being made: its first question goes out, and the film's
/// connections open. None of that depends on what is still to be decided.
pub fn begin_head_start() -> Number {
    let number = HEAD_STARTS.with_borrow_mut(|starts| {
        starts.last += 1;
        starts.last
    });
    begin_head_start_as(number);
    number
}

/// The same with a number of the visit's own.
pub fn begin_head_start_as(number: Number) {
    for _ in 0..CONNECTIONS_OF_A_START {
        warm_connection();
    }
    if let Some(begun) = keeper().begin_start() {
        HEAD_STARTS.with_borrow_mut(|starts| {
            // Not every page whose player was made ready opens it.
            starts.begun.retain(|_, old| !old.is_expired());
            starts.begun.insert(number, begun)
        });
    }
}

/// The head start with this number, until it is called off.
pub fn head_start(number: Number) -> Option<HeadStart> {
    HEAD_STARTS.with_borrow(|starts| starts.begun.get(&number).cloned())
}

/// The start won't come. False: there is no such head start.
pub fn call_off_head_start(number: Number) -> bool {
    let begun = HEAD_STARTS.with_borrow_mut(|starts| starts.begun.remove(&number));
    begun.inspect(HeadStart::call_off).is_some()
}
