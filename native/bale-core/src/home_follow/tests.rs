//! Home's subscription end to end, against a server on this machine that hands out tickets and speaks the events socket.
//! What it decides is tested in home_events/tests.rs.
#![allow(clippy::result_large_err)] // The tungstenite server callback requires this response type.

mod server;
mod ticket;

use std::sync::Mutex;
use std::sync::mpsc::Receiver;

use self::server::{EventsServer, Socket, session};
use super::*;

const PROFILE: &str = "profile-1";
const HELLO_DECLARED: &str = r#"{"type":"hello","schema_version":1,"connection_id":"01JC","available_channels":["user_state"],"required_action":"none"}"#;
const HELLO_OWED: &str = r#"{"type":"hello","schema_version":1,"connection_id":"01JC","available_channels":["user_state"],"required_action":"subscribe"}"#;
const SUBSCRIBED: &str = r#"{"type":"subscribed","channels":["user_state"]}"#;
const WAIT: Duration = Duration::from_secs(10);

/// Fast timings. A subscription is stable at once, so a 4001 or 4003 reconnects without waiting.
const FAST: Policy = Policy {
    backoff_base_ms: 50,
    backoff_max_ms: 200,
    retry_after_max_ms: 1_000,
    poll_ms: 60_000,
    debounce_ms: 30,
    mint_timeout_ms: 5_000,
    connect_timeout_ms: 5_000,
    subscribe_timeout_ms: 5_000,
    stable_ms: 0,
    lifetime_grace_ms: 1_000,
};

fn changed(profile: &str) -> String {
    format!(
        r#"{{"type":"event","channel":"user_state","event":"user_state.changed","event_id":"01J","timestamp":"2026-11-19T23:42:54Z","data":{{"profile_id":"{profile}","content_id":"episode-1","series_id":"series-1","change":"progress","playback_stopped":true}}}}"#
    )
}

/// What a subscription said.
struct Heard {
    outdated: Receiver<()>,
    notes: Arc<Mutex<Vec<String>>>,
}

impl Heard {
    fn outdated(&self) {
        self.outdated.recv_timeout(WAIT).expect("a read of Home");
    }

    fn nothing_for(&self, time: Duration) {
        assert!(self.outdated.recv_timeout(time).is_err());
    }

    fn has_note(&self, note: &str) -> bool {
        self.notes.lock().unwrap().iter().any(|said| said == note)
    }
}

fn follow(transport: impl Transport, policy: Policy) -> (Follow, Heard) {
    let (outdated, told) = mpsc::channel();
    let notes = Arc::new(Mutex::default());
    let heard = Heard {
        outdated: told,
        notes: Arc::clone(&notes),
    };
    let tell = move |told| match told {
        Told::Outdated => _ = outdated.send(()),
        Told::Note(note) => notes.lock().unwrap().push(note),
    };
    let follow = Follow::start_with(transport, PROFILE.to_owned(), policy, tell).unwrap();
    (follow, heard)
}

fn followed(events: &EventsServer) -> (Follow, Heard) {
    let server = Server {
        session: Arc::new(session(&events.base)),
        profile: PROFILE.to_owned(),
    };
    follow(server, FAST)
}

/// A subscription that is live, after its first read.
fn subscribed(events: &EventsServer, heard: &Heard) -> Socket {
    let mut socket = events.next();
    socket.send(SUBSCRIBED);
    heard.outdated();
    socket
}

#[test]
fn home_follows_the_socket_and_the_close_codes_say_whether_it_reconnects() {
    let events = EventsServer::start();
    let (_follow, heard) = followed(&events);

    let mut first = events.next();
    assert_eq!(first.target, "/api/v2/events/ws?channels=user_state");
    // The ticket is the only credential: no bearer, no profile, no cookie.
    assert_eq!(
        first.header("Sec-WebSocket-Protocol"),
        Some("silo.events.v2, silo.ticket.ticket-1")
    );
    for name in ["Authorization", "X-Profile-Id", "X-Profile-Token", "Cookie"] {
        assert_eq!(first.header(name), None);
    }
    first.send(HELLO_DECLARED);
    first.send(SUBSCRIBED);
    heard.outdated();

    first.send(&changed("profile-2"));
    first.send(&changed(PROFILE));
    heard.outdated();
    heard.nothing_for(Duration::from_millis(300));

    // Its lifetime ended: a new ticket and a new socket at once, and the new subscription reads again.
    first.close(4003);
    let mut second = events.next();
    assert_eq!(
        second.header("Sec-WebSocket-Protocol"),
        Some("silo.events.v2, silo.ticket.ticket-2")
    );
    second.send(HELLO_OWED);
    assert_eq!(second.read_text(), crate::home_events::SUBSCRIBE);
    second.send(SUBSCRIBED);
    heard.outdated();

    // A credential that isn't valid is final, after one last read.
    second.close(4002);
    heard.outdated();
    heard.nothing_for(Duration::from_millis(500));
    assert!(events.none_waits());
    assert_eq!(events.mints(), 2);
    assert!(heard.has_note("closed (4003 lifetime_ended)"));
    assert!(heard.has_note("stopped: credential invalid"));
    let notes = heard.notes.lock().unwrap();
    assert!(
        notes
            .iter()
            .all(|note| !note.contains("ticket-") && !note.contains(PROFILE))
    );
}

#[test]
fn an_access_change_reads_again_and_reconnects_and_other_ends_back_off() {
    let events = EventsServer::start();
    let (_follow, heard) = followed(&events);
    let mut first = subscribed(&events, &heard);
    // The frame comes first, then the close.
    first.send(r#"{"type":"access_changed"}"#);
    first.close(4001);
    let mut second = events.next();
    heard.outdated();
    assert_eq!(
        second.header("Sec-WebSocket-Protocol"),
        Some("silo.events.v2, silo.ticket.ticket-2")
    );

    // The server could not check the credential: the same one after the backoff.
    second.send(SUBSCRIBED);
    heard.outdated();
    second.close(4004);
    let third = events.next();
    assert_eq!(events.mints(), 3);
    // A connection that is lost, without a close frame.
    drop(third);
    let _fourth = events.next();
    assert_eq!(events.mints(), 4);
}

#[test]
fn ending_it_closes_the_socket_as_going_away_and_nothing_more_is_read() {
    let events = EventsServer::start();
    let (follow, heard) = followed(&events);
    let mut first = subscribed(&events, &heard);
    drop(follow);
    assert_eq!(first.closed_with(), Some(1001));
    heard.nothing_for(Duration::from_millis(300));
    assert!(events.none_waits());
}

/// A server that hands out no tickets.
struct Refusing {
    mint: fn() -> Mint,
    mints: Arc<AtomicBool>,
}

impl Transport for Refusing {
    fn mint(&self, _: &Stop) -> Mint {
        assert!(!self.mints.swap(true, Ordering::AcqRel), "a second ticket");
        (self.mint)()
    }

    fn connect(
        &self,
        _: &str,
        _: Vec<String>,
        _: impl FnMut(events_socket::Event<'_>) + Send + 'static,
    ) -> io::Result<EventsSocket> {
        Err(io::ErrorKind::NotFound.into())
    }
}

#[test]
fn without_an_events_socket_home_is_read_on_a_timer() {
    let mints = Arc::new(AtomicBool::new(false));
    let refusing = Refusing {
        mint: || Mint {
            status: Some(404),
            ..Mint::default()
        },
        mints: Arc::clone(&mints),
    };
    let policy = Policy {
        poll_ms: 150,
        ..FAST
    };
    let (_follow, heard) = follow(refusing, policy);
    heard.outdated();
    heard.outdated();
    assert!(mints.load(Ordering::Acquire));
    assert!(heard.has_note("stopped: no events socket (404)"));
    assert!(heard.has_note("poll"));
}

#[test]
fn an_error_ends_it_alone() {
    let refusing = Refusing {
        mint: || panic!("on purpose"),
        mints: Arc::default(),
    };
    // Without a second ticket: its backoff is longer than the test.
    let policy = Policy {
        backoff_base_ms: 60_000,
        backoff_max_ms: 60_000,
        poll_ms: 150,
        ..FAST
    };
    let (_follow, heard) = follow(refusing, policy);
    heard.outdated();
    assert!(heard.has_note("ticket failed (no answer)"));
}

#[test]
fn a_number_that_is_no_status_or_close_code_is_no_answer() {
    assert_eq!([0, 99, 1000, 70_000, -5].map(http_status), [None; 5]);
    assert_eq!(
        [100, 404, 999].map(http_status),
        [Some(100), Some(404), Some(999)]
    );
    assert_eq!([0, 999, 5000, 70_000, -5].map(close_code), [None; 5]);
    assert_eq!([1000, 4999].map(close_code), [Some(1000), Some(4999)]);
}

#[test]
fn the_socket_is_below_the_servers_address_without_its_user() {
    let path = crate::home_events::PATH;
    for (server, url) in [
        (
            "http://silo.example.com:8096",
            "ws://silo.example.com:8096/api/v2/events/ws?channels=user_state",
        ),
        (
            "https://silo.example.com",
            "wss://silo.example.com/api/v2/events/ws?channels=user_state",
        ),
        (
            "https://silo.example.com:8443/silo",
            "wss://silo.example.com:8443/silo/api/v2/events/ws?channels=user_state",
        ),
        (
            "https://user:secret@silo.example.com/",
            "wss://silo.example.com/api/v2/events/ws?channels=user_state",
        ),
    ] {
        assert_eq!(endpoint(server, path).as_deref(), Some(url));
    }
    assert_eq!(endpoint("silo.example.com", path), None);
}
