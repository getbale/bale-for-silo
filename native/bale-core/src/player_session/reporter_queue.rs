//! One thread does what a viewer's sessions want of the reporter, one after the other and in the order it was asked:
//! a place never overtakes a post or a stop. Between them it reports the place of the play every ten seconds.

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{Value, json};

use super::asks::{Answer, Asks, json};
use super::connection::Patience;
use super::ended;
use super::error::SessionError;
use super::journal::Place;
use super::reporter::Reporter;
use crate::api::Stop;

/// How long the server has to take a place that is posted at once. A player that skips doesn't wait for it, but the
/// next place does.
const POST_TIME: Duration = Duration::from_secs(2);

#[derive(Debug, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum Job {
    Attach {
        session: String,
        #[serde(flatten)]
        place: Place,
    },
    /// Where the play is, every second.
    Place {
        session: String,
        #[serde(flatten)]
        place: Place,
    },
    /// Tells the server now, because the viewer moved the play.
    Post {
        session: String,
        #[serde(flatten)]
        place: Place,
    },
    /// Reports the play every ten seconds. The answer comes when the server ended the session, or lost it.
    Watch {
        session: String,
        /// The player starts a new session for a lost one. Without it, reports go on.
        renews: bool,
    },
    Abandon {
        session: String,
    },
    Stop {
        session: String,
        #[serde(flatten)]
        place: Place,
    },
    /// Sends the stops that are left from before.
    Replay {},
}

struct Asked {
    number: u64,
    job: Job,
    stop: Arc<Stop>,
}

struct Watch {
    number: u64,
    session: String,
    renews: bool,
    next: Instant,
    stop: Arc<Stop>,
}

/// The number of each session's newest post. Older ones that still wait are skipped.
type NewestPosts = Arc<Mutex<HashMap<String, u64>>>;

pub struct ReporterQueue {
    jobs: Sender<Asked>,
    newest: NewestPosts,
}

struct Worker {
    reporter: Reporter,
    interval: Duration,
    asks: Arc<Asks>,
    newest: NewestPosts,
    watches: Vec<Watch>,
}

impl ReporterQueue {
    /// It ends with this queue, after what was asked until then.
    pub fn start(reporter: Reporter, interval: Duration, asks: Arc<Asks>) -> std::io::Result<Self> {
        let (jobs, asked) = channel();
        let newest = NewestPosts::default();
        let worker = Worker {
            reporter,
            interval,
            asks,
            newest: newest.clone(),
            watches: Vec::new(),
        };
        std::thread::Builder::new()
            .name("bale-sessions".into())
            .spawn(move || worker.run(&asked))?;
        Ok(ReporterQueue { jobs, newest })
    }

    /// `number` must have begun. Never waits.
    pub fn ask(&self, number: u64, job: Job, stop: Arc<Stop>) {
        if let Job::Post { session, .. } = &job {
            let mut newest = self.newest.lock().unwrap_or_else(PoisonError::into_inner);
            newest.insert(session.clone(), number);
        }
        let _ = self.jobs.send(Asked { number, job, stop });
    }
}

impl Worker {
    fn run(mut self, asked: &Receiver<Asked>) {
        loop {
            let next = self.watches.iter().map(|watch| watch.next).min();
            let asked = match next {
                None => asked.recv().map_err(|_| RecvTimeoutError::Disconnected),
                Some(next) => asked.recv_timeout(next.saturating_duration_since(Instant::now())),
            };
            match asked {
                Ok(asked) => self.job(asked),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            self.report_due();
        }
        for watch in self.watches {
            self.asks.answer(watch.number, Err(SessionError::STOPPED));
        }
    }

    fn job(&mut self, asked: Asked) {
        let Asked { number, job, stop } = asked;
        let job = match job {
            Job::Watch { session, renews } => {
                self.watches.push(Watch {
                    number,
                    session,
                    renews,
                    next: Instant::now() + self.interval,
                    stop,
                });
                return;
            }
            job => job,
        };
        let run = AssertUnwindSafe(|| self.done(number, job, stop));
        let answer = catch_unwind(run).unwrap_or(Err(SessionError::Broken("a report panicked")));
        self.asks.answer(number, answer);
    }

    fn done(&mut self, number: u64, job: Job, stop: Arc<Stop>) -> Answer {
        // A stop that nobody waits for anymore still goes into the journal.
        if stop.is_stopped() && !matches!(job, Job::Stop { .. }) {
            return Err(SessionError::STOPPED);
        }
        let mut patience = Patience { stop, until: None };
        let reporter = &mut self.reporter;
        match job {
            Job::Attach { session, place } => reporter.attach(&session, place)?,
            Job::Place { session, place } => reporter.record(&session, place)?,
            Job::Post { session, place } => {
                if is_newest(&self.newest, &session, number) {
                    patience.until = Some(Instant::now() + POST_TIME);
                    reporter.report(&session, place, &patience)?;
                }
            }
            Job::Abandon { session } => reporter.abandon(&session)?,
            Job::Stop { session, place } => reporter.stop(&session, place, &patience)?,
            Job::Replay {} => return json(&reporter.replay(&patience)?),
            Job::Watch { .. } => {}
        }
        json(&())
    }

    fn report_due(&mut self) {
        let mut watches = std::mem::take(&mut self.watches);
        watches.retain_mut(|watch| {
            if watch.stop.is_stopped() {
                self.asks.answer(watch.number, Err(SessionError::STOPPED));
                return false;
            }
            if watch.next > Instant::now() {
                return true;
            }
            let over = self.report(watch);
            watch.next = Instant::now() + self.interval;
            match over {
                None => true,
                Some(answer) => {
                    self.asks.answer(watch.number, answer);
                    false
                }
            }
        });
        self.watches = watches;
    }

    /// What the watch's owner hears, if it is over.
    fn report(&mut self, watch: &Watch) -> Option<Answer> {
        let patience = Patience {
            stop: watch.stop.clone(),
            until: None,
        };
        let run = AssertUnwindSafe(|| self.reporter.report_if_due(&watch.session, &patience));
        let result = catch_unwind(run).unwrap_or(Err(SessionError::Broken("a report panicked")));
        let error = result.err()?;
        // The next report brings the place that this one couldn't.
        if !error.may_pass() {
            return Some(Err(error));
        }
        if let Some(end) = ended::server_end(&error) {
            return Some(json(&json!({ "end": end.name() })));
        }
        let is_over = watch.renews && ended::is_lost(&error);
        is_over.then(|| json(&json!({ "end": Value::Null })))
    }
}

fn is_newest(newest: &NewestPosts, session: &str, number: u64) -> bool {
    let mut newest = newest.lock().unwrap_or_else(PoisonError::into_inner);
    let is_newest = newest.get(session) == Some(&number);
    if is_newest {
        newest.remove(session);
    }
    is_newest
}
