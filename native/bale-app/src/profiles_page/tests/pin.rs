//! The PIN of a profile that is to be opened.

use super::*;
use crate::failure_text::refused;

const TITLE: &str = "Enter your PIN";
const PICTURE: Option<&str> = Some("https://silo.example/parent.png");

/// With the pad of the first profile, and a server that takes its time.
fn asked_for_the_pin() -> Picker {
    let mut visit = shown();
    visit.is_slow = true;
    visit.go(Key::Right);
    visit.press("Parent");
    assert_eq!(visit.asked, [pad("parent", "Parent", TITLE, PICTURE)]);
    visit.asked.clear();
    visit
}

fn wrong(text: &str) -> Request {
    Request::RefusePin {
        text: text.to_owned(),
    }
}

#[test]
fn a_right_pin_opens_the_profile_with_its_proof() {
    let mut visit = asked_for_the_pin();
    visit.told(digits("1234"));
    assert_eq!(visit.asked, [Request::CheckingPin]);
    visit.answer();
    let sent = visit.requests();
    assert_eq!(sent.last().unwrap(), r#"{"pin":"1234"}"#);
    let mut opened = opens("parent", "Parent", Some("proof"));
    if let Request::OpenProfile { profile, .. } = &mut opened {
        profile.picture = PICTURE.map(str::to_owned);
    }
    assert_eq!(visit.asked[1..], [Request::ClosePin, opened]);
    assert!(!visit.memory.household.is_managed());
}

#[test]
fn a_wrong_pin_can_be_tried_again() {
    let mut visit = asked_for_the_pin();
    visit.library().proof = json!({ "valid": false });
    visit.told(digits("0000"));
    // Only one is checked at a time.
    visit.told(digits("1111"));
    assert_eq!(visit.waiting.len(), 1);
    visit.answer();
    assert_eq!(visit.asked[1..], [wrong("Wrong PIN. Try again.")]);
    visit.library().proof = json!({ "valid": true, "profile_token": "proof" });
    visit.told(digits("1234"));
    visit.answer();
    assert!(visit.has_asked(&Request::ClosePin));
}

#[test]
fn a_refused_pin_is_wrong_and_no_answer_is_the_network() {
    for (error, text) in [
        (refused(401, None, None), "Wrong PIN. Try again."),
        (refused(403, None, Some("No")), "Wrong PIN. Try again."),
        (
            refused(500, None, Some("No")),
            "Network error. Please try again.",
        ),
        (
            ApiError::NoAnswer(Failure::Timeout),
            "Network error. Please try again.",
        ),
    ] {
        let mut visit = asked_for_the_pin();
        visit.told(digits("1234"));
        visit.fail(error);
        assert_eq!(visit.asked[1..], [wrong(text)]);
    }
}

#[test]
fn leaving_the_pad_goes_back_to_the_profile() {
    let mut visit = asked_for_the_pin();
    visit.told(digits("1234"));
    visit.told(Told::PinLeft);
    // The check ended with it.
    assert!(visit.waiting.is_empty());
    assert_eq!(visit.asked[1..], [Request::FocusPage]);
    assert_eq!(visit.screen.focused(), "Parent");
    visit.press("viewer");
    assert_eq!(visit.asked.last(), Some(&opens("viewer", "viewer", None)));
}

#[test]
fn the_pad_goes_with_the_page() {
    let mut visit = asked_for_the_pin();
    visit.told(digits("1234"));
    visit.leave();
    assert!(visit.waiting.is_empty());
    visit.is_slow = false;
    visit.enter_as(attached(None));
    visit.asked.clear();
    visit.told(digits("1234"));
    assert!(visit.asked.is_empty());
}

#[test]
fn a_pin_does_not_show_in_a_log() {
    assert_eq!(format!("{:?}", digits("1234")), "Pin { digits: … }");
    let opened = format!("{:?}", opens("a", "A", Some("proof")));
    assert!(!opened.contains("proof:") || !opened.contains("\"proof\""));
}

#[test]
fn the_offer_comes_after_the_pin() {
    let mut visit = family();
    let mut attach = attached(None);
    attach.last_viewer.as_mut().unwrap().is_offer_open = true;
    visit.enter_as(attach);
    visit.press("Parent");
    visit.asked.clear();
    visit.told(digits("1234"));
    assert_eq!(visit.asked[..2], [Request::CheckingPin, Request::ClosePin]);
    assert!(matches!(&visit.asked[2..], [Request::Offer { .. }]));
    visit.answer_question(Told::Confirmed);
    let Some(Request::OpenProfile { proof, .. }) = visit.asked.last() else {
        panic!("not opened");
    };
    assert_eq!(proof.as_ref().unwrap().0, "proof");
}
