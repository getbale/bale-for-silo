//! Runs Home's subscription to watch state from other devices ([`HomeEvents`] decides what it does): asks for the tickets,
//! holds the socket, keeps the time, and says when Home is to be read again. One [`Follow`] is one showing of Home. Its
//! work is on a thread of its own, one thing at a time, and there is one attempt at a time: what an attempt that has ended
//! still answers is ignored.
//!
//! The notes for the log are fixed texts with codes and durations, never ids, addresses or tickets.

use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use crate::api::{ApiError, Stop};
use crate::api_session::ApiSession;
use crate::events_socket::{self, EventsSocket, Request};
use crate::events_ticket::{self, Mint};
use crate::home_events::{Action, HomeEvents, Policy};
use crate::page_calls::profile_of;

/// What a [`Follow`] says, on its own thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Told {
    /// Home is to be read again.
    Outdated,
    /// A line for the log.
    Note(String),
}

/// The subscription, until this is dropped.
pub struct Follow {
    inputs: Sender<Input>,
    ended: Arc<AtomicBool>,
}

impl Follow {
    /// Follows what changes for `profile` on the session's server.
    pub fn start(
        session: Arc<ApiSession>,
        profile: String,
        tell: impl Fn(Told) + Send + 'static,
    ) -> io::Result<Self> {
        let server = Server {
            session,
            profile: profile.clone(),
        };
        Self::start_with(server, profile, Policy::DEFAULT, tell)
    }

    fn start_with(
        transport: impl Transport,
        profile: String,
        policy: Policy,
        tell: impl Fn(Told) + Send + 'static,
    ) -> io::Result<Self> {
        let (inputs, received) = mpsc::channel();
        let ended = Arc::new(AtomicBool::new(false));
        let follower = Follower {
            transport: Arc::new(transport),
            machine: HomeEvents::new(),
            started: Instant::now(),
            attempt: None,
            inputs: inputs.clone(),
            ended: Arc::clone(&ended),
            tell,
        };
        std::thread::Builder::new()
            .name("bale-home-follow".into())
            .spawn(move || follower.run(&received, &profile, policy))?;
        Ok(Self { inputs, ended })
    }
}

impl Drop for Follow {
    fn drop(&mut self) {
        self.ended.store(true, Ordering::Release);
        // The thread may be gone already, after an error.
        _ = self.inputs.send(Input::End);
    }
}

// ---- The loop

/// What happened to an attempt, by its generation.
enum Input {
    Minted(u32, Mint),
    Opened(u32, Option<String>),
    ConnectFailed(u32, Option<u16>),
    Frame(u32, String),
    Closed(u32, Option<u16>),
    End,
}

/// A ticket's request, then its socket. Dropping it ends both; the socket says goodbye itself.
struct Attempt {
    generation: u32,
    stop: Arc<Stop>,
    socket: Option<EventsSocket>,
}

impl Drop for Attempt {
    fn drop(&mut self) {
        self.stop.stop();
    }
}

struct Follower<T, F> {
    transport: Arc<T>,
    machine: HomeEvents,
    started: Instant,
    attempt: Option<Attempt>,
    inputs: Sender<Input>,
    ended: Arc<AtomicBool>,
    tell: F,
}

impl<T: Transport, F: Fn(Told)> Follower<T, F> {
    fn run(mut self, inputs: &Receiver<Input>, profile: &str, policy: Policy) {
        let followed = catch_unwind(AssertUnwindSafe(|| self.follow(inputs, profile, policy)));
        if followed.is_err() {
            // Home goes on with its own reads.
            self.tell(Told::Note("stopped after an error".to_owned()));
        }
    }

    fn follow(&mut self, inputs: &Receiver<Input>, profile: &str, policy: Policy) {
        self.machine.start(self.now(), profile, policy);
        loop {
            self.carry_out();
            let input = match self.machine.next_deadline() {
                Some(at) => {
                    let left = u64::try_from(at - self.now()).unwrap_or_default();
                    inputs.recv_timeout(Duration::from_millis(left))
                }
                None => inputs.recv().map_err(RecvTimeoutError::from),
            };
            if self.ended.load(Ordering::Acquire) {
                return;
            }
            match input {
                Ok(input) => self.take(input),
                Err(RecvTimeoutError::Timeout) => self.machine.tick(self.now()),
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn now(&self) -> i64 {
        i64::try_from(self.started.elapsed().as_millis()).unwrap_or(i64::MAX)
    }

    fn take(&mut self, input: Input) {
        let now = self.now();
        let machine = &mut self.machine;
        match input {
            Input::Minted(generation, mint) => match &mint.ticket {
                Some(ticket) => machine.mint_succeeded(now, generation, ticket),
                None => machine.mint_failed(now, generation, mint.status, mint.retry_after_ms),
            },
            Input::Opened(generation, protocol) => {
                machine.opened(now, generation, protocol.as_deref());
            }
            Input::ConnectFailed(generation, status) => {
                machine.connect_failed(now, generation, status);
            }
            Input::Frame(generation, text) => machine.frame(now, generation, &text),
            Input::Closed(generation, code) => machine.closed(now, generation, code),
            Input::End => {}
        }
    }

    fn carry_out(&mut self) {
        let actions = self.machine.actions().to_vec();
        let notes = self.machine.notes().to_vec();
        self.machine.clear();
        for note in notes {
            self.tell(Told::Note(note));
        }
        for action in actions {
            match action {
                Action::Mint { generation } => self.mint(generation),
                Action::Connect {
                    generation,
                    path,
                    protocols,
                } => self.connect(generation, path, protocols),
                Action::Send { generation, text } => {
                    let attempt = self.attempt_of(generation);
                    if let Some(socket) = attempt.and_then(|attempt| attempt.socket.as_ref()) {
                        // One that has ended says so itself.
                        _ = socket.send(text.to_owned());
                    }
                }
                Action::Close { generation } => {
                    self.attempt.take_if(|held| held.generation == generation);
                }
                Action::Refresh => self.tell(Told::Outdated),
            }
        }
    }

    fn tell(&self, told: Told) {
        if !self.ended.load(Ordering::Acquire) {
            (self.tell)(told);
        }
    }

    fn attempt_of(&mut self, generation: u32) -> Option<&mut Attempt> {
        let attempt = self.attempt.as_mut();
        attempt.filter(|attempt| attempt.generation == generation)
    }

    /// On a thread of its own, so that the time goes on meanwhile. A new attempt ends whatever the last one still holds.
    fn mint(&mut self, generation: u32) {
        let stop = Arc::new(Stop::default());
        self.attempt = Some(Attempt {
            generation,
            stop: Arc::clone(&stop),
            socket: None,
        });
        let (transport, inputs) = (Arc::clone(&self.transport), self.inputs.clone());
        let ask = move || {
            let ask = AssertUnwindSafe(|| transport.mint(&stop));
            let mint = catch_unwind(ask).unwrap_or_default();
            _ = inputs.send(Input::Minted(generation, mint));
        };
        let thread = std::thread::Builder::new().name("bale-home-ticket".into());
        if thread.spawn(ask).is_err() {
            _ = self.inputs.send(Input::Minted(generation, Mint::default()));
        }
    }

    fn connect(&mut self, generation: u32, path: &str, protocols: Vec<String>) {
        let inputs = self.inputs.clone();
        let event = move |event: events_socket::Event<'_>| {
            use events_socket::Event;
            _ = inputs.send(match event {
                Event::Opened(protocol) => {
                    Input::Opened(generation, protocol.map(ToOwned::to_owned))
                }
                Event::Failed(status) => Input::ConnectFailed(generation, http_status(status)),
                Event::Text(text) => Input::Frame(generation, text.to_owned()),
                Event::Ended(code) => Input::Closed(generation, close_code(code)),
            });
        };
        match self.transport.connect(path, protocols, event) {
            Ok(socket) => {
                if let Some(attempt) = self.attempt_of(generation) {
                    attempt.socket = Some(socket);
                }
            }
            Err(_) => _ = self.inputs.send(Input::ConnectFailed(generation, None)),
        }
    }
}

fn http_status(status: i32) -> Option<u16> {
    let status = u16::try_from(status).ok()?;
    (100..1000).contains(&status).then_some(status)
}

fn close_code(code: i32) -> Option<u16> {
    let code = u16::try_from(code).ok()?;
    (1000..5000).contains(&code).then_some(code)
}

// ---- The server

/// How the subscription reaches the server.
trait Transport: Send + Sync + 'static {
    /// Asks for a ticket, and waits for the answer.
    fn mint(&self, stop: &Stop) -> Mint;

    /// Opens the socket at `path` below the server's address.
    fn connect(
        &self,
        path: &str,
        protocols: Vec<String>,
        event: impl FnMut(events_socket::Event<'_>) + Send + 'static,
    ) -> io::Result<EventsSocket>;
}

struct Server {
    session: Arc<ApiSession>,
    profile: String,
}

impl Transport for Server {
    /// The ticket is bound to the profile and its PIN's proof. Once another profile acts, there is none for the old one.
    fn mint(&self, stop: &Stop) -> Mint {
        let minted = self.session.with_login(stop, |api| {
            if profile_of(api).as_deref() == Some(&*self.profile) {
                events_ticket::mint(api)
            } else {
                Err(ApiError::Unreadable)
            }
        });
        match minted {
            Ok(mint) => mint,
            // The server refuses the renewed login too.
            Err(ApiError::Refused(refusal)) => Mint {
                status: Some(refusal.status),
                ..Mint::default()
            },
            Err(_) => Mint::default(),
        }
    }

    fn connect(
        &self,
        path: &str,
        protocols: Vec<String>,
        event: impl FnMut(events_socket::Event<'_>) + Send + 'static,
    ) -> io::Result<EventsSocket> {
        let url = endpoint(&self.session.server, path).ok_or(io::ErrorKind::InvalidInput)?;
        EventsSocket::start(Request { url, protocols }, event)
    }
}

/// `path` below the server's address, for a socket. Never with the address's user or password: the ticket is the socket's
/// only credential (HomeWatchStateRealtime.swift refuses an address with one).
fn endpoint(server: &str, path: &str) -> Option<String> {
    let (scheme, rest) = server.split_once("://")?;
    let scheme = match scheme {
        "http" => "ws",
        "https" => "wss",
        _ => return None,
    };
    let end = rest.find('/').unwrap_or(rest.len());
    let (host, base) = rest.split_at(end);
    let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
    Some(format!(
        "{scheme}://{host}{}/{path}",
        base.trim_end_matches('/')
    ))
}

#[cfg(test)]
mod tests;
