//! Whether the server can be reached, while the app is on screen: it is asked every 20 seconds, and every 8 once it didn't
//! answer. Android's ServerReachabilityMonitor.kt does the same.
//!
//! One monitor belongs to one server that was opened. What it asked before the app left the screen, or before the server was
//! changed, counts for nothing any more.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crate::api::Stop;

const WHILE_REACHABLE: Duration = Duration::from_secs(20);
const WHILE_UNREACHABLE: Duration = Duration::from_secs(8);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reached {
    #[default]
    Unknown,
    Yes,
    No,
}

/// Asks the server. False also when it can't be asked.
type Probe = Box<dyn Fn(&Stop) -> bool + Send + Sync>;
/// Runs after every answer that counts, and when what was known counts no more.
type Changed = Box<dyn Fn() + Send + Sync>;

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
    /// Counts the questions: only the newest one's answer counts.
    asked: u64,
    is_asking: bool,
    is_over: bool,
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
            state.asked += 1;
            state.reached = Reached::Unknown;
            if let Some(stop) = state.on_screen.take() {
                stop.stop();
            }
        }
        self.news.notify_all();
        (self.changed)();
    }

    /// The server was left. It is never asked again.
    pub fn end(&self) {
        if !std::mem::replace(&mut self.state().is_over, true) {
            self.stop();
        }
    }

    /// Asks now, because the viewer wants to know. Does nothing while the app isn't on screen.
    #[cfg(test)]
    pub fn retry(self: &Arc<Self>) {
        let Some(stop) = self.state().on_screen.clone() else {
            return;
        };
        let monitor = self.clone();
        self.run("bale-retry", move || {
            monitor.ask(&stop);
        });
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
            if !stop.wait(wait) {
                return;
            }
        }
    }

    /// One question at a time. A question that a newer one overtook while it waited isn't asked at all.
    fn ask(&self, stop: &Stop) -> Reached {
        let mine = {
            let mut state = self.state();
            state.asked += 1;
            let mine = state.asked;
            while state.is_asking && !stop.is_stopped() {
                // Every end of a question and of the monitor is told, so the time only guards against a lost one.
                let waited = self.news.wait_timeout(state, Duration::from_secs(1));
                state = waited.unwrap_or_else(PoisonError::into_inner).0;
            }
            if stop.is_stopped() || state.asked != mine {
                return state.reached;
            }
            state.is_asking = true;
            mine
        };
        let answered = (self.probe)(stop);
        let (reached, counts) = {
            let mut state = self.state();
            state.is_asking = false;
            let counts = state.asked == mine && !stop.is_stopped();
            if counts {
                state.reached = if answered { Reached::Yes } else { Reached::No };
            }
            (state.reached, counts)
        };
        self.news.notify_all();
        if counts {
            (self.changed)();
        }
        reached
    }
}

#[cfg(test)]
mod tests;
