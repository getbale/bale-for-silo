//! Nothing goes to a server without encryption before the viewer agreed to that.

use super::*;

const ADDRESS: &str = "http://silo.example:8090";

fn question(host: &str) -> Request {
    Request::Consent {
        title: "Connect without encryption?",
        text: format!(
            "Your password and what you watch will be sent unencrypted to {host}. Only do this on a network you trust."
        ),
        accept: "Connect",
        decline: "Cancel",
    }
}

/// A server was found at an address without encryption.
fn asked() -> Visit {
    let mut visit = enter();
    visit.is_slow = true;
    visit.type_in(ADDRESS);
    visit.press("Connect");
    visit.says(Contract::V2, ready(None));
    visit.reply(Answer::Name(None));
    visit
}

/// Bale starts with an open server that nobody agreed to use without encryption, as one from an older version.
fn unapproved() -> Visit {
    let mut visit = before(Opens::Login, Silo::default());
    let base = visit.server.base.clone();
    visit.enter_as(on_this_xbox(saved(&base)));
    visit
}

#[test]
fn the_question_names_the_host() {
    let visit = asked();
    assert_eq!(visit.asked.last(), Some(&question("silo.example:8090")));
}

#[test]
fn a_viewer_who_agrees_gets_the_server() {
    let mut visit = asked();
    visit.answer_question(Told::Confirmed);
    let server = Request::UseServer {
        address: ADDRESS.into(),
        new: Some(NewServer::default()),
        allows_http: true,
    };
    assert_eq!(visit.asked.last(), Some(&server));
    assert!(visit.waiting.is_empty());
    visit.is_ready(ADDRESS, None);
    assert_eq!(visit.title(), "Sign in to silo.example:8090");
}

#[test]
fn a_viewer_who_doesnt_stays_on_the_button() {
    let mut visit = asked();
    visit.told(Told::RestoreFocus);
    assert_eq!(visit.screen.focused(), "Connect");
    let count = visit.asked.len();
    visit.told(Told::Dismissed);
    assert_eq!(visit.screen.focused(), "Connect");
    assert_eq!(visit.since(count), [&FOCUS]);
    assert_eq!(visit.field_text("server"), ADDRESS);
    // It can be asked again.
    visit.press("Connect");
    assert_eq!(visit.on_their_way(), ["server setup"]);
}

#[test]
fn nothing_else_happens_while_it_is_asked() {
    let mut visit = asked();
    let count = visit.asked.len();
    visit.press("Connect");
    visit.press("Advanced");
    assert!(visit.waiting.is_empty() && visit.since(count).is_empty());
    assert!(!visit.has_line("Auto* | HTTPS | HTTP"));
}

#[test]
fn a_server_with_consent_isnt_asked_about_again() {
    let mut visit = before(Opens::Address, Silo::default());
    let state = approve_http(SavedServerState::default(), ADDRESS);
    visit.enter_as(on_this_xbox(state));
    visit.is_slow = true;
    visit.type_in(ADDRESS);
    visit.press("Connect");
    visit.says(Contract::V2, ready(None));
    visit.reply(Answer::Name(None));
    let last = visit.asked.last();
    let expected = matches!(
        last,
        Some(Request::UseServer {
            allows_http: false,
            ..
        })
    );
    assert!(expected, "{last:?}");
}

#[test]
fn consent_is_for_one_port_of_one_host() {
    let mut visit = before(Opens::Address, Silo::default());
    let state = approve_http(SavedServerState::default(), "http://silo.example:8091");
    visit.enter_as(on_this_xbox(state));
    visit.is_slow = true;
    visit.type_in(ADDRESS);
    visit.press("Connect");
    visit.says(Contract::V2, ready(None));
    visit.reply(Answer::Name(None));
    assert_eq!(visit.asked.last(), Some(&question("silo.example:8090")));
}

#[test]
fn a_saved_server_is_asked_about_before_anything_is_sent() {
    let mut visit = unapproved();
    let base = visit.server.base.clone();
    let host = base.strip_prefix("http://").unwrap();
    assert_eq!(visit.asked.last(), Some(&question(host)));
    assert_eq!(visit.field_text("server"), base);
    assert_eq!(visit.paths(), [""; 0]);

    visit.answer_question(Told::Confirmed);
    let server = Request::UseServer {
        address: base.clone(),
        new: None,
        allows_http: true,
    };
    assert_eq!(visit.asked.last(), Some(&server));
    assert_eq!(visit.paths(), [""; 0]);
    visit.is_ready(&base, Some("Cinema"));
    assert_eq!(visit.title(), "Sign in to Cinema");
}

#[test]
fn a_saved_server_without_consent_is_sent_nothing() {
    let mut visit = unapproved();
    // Never a field: the release of the button that closed the question could open the keyboard.
    visit.told(Told::RestoreFocus);
    visit.told(Told::Dismissed);
    assert_eq!(visit.screen.focused(), "Connect");
    visit.leave();
    assert_eq!(visit.paths(), [""; 0]);
    assert!(visit.waiting.is_empty());
}

#[test]
fn the_notice_about_a_login_that_ended_outlasts_the_question() {
    let mut visit = before(Opens::Expired, Silo::default());
    let base = visit.server.base.clone();
    visit.enter_as(on_this_xbox(saved(&base)));
    visit.answer_question(Told::Confirmed);
    visit.is_ready(&base, Some("Cinema"));
    assert_eq!(
        visit.lines()[0],
        "! You were signed out of Cinema. Sign in again."
    );
}
