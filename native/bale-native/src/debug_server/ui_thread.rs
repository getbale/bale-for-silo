//! From a request's thread to the window's and back.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use bale_app::debug_server::answer::{Answer, UNAVAILABLE};
use ui::win::UiThread;

/// The script gives most commands five seconds: the client is to hear why there is no answer.
const LIMIT: Duration = Duration::from_secs(4);

pub fn ask<T: Send + 'static>(
    ui: &UiThread,
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, Answer> {
    ask_within(ui, LIMIT, work)
}

/// Does `work` in turn with input. A thread that is busy for too long never does it: nothing may happen after the client was told
/// that nothing did.
pub fn ask_within<T: Send + 'static>(
    ui: &UiThread,
    limit: Duration,
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, Answer> {
    let work = Arc::new(Mutex::new(Some(work)));
    let (sender, done) = channel();
    let waiting = Arc::clone(&work);
    ui.post(move || {
        let work = waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(work) = work {
            _ = sender.send(catch_unwind(AssertUnwindSafe(work)));
        }
    });
    match done.recv_timeout(limit) {
        Ok(Ok(answer)) => Ok(answer),
        Ok(Err(_)) => Err(Answer::panicked()),
        Err(RecvTimeoutError::Disconnected) => Err(busy("the window takes no more work")),
        Err(RecvTimeoutError::Timeout) => {
            let is_untouched = work
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take()
                .is_some();
            Err(busy(if is_untouched {
                "the window's thread is busy: the command was not begun"
            } else {
                "the window's thread is busy with the command"
            }))
        }
    }
}

fn busy(why: &str) -> Answer {
    Answer::text(UNAVAILABLE, format!("{why}\n"))
}
