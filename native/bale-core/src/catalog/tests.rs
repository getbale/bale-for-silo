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
        other => panic!("{other:?} has no rows"),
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

/// CardWatchStatus.of (Android TV).
#[test]
fn episodes_are_left_only_in_a_started_unfinished_show() {
    let left = |state: Value| {
        let page = sections(
            json!({ "sections": [{ "id": "a", "items": [{ "type": "series", "user_state": state }] }] }),
        );
        ask(&page, "card", json!({ "row": 0, "column": 0 }))["episodes_left"].clone()
    };
    assert_eq!(left(json!({ "watched_count": 3, "unplayed_count": 7 })), 7);
    for state in [
        json!({ "watched_count": 0, "unplayed_count": 10 }),
        json!({ "watched_count": 10, "unplayed_count": 0 }),
        json!({ "played": true, "watched_count": 3, "unplayed_count": 7 }),
        Value::Null,
    ] {
        assert_eq!(left(state.clone()), Value::Null, "{state}");
    }
}

#[test]
fn a_length_is_minutes_under_an_hour_and_hours_with_minutes_over() {
    let texts = [0, 52, 60, 118].map(|minutes| super::metadata::runtime(Some(minutes)));
    let texts = texts.each_ref().map(Option::as_deref);
    assert_eq!(texts, [None, Some("52 min"), Some("1h 0m"), Some("1h 58m")]);
}

#[test]
fn a_cards_hero_shows_the_cards_own_facts() {
    let page = sections(json!({ "sections": [{ "id": "a", "items": [
        { "content_id": "m", "type": "movie", "title": "Harbor: the sequel", "overview": "Overview",
          "poster_url": "/m.jpg", "backdrop_url": "/m-wide.jpg", "logo_url": "/m.png" },
        { "content_id": "e", "type": "episode", "title": "Pilot", "series_title": "Harbor", "overview": "Overview" },
    ] }] }));
    let cards = &landing(&page).rows[0].cards;
    let film = hero::Hero::of(&cards[0]);
    assert_eq!(cards[0].image.as_ref().unwrap().key(), "s.example/m.jpg");
    assert_eq!(
        (&*film.title, &*film.subtitle, &*film.synopsis),
        ("HARBOR", "THE SEQUEL", "Overview")
    );
    assert_eq!(
        (film.backdrop, film.logo),
        (Some("s.example/m-wide.jpg"), Some("s.example/m.png"))
    );
    // The credit comes with the title's detail.
    assert_eq!((&*film.details, film.credit), ("", ""));
    let episode = hero::Hero::of(&cards[1]);
    assert_eq!(
        (&*episode.title, &*episode.synopsis),
        ("HARBOR", "Pilot · Overview")
    );
    assert_eq!((episode.backdrop, episode.logo), (None, None));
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
fn an_edit_makes_new_rows_that_share_the_other_cards() {
    let page = sections(json!({ "sections": [
        { "id": "a", "items": [{ "content_id": "x" }, { "content_id": "y" }] },
        { "id": "b", "items": [{ "content_id": "x" }] },
    ] }));
    let edit = json!({ "content_id": "x", "in_watchlist": true, "favorite": false, "played": true, "clear_progress": true });
    let before = &landing(&page).rows;
    let after = edits::flags(before, &serde_json::from_value(edit).unwrap());
    assert!(Arc::ptr_eq(&before[0].cards[1], &after[0].cards[1]));
    assert!(!before[1].cards[0].played && after[1].cards[0].played);

    let restore = serde_json::from_value(json!({ "content_id": "x" })).unwrap();
    for (row, old) in edits::restore(&after, before, &restore).iter().zip(before) {
        assert!(Arc::ptr_eq(&row.cards[0], &old.cards[0]));
    }
}

#[test]
fn an_edit_that_cannot_be_made_is_an_error() {
    let page = sections(json!({}));
    for name in ["markers", "art", "nope"] {
        assert!(page.edit(name, b"null").is_err(), "{name}");
    }
}

/// Server docs/catalog-api.md: a section about one library names it, and its titles open there; Explore all stays Home's.
#[test]
fn a_rows_titles_open_in_its_library() {
    let answer = json!({ "sections": [
        { "id": "a", "library_id": "4", "items": [{}] },
        { "id": "b", "library_id": "", "items": [{}] },
        { "id": "c", "items": [{}] },
    ] });
    let opens_in = |options: &str| {
        let page = Page::open(
            "landing.sections",
            options.as_bytes(),
            answer.to_string().as_bytes(),
        );
        let rows = ask(&page.unwrap(), "rows", Value::Null);
        let rows = rows.as_array().unwrap().iter();
        rows.map(|row| (row["opens_in"].clone(), row["library_id"].clone()))
            .collect::<Vec<_>>()
    };
    let none = Value::Null;
    assert_eq!(
        opens_in(r#"{ "server": "https://s.example" }"#),
        [
            (json!("4"), none.clone()),
            (none.clone(), none.clone()),
            (none.clone(), none)
        ]
    );
    let page = (json!("7"), json!("7"));
    assert_eq!(
        opens_in(r#"{ "server": "https://s.example", "library_id": "7" }"#),
        [page.clone(), page.clone(), page]
    );
}
