//! The ticket as Home asks for it: as its profile, and never a second time for the same login.

use super::server::session_of;
use super::*;
use crate::test_http::{Reply, Request as Asked, TestServer};

const TICKET: &str =
    r#"{"ticket":"t-1","expires_in":30,"max_connection_seconds":300,"protocol":"silo.events.v2"}"#;

fn answer(status: u16, body: &str) -> Reply {
    Reply::Full {
        status,
        headers: Vec::new(),
        body: body.as_bytes().to_vec(),
    }
}

fn header<'a>(request: &'a Asked, name: &str) -> Option<&'a str> {
    let mut headers = request.headers.iter();
    let found = headers.find(|(known, _)| known.eq_ignore_ascii_case(name))?;
    Some(&found.1)
}

/// The mint for [`PROFILE`] of a session whose viewer may have another one.
fn mint(session: ApiSession) -> Mint {
    let server = Server {
        session: Arc::new(session),
        profile: PROFILE.to_owned(),
    };
    server.mint(&Stop::default())
}

fn is_no_answer(mint: &Mint) -> bool {
    mint.ticket.is_none() && mint.status.is_none() && mint.retry_after_ms.is_none()
}

#[test]
fn it_is_asked_for_as_the_profile_with_its_proof() {
    let server = TestServer::start(|_| answer(200, TICKET));
    let mint = mint(session(&server.base));
    let ticket = mint.ticket.unwrap();
    assert_eq!(ticket.ticket.as_deref(), Some("t-1"));
    assert_eq!(ticket.expires_in, Some(30));
    assert_eq!(ticket.max_connection_seconds, Some(300));
    assert_eq!(ticket.protocol.as_deref(), Some("silo.events.v2"));
    let requests = server.requests();
    let [request] = &*requests else {
        panic!("{} requests", requests.len());
    };
    assert_eq!(
        (&*request.method, &*request.target),
        ("POST", "/api/v2/events/ws-ticket")
    );
    assert!(request.body.is_empty());
    assert_eq!(header(request, "Authorization"), Some("Bearer old"));
    assert_eq!(header(request, "X-Profile-Id"), Some(PROFILE));
    assert_eq!(header(request, "X-Profile-Token"), Some("pin-proof"));
}

#[test]
fn a_refusal_is_handed_on_with_its_wait_after_one_request() {
    let server = TestServer::start(|_| Reply::Full {
        status: 503,
        headers: vec![("Retry-After".to_owned(), "5".to_owned())],
        body: b"{}".to_vec(),
    });
    let refused = mint(session(&server.base));
    assert!(refused.ticket.is_none());
    assert_eq!(
        (refused.status, refused.retry_after_ms),
        (Some(503), Some(5_000))
    );
    assert_eq!(server.requests().len(), 1);
}

#[test]
fn a_lost_connection_and_an_unreadable_answer_are_no_answer() {
    let lost = TestServer::start(|_| Reply::Drop);
    assert!(is_no_answer(&mint(session(&lost.base))));
    let unreadable = TestServer::start(|_| answer(200, "<html>"));
    assert!(is_no_answer(&mint(session(&unreadable.base))));
    for server in [lost, unreadable] {
        assert_eq!(server.requests().len(), 1);
    }
}

#[test]
fn a_profile_that_no_longer_acts_gets_none() {
    let server = TestServer::start(|_| answer(200, TICKET));
    assert!(is_no_answer(&mint(session_of(
        &server.base,
        "profile-2",
        None
    ))));
    assert!(server.requests().is_empty());

    // It was switched while the login was being renewed.
    let server = TestServer::start(|_| answer(401, "{}"));
    let switched = session_of(&server.base, PROFILE, Some("profile-2"));
    assert!(is_no_answer(&mint(switched)));
    assert_eq!(server.requests().len(), 1);
}

#[test]
fn a_refused_login_is_renewed_once() {
    let bearers = |server: &TestServer| -> Vec<String> {
        let requests = server.requests();
        let bearers = requests.iter().map(|asked| header(asked, "Authorization"));
        bearers.map(|bearer| bearer.unwrap().to_owned()).collect()
    };
    let server = TestServer::start(|asked| match header(asked, "Authorization") {
        Some("Bearer new") => answer(200, TICKET),
        _ => answer(401, "{}"),
    });
    assert!(mint(session(&server.base)).ticket.is_some());
    assert_eq!(bearers(&server), ["Bearer old", "Bearer new"]);

    let server = TestServer::start(|_| answer(401, "{}"));
    let refused = mint(session(&server.base));
    assert!(refused.ticket.is_none());
    assert_eq!(refused.status, Some(401));
    assert_eq!(bearers(&server), ["Bearer old", "Bearer new"]);
}

#[test]
fn ending_it_ends_the_request() {
    let (_release, held) = mpsc::channel();
    let held = Mutex::new(Some(held));
    let (asked, is_asked) = mpsc::channel();
    let server = TestServer::start(move |_| {
        _ = asked.send(());
        Reply::Held {
            headers: Vec::new(),
            body: b"{}".to_vec(),
            sent: 0,
            resume: held.lock().unwrap().take().expect("one request"),
        }
    });
    let stop = Stop::default();
    let asking = Server {
        session: Arc::new(session(&server.base)),
        profile: PROFILE.to_owned(),
    };
    std::thread::scope(|scope| {
        let mint = scope.spawn(|| asking.mint(&stop));
        is_asked.recv_timeout(WAIT).unwrap();
        stop.stop();
        assert!(is_no_answer(&mint.join().unwrap()));
    });
}

#[test]
fn its_text_does_not_show_it() {
    let ticket = crate::home_events::Ticket {
        ticket: Some("secret".to_owned()),
        ..Default::default()
    };
    assert!(!format!("{ticket:?}").contains("secret"));
}
