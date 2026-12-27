//! The debug server's pages, with made-up servers: none of them asks anybody anything.

use super::*;
use crate::test_visit::saved::NoServer;

fn open(sample: Sample) -> Visit<NoServer> {
    let start = Start {
        opens: Opens::Address,
        sample: Some(sample),
    };
    let mut visit = Visit::of(SignInPage::new(start), NoServer);
    visit.is_slow = true;
    visit.enter_as(on_this_xbox(saved("https://example.com")));
    visit
}

/// It asks no server, and the host for nothing but the picture of a code.
fn is_quiet(visit: &Visit<NoServer>) -> bool {
    let is_harmless = |request: &Request| {
        matches!(
            request,
            Request::Page { .. }
                | Request::BackButton { shown: true }
                | Request::FocusPage
                | Request::FocusedField { .. }
                | Request::QrCode { .. }
                | Request::Consent { .. }
        )
    };
    visit.waiting.is_empty() && visit.waits.is_empty() && visit.asked.iter().all(is_harmless)
}

#[test]
fn an_address_goes_on_as_if_it_were_a_server() {
    let mut visit = open(Sample::Address);
    assert_eq!(visit.title(), "Connect to your server");
    assert!(is_quiet(&visit));
    visit.type_in("silo.example");
    visit.press("Connect");
    let server = Request::UseServer {
        address: "https://silo.example".into(),
        new: Some(NewServer {
            name: Some("Example server".into()),
            id: None,
        }),
        allows_http: false,
    };
    assert_eq!(visit.asked.last(), Some(&server));
    assert!(visit.waiting.is_empty());
}

#[test]
fn one_has_the_question_and_one_the_servers_nearby() {
    let visit = open(Sample::Consent);
    assert!(is_quiet(&visit));
    assert_eq!(visit.field_text("server"), "http://192.0.2.10:8090");
    assert!(matches!(visit.asked.last(), Some(Request::Consent { .. })));

    let visit = open(Sample::Nearby);
    assert!(is_quiet(&visit));
    let rows = [
        "Living room, 192.0.2.10:8090",
        "Media room, 192.0.2.11:8090",
    ];
    assert_eq!(visit.lines()[5..], rows);
}

#[test]
fn the_code_is_a_made_up_one() {
    let visit = open(Sample::Code);
    assert!(is_quiet(&visit));
    assert_eq!(visit.title(), "Sign in to Example server");
    let code = visit.screen.content().code.as_ref().unwrap();
    assert_eq!(code.code, "K7Q2\u{2002}XMRT");
    assert_eq!(code.activate, "example.com/activate");
    assert_eq!(code.status, "Waiting for approval");
    assert!(visit.asked.iter().any(|request| matches!(
        request,
        Request::QrCode { text, .. } if text.0 == "https://example.com/activate?code=K7Q2XMRT"
    )));

    let visit = open(Sample::Expired);
    assert!(is_quiet(&visit));
    assert_eq!(
        visit.lines()[0],
        "! You were signed out of Example server. Sign in again."
    );
}

#[test]
fn the_password_is_always_wrong() {
    let mut visit = open(Sample::Password);
    assert!(is_quiet(&visit));
    assert_eq!(visit.field_text("username"), "");
    visit.press("Sign in");
    assert!(visit.has_line("Username is required"));
    visit.go_to("Username");
    visit.type_in("fox");
    visit.go_to("Password");
    visit.type_in("pw");
    visit.press("Sign in");
    assert!(visit.has_line("Incorrect username or password."));
    assert!(is_quiet(&visit));
}

#[test]
fn back_closes_it() {
    for sample in [Sample::Address, Sample::Code, Sample::Expired] {
        let mut visit = open(sample);
        visit.press_back();
        assert_eq!(visit.asked.last(), Some(&Request::GoBack));
        assert!(visit.waiting.is_empty());
    }
}
