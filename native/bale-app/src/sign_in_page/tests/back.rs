//! Back, from the innermost thing outwards.

use super::*;

#[test]
fn the_keyboard_goes_first() {
    let mut visit = enter();
    visit.press("media.example.com");
    visit.step(Event::Field(Notice::Keyboard {
        shown: true,
        by_controller: true,
    }));
    let count = visit.asked.len();
    visit.press_back();
    assert!(!visit.is_keyboard_up);
    assert!(visit.since(count).is_empty());
    visit.step(Event::Field(Notice::Keyboard {
        shown: false,
        by_controller: true,
    }));
    visit.press_back();
    assert_eq!(visit.since(count), [&Request::LeaveApp]);
}

#[test]
fn it_stops_a_server_that_is_being_asked() {
    let mut visit = enter();
    visit.is_slow = true;
    visit.type_in("silo.example");
    visit.press("Connect");
    let count = visit.asked.len();
    visit.press_back();
    assert!(visit.waiting.is_empty());
    assert_eq!(visit.lines()[3], "Connect | Advanced");
    assert_eq!(visit.screen.focused(), "Connect");
    // No error, no question, no further address, and the page stays.
    assert_eq!(visit.since(count), [&FOCUS]);
    visit.press_back();
    assert_eq!(visit.asked.last(), Some(&Request::LeaveApp));
}

#[test]
fn an_answer_that_comes_too_late_changes_nothing() {
    let mut visit = enter();
    visit.is_slow = true;
    visit.type_in("silo.example");
    visit.press("Connect");
    let call = visit.waiting.remove(0);
    visit.press_back();
    let count = visit.asked.len();
    let lines = visit.lines();
    let answer = Ok(Answer::Setup(SetupAnswer {
        contract: Contract::V2,
        outcome: ready(None),
    }));
    visit.step(Event::Answered { call, answer });
    assert!(visit.waiting.is_empty() && visit.since(count).is_empty());
    assert_eq!(visit.lines(), lines);
}

#[test]
fn an_address_that_adds_a_server_leads_back() {
    let mut visit = before(Opens::Address, Silo::default());
    let mut attach = on_this_xbox(SavedServerState::default());
    attach.can_go_back = true;
    visit.enter_as(attach);
    assert!(visit.shows_back());
    visit.press_back();
    assert_eq!(visit.asked.last(), Some(&Request::GoBack));
}

#[test]
fn a_sign_in_from_the_accounts_leads_back_to_them() {
    let mut visit = before(Opens::Account, Silo::default());
    visit.open_login(true);
    assert!(visit.shows_back());
    visit.press_back();
    assert_eq!(visit.asked.last(), Some(&Request::GoBack));
}

#[test]
fn any_other_sign_in_is_the_first_page() {
    for opens in [Opens::Login, Opens::Expired] {
        let mut visit = before(opens, Silo::default());
        visit.open_login(true);
        assert!(!visit.shows_back());
        visit.press_back();
        assert_eq!(visit.asked.last(), Some(&Request::LeaveApp));
    }
}

#[test]
fn it_goes_from_the_password_to_the_code() {
    let mut visit = password_form(Silo::default());
    assert!(visit.shows_back());
    visit.fill_in_login();
    let count = visit.asked.len();
    visit.press_back();
    assert!(!visit.has_line("[Username or email]"));
    assert_eq!(visit.screen.focused(), PASSWORD_BUTTON);
    assert!(!visit.shows_back());
    let leaves = |request: &Request| matches!(request, Request::LeaveApp | Request::GoBack);
    assert!(!visit.since(count).into_iter().any(leaves));
    // The username is still there the next time, the password isn't.
    visit.press(PASSWORD_BUTTON);
    assert_eq!(visit.field_text("username"), "fox");
    assert_eq!(visit.field_text("password"), "");
}

#[test]
fn a_password_page_without_a_code_behind_it_is_the_first() {
    let server = Silo {
        capability: (200, json!({ "state": "disabled" })),
        ..Silo::default()
    };
    let mut visit = sign_in(Opens::Login, server);
    assert!(visit.has_line("[Username or email]"));
    assert!(!visit.shows_back());
    visit.press_back();
    assert_eq!(visit.asked.last(), Some(&Request::LeaveApp));
}
