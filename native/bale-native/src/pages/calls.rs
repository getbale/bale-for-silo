//! Calls to the server for what runs on the UI thread, a page or the player: each on a thread of its own.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use crate::app_log;
pub use bale_app::failure_text::failure_kind as kind_of;
use bale_app::page::Call;
use bale_core::api::{Api, ApiError, Stop};
use bale_core::api_session::ApiSession;
use bale_core::session_memory::Memory;
use ui::log;
use ui::win::UiThread;

/// Makes the call. `then` gets the answer on the UI thread, unless `stop` ends the call before that.
pub fn ask<C: Call>(
    session: Arc<ApiSession>,
    ui: UiThread,
    stop: Arc<Stop>,
    call: C,
    then: impl FnOnce(C, Result<C::Answer, ApiError>) + Send + 'static,
) {
    let name = call.name();
    let write = call.begin_write(&session.memory.titles);
    let run = move || {
        let run = || {
            if let Some(write) = &write {
                write.wait_for_turn();
            }
            call.prepare(&session.memory);
            session.with_login(&stop, |api| make(&call, api, &session.memory))
        };
        let answer = catch_unwind(AssertUnwindSafe(run)).unwrap_or(Err(ApiError::Unreadable));
        // It is over before anyone hears of it.
        drop(write);
        if stop.is_stopped() {
            return;
        }
        match &answer {
            // It may have the server's own words.
            Ok(answer) => {
                if let Some(report) = call.report(answer) {
                    log::write(&format!("{name}: {report}"));
                }
            }
            Err(error) => app_log::failure(&format!("{name}: {}", kind_of(error))),
        }
        ui.post(move || {
            // It may have been ended while this was on its way to the thread.
            if !stop.is_stopped() {
                then(call, answer);
            }
        });
    };
    if let Err(error) = on_a_thread(run) {
        // Who asked goes on without an answer. Out of threads, the app has other troubles.
        app_log::failed(&format!("{name}: no thread"), &error);
    }
}

/// One for each call: it waits for the server most of the time.
pub fn on_a_thread(run: impl FnOnce() + Send + 'static) -> std::io::Result<()> {
    let thread = std::thread::Builder::new().name("bale-app".into());
    thread.spawn(run).map(drop)
}

fn make<C: Call>(call: &C, api: Api, memory: &Memory) -> Result<C::Answer, ApiError> {
    #[cfg(feature = "debug-probes")]
    if let Some(is_empty) = fault::takes(call.name()) {
        let empty = call.empty_answer().filter(|_| is_empty);
        return empty.ok_or(ApiError::NoAnswer(bale_core::http_request::Failure::Other));
    }
    call.make(api, memory)
}

/// Calls that are not to reach the server, for the debug server.
#[cfg(feature = "debug-probes")]
pub mod fault {
    use std::sync::{Mutex, PoisonError};

    /// The name of a call, and whether its answer is an empty one.
    static NEXT: Mutex<Option<(String, bool)>> = Mutex::new(None);

    /// The next call with this [name](bale_app::page::Call::name) gets no answer, or an empty one.
    pub fn arm(name: String, is_empty: bool) {
        *NEXT.lock().unwrap_or_else(PoisonError::into_inner) = Some((name, is_empty));
    }

    pub fn takes(name: &str) -> Option<bool> {
        let mut next = NEXT.lock().unwrap_or_else(PoisonError::into_inner);
        next.take_if(|(armed, _)| armed == name)
            .map(|(_, is_empty)| is_empty)
    }
}
