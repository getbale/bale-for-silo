//! Servers on the network, which come and go while the form is on screen.

use super::*;

const FIRST: (&str, &str, &str) = ("first", "Living room", "https://first.example/");
const SECOND: (&str, &str, &str) = ("second", "Media room", "http://second.example:8090");
const THIRD: (&str, &str, &str) = ("third", "Attic", "https://third.example");

const FIRST_ROW: &str = "Living room, first.example";
const SECOND_ROW: &str = "Media room, second.example:8090";

#[test]
fn they_stand_below_the_buttons() {
    let mut visit = enter();
    visit.found(&[FIRST, SECOND, THIRD]);
    let rows = ["FOUND NEARBY", FIRST_ROW, SECOND_ROW];
    assert_eq!(visit.lines()[4..], rows);
    // Focus stays where it is.
    assert_eq!(visit.screen.focused(), "media.example.com");
    visit.found(&[]);
    assert_eq!(visit.lines().len(), 4);
}

#[test]
fn focus_follows_its_server() {
    let mut visit = enter();
    visit.found(&[FIRST, SECOND]);
    visit.go_to("Media room");
    visit.found(&[SECOND]);
    assert_eq!(visit.screen.focused(), SECOND_ROW);
    visit.found(&[THIRD, SECOND]);
    assert_eq!(visit.screen.focused(), SECOND_ROW);
    visit.found(&[FIRST, THIRD]);
    assert_eq!(visit.screen.focused(), "Connect");
}

#[test]
fn one_is_asked_like_an_address_that_was_typed() {
    let mut visit = enter();
    visit.is_slow = true;
    visit.found(&[FIRST, SECOND]);
    visit.press("Living room");
    assert_eq!(visit.field_text("server"), "https://first.example");
    assert_eq!(visit.on_their_way(), ["server setup"]);
    assert_eq!(visit.waiting[0].server, "https://first.example");
    visit.says(Contract::Connection, Outcome::Unreachable { detail: None });
    assert!(visit.has_line("Could not reach a Silo server at that address."));
}

/// The second one was found to be a server, and has no encryption.
fn asked_about_the_second() -> Visit {
    let mut visit = enter();
    visit.is_slow = true;
    visit.found(&[FIRST, SECOND]);
    visit.press("Media room");
    visit.says(Contract::V2, ready(None));
    visit.reply(Answer::Name(None));
    assert!(matches!(visit.asked.last(), Some(Request::Consent { .. })));
    visit
}

#[test]
fn focus_comes_back_to_it_after_the_question() {
    let mut visit = asked_about_the_second();
    visit.answer_question(Told::Dismissed);
    assert_eq!(visit.screen.focused(), SECOND_ROW);

    let mut visit = asked_about_the_second();
    visit.step(Event::HostFocus(false));
    visit.found(&[FIRST]);
    visit.told(Told::Dismissed);
    assert_eq!(visit.screen.focused(), "Connect");
}

#[test]
fn nobody_looks_for_them_on_another_page() {
    let mut visit = login();
    assert!(!visit.asked.contains(&Request::FindServers { on: true }));
    visit.press("Change server");
    assert!(visit.asked.contains(&Request::FindServers { on: true }));
    visit.found(&[FIRST]);
    assert!(visit.has_line(FIRST_ROW));

    let mut visit = login();
    visit.found(&[FIRST]);
    visit.press("Change server");
    assert!(!visit.has_line("FOUND NEARBY"));
}

#[test]
fn they_are_looked_for_again_on_every_visit() {
    let mut visit = enter();
    visit.found(&[FIRST]);
    visit.leave();
    let count = visit.asked.len();
    visit.enter_as(on_this_xbox(SavedServerState::default()));
    assert_eq!(visit.since(count)[0], &Request::FindServers { on: true });
    assert!(!visit.has_line("FOUND NEARBY"));
}
