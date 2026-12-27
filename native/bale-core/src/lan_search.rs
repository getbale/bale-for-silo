//! The Silo servers on the network (LanServerDiscovery.kt): what announces itself is asked whether it is what it says, and
//! only then listed.
//!
//! One thread has all of it ([`policy`] says what to do and when), so a search ends whole: what is still on its way then
//! counts for nothing. Windows does the browsing ([`watcher`]).
//!
//! Neither addresses nor names of servers are for a log.

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use crate::api::{Api, Rules, Stop};
use crate::server_probe;

mod policy;
mod rules;
#[cfg(windows)]
mod watcher;

use policy::{Candidate, Policy, Step};

/// How long a server has for each of the two questions.
const PATIENCE: Rules = Rules {
    limit: Duration::from_secs(4),
    ..Rules::UNKNOWN_SERVER
};

/// A server on the network. Its name is what it says of itself.
#[derive(Clone, Debug, PartialEq)]
pub struct FoundServer {
    /// Which server it is, whatever its address.
    pub id: String,
    pub name: String,
    /// Without a slash at its end.
    pub address: String,
}

/// Something that announces itself, as Windows reports it. What isn't there, or is of another type, is None.
#[derive(Clone, Debug, Default)]
struct Device {
    /// Windows' own name for it.
    key: String,
    name: String,
    text: Option<Vec<String>>,
    addresses: Option<Vec<String>>,
    port: Option<u16>,
}

/// What is heard while browsing.
enum Heard {
    /// It is new, or something of it changed.
    Device(Device),
    Gone(String),
    /// Everything that was there at the start was reported.
    Enumerated,
    /// Windows gave up.
    Failed,
}

type Hear = Box<dyn Fn(Heard) + Send + Sync>;

/// Who browses. One browse at a time: after `stop` the one before says nothing that counts.
trait Browse {
    /// The error is for the log.
    fn start(&mut self, hear: Hear) -> Result<(), String>;
    fn stop(&mut self) -> Result<(), String>;
}

/// Asks a server who it is. None: it isn't what was announced, or doesn't answer.
type Ask = Arc<dyn Fn(&Candidate, &Stop) -> Option<FoundServer> + Send + Sync>;

/// What the owner hears, on the search's own thread.
pub enum Told {
    /// All of them, as they are now.
    Servers(Vec<FoundServer>),
    /// For the log.
    Note(String),
}

enum Message {
    /// From the browse with this number.
    Heard(u64, Heard),
    Answered {
        ticket: u64,
        server: Option<FoundServer>,
    },
    End,
}

/// A search. It ends when this is dropped, without waiting for anything.
pub struct LanSearch {
    messages: Sender<Message>,
}

impl Drop for LanSearch {
    fn drop(&mut self) {
        _ = self.messages.send(Message::End);
    }
}

impl LanSearch {
    #[cfg(windows)]
    pub fn start(tell: impl Fn(Told) + Send + 'static) -> std::io::Result<LanSearch> {
        let ask = |candidate: &Candidate, stop: &Stop| ask(candidate, &PATIENCE, stop);
        Self::run(watcher::Watcher::default, Arc::new(ask), tell)
    }

    /// `browser` is made on the search's thread, which alone has it.
    fn run<B: Browse>(
        browser: impl FnOnce() -> B + Send + 'static,
        ask: Ask,
        tell: impl Fn(Told) + Send + 'static,
    ) -> std::io::Result<LanSearch> {
        let (messages, inbox) = mpsc::channel();
        let mut search = Search {
            messages: messages.clone(),
            browse: 0,
            asked: HashMap::new(),
            ask,
            tell: Box::new(tell),
        };
        let run = move || {
            let mut browser = browser();
            let mut policy = Policy::new(Instant::now());
            loop {
                for step in policy.take_steps() {
                    search.carry_out(&mut browser, &mut policy, step);
                }
                if policy.has_steps() {
                    continue;
                }
                let left = policy.wakes_at().saturating_duration_since(Instant::now());
                match inbox.recv_timeout(left) {
                    Ok(Message::Heard(browse, heard)) if browse == search.browse => {
                        policy.hear(heard, Instant::now());
                    }
                    Ok(Message::Heard(..)) => {}
                    Ok(Message::Answered { ticket, server }) => {
                        search.asked.remove(&ticket);
                        policy.answered(ticket, server, Instant::now());
                    }
                    Err(RecvTimeoutError::Timeout) => policy.time_passed(Instant::now()),
                    Ok(Message::End) | Err(RecvTimeoutError::Disconnected) => break,
                }
            }
            search.end(&mut browser);
        };
        let thread = std::thread::Builder::new().name("bale-lan-search".into());
        thread.spawn(run)?;
        Ok(LanSearch { messages })
    }
}

/// What the thread has beside the browser.
struct Search {
    messages: Sender<Message>,
    /// Counts the browses: what an earlier one still says counts for nothing.
    browse: u64,
    /// Ends the questions that are on their way.
    asked: HashMap<u64, Arc<Stop>>,
    ask: Ask,
    tell: Box<dyn Fn(Told) + Send>,
}

impl Search {
    fn note(&self, text: impl Into<String>) {
        (self.tell)(Told::Note(text.into()));
    }

    fn carry_out(&mut self, browser: &mut impl Browse, policy: &mut Policy, step: Step) {
        match step {
            Step::Browse => match self.start(browser) {
                Ok(()) => self.note("LAN browse started service=silo"),
                Err(why) => {
                    self.note(format!("LAN browse unavailable {why}"));
                    policy.browse_failed(Instant::now());
                }
            },
            Step::StopBrowsing => self.stop(browser),
            Step::Ask(candidate) => self.ask(candidate),
            Step::Drop(ticket) => {
                if let Some(stop) = self.asked.get(&ticket) {
                    stop.stop();
                }
            }
            Step::Publish(servers) => (self.tell)(Told::Servers(servers)),
            Step::Note(text) => self.note(text),
        }
    }

    fn start(&mut self, browser: &mut impl Browse) -> Result<(), String> {
        self.browse += 1;
        let (browse, messages) = (self.browse, self.messages.clone());
        browser.start(Box::new(move |heard| {
            _ = messages.send(Message::Heard(browse, heard));
        }))
    }

    fn stop(&mut self, browser: &mut impl Browse) {
        self.browse += 1;
        if let Err(why) = browser.stop() {
            self.note(format!("LAN browse stop unavailable {why}"));
        }
    }

    /// On a thread of its own, which waits for the server.
    fn ask(&mut self, candidate: Candidate) {
        let ticket = candidate.ticket;
        let stop = Arc::<Stop>::default();
        self.asked.insert(ticket, stop.clone());
        let (ask, messages) = (self.ask.clone(), self.messages.clone());
        let run = move || {
            let answer = catch_unwind(AssertUnwindSafe(|| ask(&candidate, &stop)));
            // Always, because it counts against how many are asked at once.
            let server = answer.unwrap_or(None);
            _ = messages.send(Message::Answered { ticket, server });
        };
        let thread = std::thread::Builder::new().name("bale-lan-probe".into());
        if thread.spawn(run).is_err() {
            let server = None;
            _ = self.messages.send(Message::Answered { ticket, server });
        }
    }

    fn end(&mut self, browser: &mut impl Browse) {
        for stop in self.asked.values() {
            stop.stop();
        }
        self.stop(browser);
        self.note("LAN browse stopped; visit discarded");
    }
}

/// Asks one address after the other, until one has the identity that was announced. Nobody chose this server yet, so it
/// doesn't hear who asks.
fn ask(candidate: &Candidate, patience: &Rules, stop: &Stop) -> Option<FoundServer> {
    let headers = server_probe::uncached();
    for origin in &candidate.origins {
        let api = Api {
            server: origin,
            headers: &headers,
            stop,
        };
        // An error means that the search ended.
        let identity = server_probe::identity(api, patience).ok()?;
        if identity.as_deref().map(str::trim) != Some(&candidate.id) {
            continue;
        }
        let name = server_probe::name(api, patience).ok()?;
        let given = [name.as_deref().map(str::trim), Some(&*candidate.name)];
        let name = given
            .into_iter()
            .flatten()
            .find(|name| !name.trim().is_empty());
        return Some(FoundServer {
            id: candidate.id.clone(),
            name: name.unwrap_or("Silo").to_owned(),
            address: origin.clone(),
        });
    }
    None
}

#[cfg(test)]
mod tests;
