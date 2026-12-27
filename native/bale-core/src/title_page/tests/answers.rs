//! What the page makes of events that are wrong or late, and of being asked twice.

use serde_json::{Value, json};

use super::*;
use crate::catalog::Page;

#[test]
fn a_bad_event_is_an_error_that_quotes_nothing() {
    let mut page = Driven::opened(Server::series(&[4]), "s", "series");
    page.on_episode("1.4");
    let (ask, _) = page.asked[0];
    let empty = Page::Seasons(Vec::new());
    for (event, answer) in [
        (r#"{"event":"secret"}"#.to_owned(), None),
        (r#"{"event":"open","id":["secret"]}"#.to_owned(), None),
        ("secret".to_owned(), None),
        // An answer of another kind than its read.
        (format!(r#"{{"event":"answer","ask":{ask}}}"#), Some(&empty)),
    ] {
        let error = page.page.step_json(event.as_bytes(), answer).unwrap_err();
        assert!(!error.contains("secret"), "{error}");
    }
    let mut page = Driven::new(Server::series(&[4]));
    page.open("s", "series");
    page.answer("title s");
    let at = page.asked().iter().position(|read| read == "art").unwrap();
    let facts =
        json!({ "event": "answer", "ask": page.asked[at].0, "facts": { "title_art": "secret" } });
    let error = page.page.step_json(facts.to_string().as_bytes(), None);
    assert!(!error.unwrap_err().contains("secret"));
    let unknown = page.page.call("secret", b"{}");
    assert!(unknown.is_err());
    assert!(
        !page
            .page
            .call("card", br#"{"row":"secret"}"#)
            .unwrap_err()
            .contains("secret")
    );
}

#[test]
fn an_answer_with_an_outdated_number_changes_nothing() {
    let mut page = Driven::new(Server::series(&[4]));
    page.open("s", "series");
    page.answer("title s");
    // Retry: nothing the page asked for before counts any more.
    page.open("s", "series");
    page.answer("title s");
    let now = std::mem::take(&mut page.asked);
    page.asked = std::mem::take(&mut page.dropped);
    assert_eq!(page.asked.len(), 4);
    while !page.asked.is_empty() {
        page.answer_at(0);
        assert_eq!((page.drew.as_str(), page.steps.len()), ("", 0));
    }
    let failed = json!({ "event": "failed", "ask": 99, "not_found": true, "message": "" });
    page.event(failed);
    assert_eq!((page.drew.as_str(), page.steps.len()), ("", 0));
    page.asked = now;
    page.answer_all();
    assert_eq!(page.play(), "Play S01E02");
}

#[test]
fn a_drawing_asked_for_twice_is_the_same_but_for_what_is_for_one_only() {
    let mut page = Driven::new(Server::series(&[4]));
    page.open("s", "series");
    for read in ["title s", "art", "seasons", "episodes 1"] {
        page.answer(read);
    }
    let mut first = page.screen.clone();
    let slot = first["sections"][0].as_object_mut().unwrap();
    assert_eq!(slot.remove("remember_slot"), Some(json!(1)));
    let second = page.ask("draw", driven::options());
    assert_eq!(first, second);
    assert_eq!(second, page.ask("draw", driven::options()));
    let mut top = page.ask("top", driven::options());
    top["sections"] = second["sections"].clone();
    // The badges are the cards'.
    assert_eq!((&top["badge_style"], &top), (&Value::Null, &second));
}
