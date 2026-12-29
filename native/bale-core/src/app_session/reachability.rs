//! Whether the server can be reached, while the app is on screen: it is asked every 20 seconds, and every 8 once it didn't
//! answer. Android's ServerReachabilityMonitor.kt does the same. A page's call that got no answer has it asked at once.
//!
//! One monitor belongs to one server that was opened. What it asked before the app left the screen, or before the server was
//! changed, counts for nothing any more.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::api::Stop;

const WHILE_REACHABLE: Duration = Duration::from_secs(20);
const WHILE_UNREACHABLE: Duration = Duration::from_secs(8);
/// A call that never gets an answer would have the pages read again and again from a server that is there.
const BETWEEN_DOUBTS: Duration = Duration::from_secs(60);
/// So often in a row; what keeps failing comes to rest then.
const MOST_DOUBTS: u32 = 3;
/// So long after the last one the row is over.
const ROW_ENDS_AFTER: Duration = Duration::from_secs(5 * 60);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reached {
    #[default]
    Unknown,
    Yes,
    No,
}

/// Asks the server. False also when it can't be asked.
type Probe = Box<dyn Fn(&Stop) -> bool + Send + Sync>;
/// Runs after every answer that counts, and when what was known counts no more. True: the server answers, and nobody knew
/// that it does.
type Changed = Box<dyn Fn(bool) + Send + Sync>;

pub struct Reachability {
    probe: Probe,
    changed: Changed,
    waits: Waits,
    state: Mutex<State>,
    news: Condvar,
}

/// How long it waits until it asks again.
#[derive(Clone, Copy)]
pub struct Waits {
    pub reachable: Duration,
    pub unreachable: Duration,
}

impl Default for Waits {
    fn default() -> Self {
        Waits {
            reachable: WHILE_REACHABLE,
            unreachable: WHILE_UNREACHABLE,
        }
    }
}

#[derive(Default)]
struct State {
    reached: Reached,
    /// While the app is on screen; ends what it asks then.
    on_screen: Option<Arc<Stop>>,
    is_asking: bool,
    /// The wait for the next question ends now.
    is_due: bool,
    /// When a call without an answer last made it unknown whether the server is there.
    doubted: Option<Instant>,
    /// Another call got none within a minute of that one.
    doubts_again: bool,
    doubts_in_a_row: u32,
    is_over: bool,
}

impl State {
    /// Nobody knows any more whether the server is there; within a minute of the last time only once the minute is over.
    fn doubt(&mut self) {
        let since = self
            .doubted
            .map_or(ROW_ENDS_AFTER, |doubted| doubted.elapsed());
        if since >= ROW_ENDS_AFTER {
            self.doubts_in_a_row = 0;
        }
        let may_doubt = self.doubts_in_a_row < MOST_DOUBTS;
        self.doubts_again = may_doubt && since < BETWEEN_DOUBTS;
        if may_doubt && !self.doubts_again {
            self.doubted = Some(Instant::now());
            self.doubts_in_a_row += 1;
            self.reached = Reached::Unknown;
        }
    }
}

impl Reachability {
    pub fn new(probe: Probe, changed: Changed, waits: Waits) -> Arc<Self> {
        Arc::new(Reachability {
            probe,
            changed,
            waits,
            state: Mutex::default(),
            news: Condvar::new(),
        })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn reached(&self) -> Reached {
        self.state().reached
    }

    /// The app came on screen: asks at once, and again and again.
    pub fn start(self: &Arc<Self>) {
        let stop = Arc::<Stop>::default();
        {
            let mut state = self.state();
            if state.is_over || state.on_screen.is_some() {
                return;
            }
            state.on_screen = Some(stop.clone());
        }
        let monitor = self.clone();
        self.run("bale-reachable", move || monitor.poll(&stop));
    }

    /// The app left the screen. Nobody knows what happens to the server meanwhile.
    pub fn stop(&self) {
        {
            let mut state = self.state();
            state.reached = Reached::Unknown;
            state.doubts_again = false;
            if let Some(stop) = state.on_screen.take() {
                stop.stop();
            }
        }
        self.news.notify_all();
        (self.changed)(false);
    }

    /// The server was left. It is never asked again.
    pub fn end(&self) {
        if !std::mem::replace(&mut self.state().is_over, true) {
            self.stop();
        }
    }

    /// A call got no answer. It is asked at once whether the server is there, so that the app says so with the call's error.
    /// When it is there by then, its answer counts as a return, though not more often than once a minute: the first answer
    /// after that does, so that what failed again meanwhile isn't left as it is, up to three times in a row.
    pub fn got_no_answer(&self) {
        {
            let mut state = self.state();
            // One that is gone is asked soon enough.
            if state.on_screen.is_none() || state.reached == Reached::No {
                return;
            }
            state.is_due = true;
            state.doubt();
        }
        self.news.notify_all();
    }

    fn run(&self, name: &str, work: impl FnOnce() + Send + 'static) {
        // Without a thread nothing is known of the server, which is what the app shows then.
        let _ = std::thread::Builder::new().name(name.into()).spawn(work);
    }

    fn poll(&self, stop: &Stop) {
        while !stop.is_stopped() {
            let wait = match self.ask(stop) {
                Reached::No => self.waits.unreachable,
                Reached::Yes | Reached::Unknown => self.waits.reachable,
            };
            self.wait(stop, wait);
        }
    }

    /// Until the time is over, a question is due, or the app leaves the screen.
    fn wait(&self, stop: &Stop, wait: Duration) {
        let waits = |state: &mut State| !stop.is_stopped() && !state.is_due;
        let waited = self.news.wait_timeout_while(self.state(), wait, waits);
        drop(waited.unwrap_or_else(PoisonError::into_inner));
    }

    /// One question at a time: the one from before the app left the screen may still be on its way.
    fn ask(&self, stop: &Stop) -> Reached {
        {
            let mut state = self.state();
            while state.is_asking && !stop.is_stopped() {
                // Every end of a question and of the monitor is told, so the time only guards against a lost one.
                let waited = self.news.wait_timeout(state, Duration::from_secs(1));
                state = waited.unwrap_or_else(PoisonError::into_inner).0;
            }
            if stop.is_stopped() {
                return state.reached;
            }
            state.is_asking = true;
            state.is_due = false;
        }
        let answered = (self.probe)(stop);
        let (reached, counts, is_back) = {
            let mut state = self.state();
            state.is_asking = false;
            let counts = !stop.is_stopped();
            if counts && state.doubts_again {
                state.doubt();
            }
            let is_back = counts && answered && state.reached != Reached::Yes;
            if counts {
                state.reached = if answered { Reached::Yes } else { Reached::No };
                // A server that is gone has its own time, and is back whenever it answers.
                state.is_due &= answered;
                state.doubts_again &= answered;
            }
            (state.reached, counts, is_back)
        };
        self.news.notify_all();
        if counts {
            (self.changed)(is_back);
        }
        reached
    }
}

#[cfg(test)]
mod tests;
