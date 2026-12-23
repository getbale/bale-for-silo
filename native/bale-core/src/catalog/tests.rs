//! Behaviour the comparison with C# (RustPortCatalogDifferentialTests) does not reach.

use std::sync::Arc;

use serde_json::{Value, json};

use super::*;

fn sections(answer: Value) -> Page {
    let options = br#"{ "server": "https://s.example" }"#;
    Page::open("landing.sections", options, answer.to_string().as_bytes()).unwrap()
}

fn landing(page: &Page) -> &Landing {
    match page {
        Page::Landing(landing) => landing,
        Page::Title(_) | Page::Calendar(_) => panic!("this page has no rows"),
    }
}

fn ask(page: &Page, name: &str, input: Value) -> Value {
    let answer = page.call(name, input.to_string().as_bytes()).unwrap();
    serde_json::from_slice(&answer).unwrap()
}

#[test]
fn one_odd_field_or_entry_never_costs_the_page() {
    let page = sections(json!({ "sections": [
        7,
        { "id": "a", "title": 3, "items": [
            { "content_id": "x", "title": "X", "year": 2024.5, "poster_url": "https://", "progress_updated_at": "soon" },
            "not an item",
        ] },
    ] }));
    let rows = ask(&page, "rows", Value::Null);
    assert_eq!(rows.as_array().unwrap().len(), 1);
    assert_eq!(
        (&rows[0]["title"], &rows[0]["cards"]),
        (&json!(""), &json!(1))
    );
    let card = ask(&page, "card", json!({ "row": 0, "column": 0 }));
    assert_eq!(card["title"], "X");
    assert_eq!(card["metadata"]["leading"], json!([]));
    assert!(card["image_url"].is_null() && card["progress_updated_at"].is_null());
}

#[test]
fn a_place_without_a_card_has_none() {
    let page = sections(json!({ "sections": [{ "id": "a", "items": [{}] }] }));
    for (row, column) in [(-1, 0), (0, -1), (0, 1), (1, 0)] {
        assert!(ask(&page, "card", json!({ "row": row, "column": column })).is_null());
    }
}

#[test]
fn failures_quote_no_argument() {
    let open = |name: &str, options: &str, answer: &str| {
        Page::open(name, options.as_bytes(), answer.as_bytes()).unwrap_err()
    };
    for error in [
        open("nope", "{}", "{}"),
        open(
            "landing.sections",
            "{\"server\": 4, \"x\": \"secret\"}",
            "{}",
        ),
        open(
            "landing.sections",
            "{\"server\": \"s\"}",
            "{\"sections\": \"secret",
        ),
        sections(json!({})).call("nope", b"null").unwrap_err(),
        sections(json!({})).call("card", b"\"secret\"").unwrap_err(),
    ] {
        assert!(!error.is_empty() && !error.contains("secret"), "{error}");
    }
}

#[test]
fn an_edit_makes_a_new_page_that_shares_the_other_cards() {
    let page = sections(json!({ "sections": [
        { "id": "a", "items": [{ "content_id": "x" }, { "content_id": "y" }] },
        { "id": "b", "items": [{ "content_id": "x" }] },
    ] }));
    let edit = json!({ "content_id": "x", "in_watchlist": true, "favorite": false, "played": true, "clear_progress": true });
    let edited = page
        .edit(None, "flags", edit.to_string().as_bytes())
        .unwrap();
    let (before, after) = (landing(&page), landing(&edited));
    assert!(Arc::ptr_eq(
        &before.rows[0].cards[1],
        &after.rows[0].cards[1]
    ));
    assert!(!before.rows[1].cards[0].played && after.rows[1].cards[0].played);

    let back = edited.edit(Some(&page), "restore", br#"{ "content_id": "x" }"#);
    for (row, old) in landing(&back.unwrap()).rows.iter().zip(&before.rows) {
        assert!(Arc::ptr_eq(&row.cards[0], &old.cards[0]));
    }
}

#[test]
fn an_edit_that_cannot_be_made_is_an_error() {
    let page = sections(json!({}));
    for (name, input) in [
        ("flags", "{}"),
        ("restore", r#"{ "content_id": "x" }"#),
        ("nope", "{}"),
    ] {
        assert!(page.edit(None, name, input.as_bytes()).is_err(), "{name}");
    }
}
