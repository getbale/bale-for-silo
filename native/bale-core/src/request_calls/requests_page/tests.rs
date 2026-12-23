use super::*;
use crate::catalog::wire::{self, requests::Discovery};
use crate::request_calls::detail_page::tests::title;
use crate::request_calls::memory::tests::request;
use crate::request_calls::memory::{Features, RequestsMemory, Write};
use crate::request_calls::rows::rows;
use serde_json::{Value, json};

/// The page of a viewer who may do everything, and the memory it asks.
pub fn page(own: Value, discovery: Value) -> (RequestsMemory, RequestsPage) {
    let memory = RequestsMemory::default();
    let viewer = memory.viewer(1).unwrap();
    let own = own.as_array().unwrap().iter();
    let own: Vec<_> = own.map(|own| Arc::new(request(own.clone()))).collect();
    let mut state = viewer.state().unwrap();
    state.set_features(Features {
        enabled: true,
        follow: true,
        remove: true,
    });
    state.keep_list(own.clone(), 0, Instant::now());
    drop(state);
    let discovery: Discovery = wire::read(discovery.to_string().as_bytes()).unwrap();
    let page = RequestsPage::new(viewer, rows(&own, &discovery));
    (memory, page)
}

fn ask(page: &RequestsPage, name: &str, input: Value) -> Value {
    let answer = page.answer(name, input.to_string().as_bytes());
    serde_json::from_slice(&answer.unwrap().unwrap()).unwrap()
}

fn own(id: &str, state: &str, outcome: &str) -> Value {
    json!({
        "id": id, "media_type": "movie", "tmdb_id": 7, "title": "Harbor: Part Two", "year": 2024,
        "overview": "A harbor.", "poster_path": "/p.jpg", "backdrop_path": "/b.jpg", "state": state,
        "status": "pending", "outcome": outcome, "created_at": "2026-01-01T00:00:00Z",
    })
}

fn movies(ids: &[i64]) -> Value {
    let movie = |id| {
        json!({
            "media_type": "movie", "tmdb_id": id, "title": format!("Movie {id}"),
            "request": { "requestable": true },
        })
    };
    ids.iter().map(movie).collect()
}

/// A shelf for each, in this order.
fn shelves(shelves: &[(&str, Value)]) -> Value {
    let section = |(key, results): &(&str, Value)| json!({ "key": key, "title": format!("Shelf {key}"), "results": results });
    let row = |(key, _): &(&str, Value)| json!({ "key": key, "type": "tmdb" });
    json!({
        "items": shelves.iter().map(section).collect::<Vec<_>>(),
        "row_order": shelves.iter().map(row).collect::<Vec<_>>(),
    })
}

fn nowhere() -> Value {
    json!({ "row": null, "cards": {} })
}

#[test]
fn own_requests_come_before_the_shelves() {
    let shelf = json!([{
        "media_type": "series", "tmdb_id": 8, "title": "Lantern", "year": 0, "vote_average": 7.86,
        "poster_path": "https://art.example/l.jpg?sig=1", "availability": "available", "library_content_id": "s1",
    }]);
    let (_, page) = page(
        json!([own("a", "pending", "active")]),
        shelves(&[("new", shelf), ("none", json!([]))]),
    );
    assert_eq!(
        ask(&page, "rows", Value::Null),
        json!([{ "key": "mine", "cards": 1 }, { "key": "discover:new", "cards": 1 }])
    );
    let drawing = ask(&page, "draw", nowhere());
    assert_eq!(drawing["badge_style"], Value::Null);
    assert_eq!(
        drawing["rows"][0],
        json!({
            "title": "Your requests", "column": 0, "slot": 0, "shape": "poster",
            "cards": [{
                "id": "request:a", "title": "Harbor: Part Two", "name": "Harbor: Part Two, 2024",
                "picture": "image.tmdb.org/t/p/w500/p.jpg", "progress": null, "watched": false,
                "episodes_left": null, "badges": [],
                "hero": {
                    "title": "HARBOR", "subtitle": "PART TWO", "logo": null,
                    "backdrop": "image.tmdb.org/t/p/w780/b.jpg", "metadata": ["2024 · Movie"], "ratings": [],
                    "synopsis": "A harbor.", "details": "Requested · Pending", "credit": "",
                },
            }],
        })
    );
    let card = &drawing["rows"][1]["cards"][0];
    assert_eq!(drawing["rows"][1]["title"], "Shelf new");
    assert_eq!(card["id"], "tmdb:series:8");
    assert_eq!(card["name"], "Lantern, In your library");
    assert_eq!(card["watched"], true);
    assert_eq!(card["picture"], "art.example/l.jpg");
    assert_eq!(card["hero"]["metadata"], json!(["Series"]));
    assert_eq!(card["hero"]["ratings"][0]["text"], "7.9");
    assert_eq!(card["hero"]["details"], "In your library");
}

#[test]
fn a_card_opens_its_title_in_the_library_or_its_request_page() {
    let result = |kind: &str, availability: &str, library: &str| json!({ "media_type": kind, "tmdb_id": 8, "availability": availability, "library_content_id": library });
    let shelf = json!([
        result("movie", "available", "m1"),
        result("series", "available", " "),
        result("series", "unavailable", "s1"),
        result("audiobook", "unavailable", ""),
    ]);
    let (_, page) = page(json!([]), shelves(&[("new", shelf)]));
    let opens = |column| {
        let card = ask(&page, "card", json!({ "row": 0, "column": column }));
        (card["library"].clone(), card["has_request_page"].clone())
    };
    assert_eq!(opens(0), (json!("m1"), json!(true)));
    assert_eq!(opens(1), (Value::Null, json!(true)));
    assert_eq!(opens(2), (Value::Null, json!(true)));
    assert_eq!(opens(3), (Value::Null, json!(false)));
    for nowhere in [(0, 4), (1, 0)] {
        let place = json!({ "row": nowhere.0, "column": nowhere.1 });
        assert_eq!(ask(&page, "card", place), Value::Null);
    }
}

#[test]
fn holding_select_offers_what_can_be_done_now() {
    let delivered = json!([{ "quality": "1080p", "status": "completed" }]);
    let mut partly = own("partly", "failed", "failed");
    partly["targets"] = delivered;
    let (memory, page) = page(
        json!([
            own("waits", "pending", "active"),
            own("fails", "failed", "failed"),
            partly
        ]),
        shelves(&[("new", movies(&[7]))]),
    );
    let offer = |row, column| {
        let card = ask(&page, "card", json!({ "row": row, "column": column }));
        card["offer"].clone()
    };
    let cancel = json!({ "action": "cancel", "id": "waits", "status": "Waiting for approval" });
    assert_eq!(offer(0, 0), cancel);
    assert_eq!(
        offer(0, 1),
        json!({ "action": "remove", "id": "fails", "status": "Request failed" })
    );
    assert_eq!(offer(0, 2), Value::Null);
    assert_eq!(offer(1, 0), Value::Null);

    let viewer = memory.viewer(1).unwrap();
    let on_its_way = viewer.begin(Write::Cancel("waits".into()), |_| true);
    assert_eq!(offer(0, 0), Value::Null);
    drop(on_its_way);
    assert_eq!(offer(0, 0), cancel);
    // Cancelled since: the card is an old one, and there is nothing left to cancel.
    let cancelled = request(own("waits", "cancelled", "cancelled"));
    viewer.state().unwrap().confirm(cancelled);
    assert_eq!(offer(0, 0), Value::Null);
    memory.viewer(2).unwrap();
    assert_eq!(offer(0, 1), Value::Null);
}

#[test]
fn focus_stays_on_its_card_and_else_on_its_place() {
    let (_, page) = page(
        json!([]),
        shelves(&[("a", movies(&[1, 2, 3])), ("b", movies(&[4, 5, 4]))]),
    );
    let at = |row: &str, card: Option<i64>, column: i64| {
        let key = card.map(|id| format!("tmdb:movie:{id}"));
        let cards = json!({ row: { "key": key, "column": column, "slot": 2 } });
        let now = ask(&page, "focus", json!({ "row": row, "cards": cards }));
        let place = (
            now["at"]["row"].as_i64().unwrap(),
            now["at"]["column"].as_i64().unwrap(),
        );
        assert_eq!(now["cards"][row]["slot"], 2);
        (now["row"].clone(), place, now["cards"][row]["key"].clone())
    };
    let b = json!("discover:b");
    // The card moved, or stands there twice.
    assert_eq!(
        at("discover:b", Some(5), 0),
        (b.clone(), (1, 1), json!("tmdb:movie:5"))
    );
    assert_eq!(
        at("discover:b", Some(4), 2),
        (b.clone(), (1, 2), json!("tmdb:movie:4"))
    );
    // It is gone: the one in its place, or the last.
    assert_eq!(
        at("discover:b", Some(9), 1),
        (b.clone(), (1, 1), json!("tmdb:movie:5"))
    );
    assert_eq!(
        at("discover:b", Some(9), 7),
        (b, (1, 2), json!("tmdb:movie:4"))
    );
    // Its row is gone: the first row, on its first card.
    assert_eq!(
        at("mine", Some(1), 2),
        (json!("discover:a"), (0, 0), Value::Null)
    );

    let entered =
        json!({ "row": null, "cards": { "discover:a": { "key": null, "column": 0, "slot": 1 } } });
    let now = ask(&page, "focus", entered);
    assert_eq!(now["row"], Value::Null);
    assert_eq!(now["at"], json!({ "row": 0, "column": 0 }));
    // A drawing puts each row on its card.
    let focus = json!({
        "row": "discover:b",
        "cards": { "discover:b": { "key": "tmdb:movie:5", "column": 1, "slot": 1 } },
        "at": { "row": 1, "column": 1 },
    });
    let rows = &ask(&page, "draw", focus)["rows"];
    assert_eq!(
        (&rows[0]["column"], &rows[0]["slot"]),
        (&json!(0), &json!(0))
    );
    assert_eq!(
        (&rows[1]["column"], &rows[1]["slot"]),
        (&json!(1), &json!(1))
    );
}

#[test]
fn a_page_without_rows_has_no_place_for_focus() {
    let (_, page) = page(json!([]), json!({ "items": [] }));
    let before = json!({ "row": "mine", "cards": { "mine": { "key": "request:a", "column": 1, "slot": 1 } } });
    let now = ask(&page, "focus", before);
    assert_eq!(now["row"], Value::Null);
    assert_eq!(
        now["cards"]["mine"],
        json!({ "key": null, "column": 0, "slot": 1 })
    );
    assert_eq!(ask(&page, "draw", nowhere())["rows"], json!([]));
}

#[test]
fn a_title_that_was_read_gives_its_card_a_hero() {
    let shelf = json!([{
        "media_type": "movie", "tmdb_id": 7, "title": "Working title", "year": 2024, "overview": "The card's.",
        "backdrop_path": "/b.jpg", "vote_average": 5.0, "request": { "requestable": true },
    }, { "media_type": "movie", "tmdb_id": 8, "title": "Other" }]);
    let (memory, page) = page(json!([]), shelves(&[("new", shelf)]));
    let title = title(
        &memory,
        json!({
            "media_type": "movie", "tmdb_id": 7, "title": "Harbor", "director": "D. Rector", "vote_average": 8.0,
            "overview": "The title's.", "request": { "state": "declined", "reason": "blocked" },
        }),
    );
    let key = "tmdb:movie:7";
    let edit = |logo: Value| {
        let edit = json!({ "key": key, "logo": logo }).to_string();
        page.edit(&title, "title", edit.as_bytes())
            .unwrap()
            .unwrap()
    };
    assert!(page.edit(&title, "other", b"null").is_none());
    let read = edit(json!("https://silo.example/logo.png?sig=1"));

    assert_eq!(ask(&page, "hero", json!(key)), Value::Null);
    let hero = ask(&read, "hero", json!(key));
    assert_eq!(hero["ratings"][0]["text"], "8.0");
    assert_eq!(
        (
            &hero["id"],
            &hero["metadata"],
            &hero["logo"],
            &hero["credit"]
        ),
        (
            &json!(key),
            &json!(["2024 · Movie"]),
            &json!("silo.example/logo.png"),
            &json!("Directed by D. Rector")
        )
    );
    assert_eq!(hero["details"], "Directed by D. Rector · Declined");
    assert_eq!(
        ask(&edit(Value::Null), "hero", json!(key))["logo"],
        Value::Null
    );

    let drawn = &ask(&read, "draw", nowhere())["rows"][0]["cards"];
    assert_eq!(drawn[0]["title"], "Working title");
    assert_eq!(drawn[0]["hero"]["title"], "HARBOR");
    assert_eq!(drawn[0]["hero"]["synopsis"], "The card's.");
    assert_eq!(drawn[0]["hero"]["details"], hero["details"]);
    assert_eq!(drawn[1]["hero"]["title"], "OTHER");
    let pictures =
        json!({ "keys": ["silo.example/logo.png", "image.tmdb.org/t/p/w780/b.jpg", "x"] });
    assert_eq!(
        ask(&read, "pictures", pictures.clone()),
        json!([
            "https://silo.example/logo.png?sig=1",
            "https://image.tmdb.org/t/p/w780/b.jpg",
            null
        ])
    );
    assert_eq!(ask(&page, "pictures", pictures)[0], Value::Null);
}

#[test]
fn a_page_lists_the_requests_it_was_made_with() {
    let (memory, page) = page(
        json!([own("a", "failed", "failed")]),
        json!({ "items": [] }),
    );
    let viewer = memory.viewer(1).unwrap();
    viewer.state().unwrap().confirm_removal("a");
    assert_eq!(ask(&page, "lists", json!("a")), true);
    assert_eq!(ask(&page, "lists", json!("b")), false);
}
