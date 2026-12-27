use std::sync::Arc;

use super::*;
use crate::catalog::wire::{self, requests::Discovery};
use crate::request_calls::memory::tests::request;
use crate::request_calls::memory::{Features, RequestsMemory, Write};
use crate::request_calls::requested_title::tests::title;
use crate::request_calls::rows::rows;
use serde_json::{Value, json};

/// The list of a viewer who may do everything, and the memory it asks.
fn list(own: Value, discovery: Value) -> (RequestsMemory, RequestList) {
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
    let list = RequestList::new(viewer, rows(&own, &discovery));
    (memory, list)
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

fn at(key: Option<i64>, column: usize, slot: usize) -> CardFocus {
    CardFocus {
        key: key.map(|id| format!("tmdb:movie:{id}")),
        column,
        slot,
    }
}

/// Focus in a row that was on this card.
fn focus_on(row: &str, card: CardFocus) -> ListFocus {
    ListFocus {
        row: Some(row.to_owned()),
        cards: HashMap::from([(row.to_owned(), card)]),
    }
}

fn urls(list: &RequestList, keys: &[&str]) -> Vec<Option<String>> {
    let keys: Vec<String> = keys.iter().map(|&key| key.to_owned()).collect();
    let found = list.pictures(keys.clone());
    assert!(found.iter().map(|(key, _)| key).eq(&keys));
    let urls = found.into_iter();
    urls.map(|(_, address)| Some(address?.url().to_owned()))
        .collect()
}

#[test]
fn own_requests_come_before_the_shelves() {
    let shelf = json!([{
        "media_type": "series", "tmdb_id": 8, "title": "Lantern", "year": 0, "vote_average": 7.86,
        "poster_path": "https://art.example/l.jpg?sig=1", "availability": "available", "library_content_id": "s1",
    }]);
    let (_, list) = list(
        json!([own("a", "pending", "active")]),
        shelves(&[("new", shelf), ("none", json!([]))]),
    );
    let [mine, new] = list.rows() else {
        panic!("{:?}", list.rows());
    };
    assert_eq!(
        (mine.key.as_str(), mine.title.as_str(), mine.cards.len()),
        ("mine", "Your requests", 1)
    );
    assert_eq!(
        (new.key.as_str(), new.title.as_str(), new.cards.len()),
        ("discover:new", "Shelf new", 1)
    );
    let card = &mine.cards[0];
    assert_eq!(
        serde_json::to_value(card.face()).unwrap(),
        json!({
            "id": "request:a", "title": "Harbor: Part Two", "name": "Harbor: Part Two, 2024",
            "picture": "image.tmdb.org/t/p/w500/p.jpg", "progress": null, "watched": false,
            "episodes_left": null, "badges": [],
        })
    );
    assert_eq!(
        serde_json::to_value(list.hero(card)).unwrap(),
        json!({
            "title": "HARBOR", "subtitle": "PART TWO", "logo": null,
            "backdrop": "image.tmdb.org/t/p/w780/b.jpg", "metadata": ["2024 · Movie"], "ratings": [],
            "synopsis": "A harbor.", "details": "Requested · Pending", "credit": "",
        })
    );
    let card = &new.cards[0];
    let face = card.face();
    assert_eq!(face.id, "tmdb:series:8");
    assert_eq!(face.name, "Lantern, In your library");
    assert!(face.watched);
    assert_eq!(face.picture, Some("art.example/l.jpg"));
    let hero = list.hero(card);
    assert_eq!(hero.metadata, ["Series"]);
    assert_eq!(hero.ratings[0].text, "7.9");
    assert_eq!(hero.details, "In your library");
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
    let (_, list) = list(json!([]), shelves(&[("new", shelf)]));
    let opens = |column| {
        let card = list.card(0, column).unwrap();
        (card.library(), card.has_request_page())
    };
    assert_eq!(opens(0), (Some("m1"), true));
    assert_eq!(opens(1), (None, true));
    assert_eq!(opens(2), (None, true));
    assert_eq!(opens(3), (None, false));
    assert!(list.card(0, 4).is_none() && list.card(1, 0).is_none());
}

#[test]
fn holding_select_offers_what_can_be_done_now() {
    let delivered = json!([{ "quality": "1080p", "status": "completed" }]);
    let mut partly = own("partly", "failed", "failed");
    partly["targets"] = delivered;
    let (memory, list) = list(
        json!([
            own("waits", "pending", "active"),
            own("fails", "failed", "failed"),
            partly
        ]),
        shelves(&[("new", movies(&[7]))]),
    );
    let offer = |row, column| list.offer(list.card(row, column).unwrap());
    let offered = |action, id: &str, status: &str| {
        Some(Offer {
            action,
            id: id.to_owned(),
            status: status.to_owned(),
        })
    };
    let cancel = offered(OfferedAction::Cancel, "waits", "Waiting for approval");
    assert_eq!(offer(0, 0), cancel);
    assert_eq!(
        offer(0, 1),
        offered(OfferedAction::Remove, "fails", "Request failed")
    );
    assert_eq!(offer(0, 2), None);
    assert_eq!(offer(1, 0), None);

    let viewer = memory.viewer(1).unwrap();
    let on_its_way = viewer.begin(Write::Cancel("waits".into()), |_| true);
    assert_eq!(offer(0, 0), None);
    drop(on_its_way);
    assert_eq!(offer(0, 0), cancel);
    // Cancelled since: the card is an old one, and there is nothing left to cancel.
    let cancelled = request(own("waits", "cancelled", "cancelled"));
    viewer.state().unwrap().confirm(cancelled);
    assert_eq!(offer(0, 0), None);
    memory.viewer(2).unwrap();
    assert_eq!(offer(0, 1), None);
}

#[test]
fn focus_stays_on_its_card_and_else_on_its_place() {
    let (_, list) = list(
        json!([]),
        shelves(&[("a", movies(&[1, 2, 3])), ("b", movies(&[4, 5, 4]))]),
    );
    let (a, b) = ("discover:a", "discover:b");
    for (row, card, column, now) in [
        // The card moved, or stands there twice.
        (b, 5, 0, (b, (1, 1), Some(5))),
        (b, 4, 2, (b, (1, 2), Some(4))),
        // It is gone: the one in its place, or the last.
        (b, 9, 1, (b, (1, 1), Some(5))),
        (b, 9, 7, (b, (1, 2), Some(4))),
        // Its row is gone: the first row, on its first card.
        ("mine", 1, 2, (a, (0, 0), None)),
    ] {
        let (focus, place) = list.focus(&focus_on(row, at(Some(card), column, 2)));
        let (now_row, now_place, now_card) = now;
        assert_eq!((focus.row.as_deref(), place), (Some(now_row), now_place));
        let expected = at(now_card, if row == b { now_place.1 } else { 0 }, 2);
        assert_eq!(focus.cards[row], expected, "{row} {card}");
    }

    let entered = ListFocus {
        row: None,
        ..focus_on(a, at(None, 0, 1))
    };
    assert_eq!(list.focus(&entered), (entered, (0, 0)));
}

#[test]
fn a_restart_goes_to_every_rows_first_card_and_leaves_it_where_it_stands() {
    let mut focus = ListFocus::default();
    focus.moved_to("a", at(Some(1), 3, 2));
    focus.moved_to("b", at(Some(2), 1, 1));
    assert_eq!(focus.row.as_deref(), Some("b"));
    assert_eq!(focus.cards["a"], at(Some(1), 3, 2));
    focus.restart();
    let restarted = ListFocus {
        row: None,
        cards: HashMap::from([
            ("a".to_owned(), at(None, 0, 2)),
            ("b".to_owned(), at(None, 0, 1)),
        ]),
    };
    assert_eq!(focus, restarted);
}

#[test]
fn a_list_without_rows_has_no_place_for_focus() {
    let (_, list) = list(json!([]), json!({ "items": [] }));
    let (focus, place) = list.focus(&focus_on("mine", at(Some(1), 1, 1)));
    assert_eq!((focus.row, place), (None, (0, 0)));
    assert_eq!(focus.cards["mine"], at(None, 0, 1));
    assert!(list.rows().is_empty());
}

#[test]
fn a_title_that_was_read_gives_its_card_a_hero() {
    let shelf = json!([{
        "media_type": "movie", "tmdb_id": 7, "title": "Working title", "year": 2024, "overview": "The card's.",
        "backdrop_path": "/b.jpg", "vote_average": 5.0, "request": { "requestable": true },
    }, { "media_type": "movie", "tmdb_id": 8, "title": "Other" }]);
    let (memory, mut list) = list(json!([]), shelves(&[("new", shelf)]));
    let title = title(
        &memory,
        json!({
            "media_type": "movie", "tmdb_id": 7, "title": "Harbor", "director": "D. Rector", "vote_average": 8.0,
            "overview": "The title's.", "request": { "state": "declined", "reason": "blocked" },
        }),
    );
    let pictures = [
        "silo.example/logo.png",
        "image.tmdb.org/t/p/w780/b.jpg",
        "x",
    ];
    assert_eq!(urls(&list, &pictures)[0], None);
    let logo = Address::web("https://silo.example/logo.png?sig=1");
    list.load("tmdb:movie:7", title.loaded_title(logo));

    let card = list.card(0, 0).unwrap();
    let hero = list.hero(card);
    assert_eq!(hero.ratings[0].text, "8.0");
    assert_eq!(hero.metadata, ["2024 · Movie"]);
    assert_eq!(hero.logo, Some("silo.example/logo.png"));
    assert_eq!(hero.credit, "Directed by D. Rector");
    assert_eq!(hero.details, "Directed by D. Rector · Declined");
    assert_eq!(hero.title, "HARBOR");
    assert_eq!(hero.synopsis, "The card's.");
    assert_eq!(card.face().title, "Working title");
    assert_eq!(list.hero(list.card(0, 1).unwrap()).title, "OTHER");
    assert_eq!(
        urls(&list, &pictures),
        [
            Some("https://silo.example/logo.png?sig=1".to_owned()),
            Some("https://image.tmdb.org/t/p/w780/b.jpg".to_owned()),
            None
        ]
    );

    list.load("tmdb:movie:7", title.loaded_title(None));
    assert_eq!(list.hero(list.card(0, 0).unwrap()).logo, None);
    list.forget_titles();
    assert_eq!(list.hero(list.card(0, 0).unwrap()).title, "WORKING TITLE");
}

#[test]
fn a_list_has_the_requests_it_was_made_with() {
    let (memory, list) = list(
        json!([own("a", "failed", "failed")]),
        json!({ "items": [] }),
    );
    let viewer = memory.viewer(1).unwrap();
    viewer.state().unwrap().confirm_removal("a");
    assert!(list.lists("a") && !list.lists("b"));
}

/// What a title says of its request is on the line under the hero, after who made it.
#[test]
fn a_hero_says_how_the_request_stands() {
    let title_of = |media_state: Value, availability: Option<&str>| {
        json!({
            "media_type": "movie", "tmdb_id": 7, "title": "T", "director": "A director",
            "availability": availability, "request": media_state,
        })
    };
    let requestable = || json!({ "requestable": true });
    let details = |own: Value, detail: Value| {
        let (memory, mut list) = list(own, shelves(&[("new", movies(&[7]))]));
        let title = title(&memory, detail);
        list.load("tmdb:movie:7", title.loaded_title(None));
        let card = list.card_of("tmdb:movie:7").unwrap();
        list.hero(card).details.clone()
    };
    let mine = |state: &str, outcome: &str, quality: Option<&str>| {
        let mut own = own("a", state, outcome);
        own["outcome_reason"] = json!("quota_exceeded");
        if let Some(quality) = quality {
            own["targets"] = json!([{ "quality": quality }]);
        }
        json!([own])
    };
    for (own, expected) in [
        (json!([]), ""),
        (
            mine("pending", "active", Some("1080p")),
            " · Requested · Pending · 1080p",
        ),
        (
            mine("processing", "active", Some("4K")),
            " · On the way · 4K",
        ),
        (
            mine("declined", "declined", None),
            " · Declined · Request limit reached",
        ),
        (
            mine("failed", "failed", None),
            " · Request failed · Request limit reached",
        ),
    ] {
        assert_eq!(
            details(own, title_of(requestable(), None)),
            format!("Directed by A director{expected}")
        );
    }
    assert_eq!(
        details(json!([]), title_of(requestable(), Some("available"))),
        "Directed by A director · In your library"
    );
    let others = json!({ "state": "pending", "reason": "already_requested" });
    assert_eq!(
        details(json!([]), title_of(others, None)),
        "Directed by A director · Requested by another member"
    );
}

/// A server signs its addresses anew with every answer: they are the same pictures, under the same keys.
#[test]
fn a_picture_keeps_its_key_and_gets_the_newest_address() {
    let keys = ["art.example/p.jpg", "art.example/b.jpg"];
    for signature in ["first", "second"] {
        let shelf = json!([{
            "media_type": "movie", "tmdb_id": 7, "title": "T",
            "poster_path": format!("https://art.example/p.jpg?{signature}"),
            "backdrop_path": format!("https://art.example/b.jpg?{signature}"),
        }]);
        let (_, list) = list(json!([]), shelves(&[("new", shelf)]));
        let card = list.card(0, 0).unwrap();
        assert_eq!(card.face().picture, Some(keys[0]));
        assert_eq!(list.hero(card).backdrop, Some(keys[1]));
        let expected = keys.map(|key| Some(format!("https://{key}?{signature}")));
        assert_eq!(urls(&list, &keys), expected);
    }
}

#[test]
fn a_card_has_only_the_pictures_that_can_be_had() {
    let shelf = json!([
        { "media_type": "movie", "tmdb_id": 1, "poster_path": "file:///private", "backdrop_path": null },
        { "media_type": "movie", "tmdb_id": 2, "poster_path": "https://art.example/p.jpg", "backdrop_path": " " },
    ]);
    let (_, list) = list(json!([]), shelves(&[("new", shelf)]));
    let pictures = |column| {
        let card = list.card(0, column).unwrap();
        let backdrop = list.hero(card).backdrop.map(str::to_owned);
        (card.face().picture.map(str::to_owned), backdrop)
    };
    assert_eq!(pictures(0), (None, None));
    assert_eq!(pictures(1), (Some("art.example/p.jpg".to_owned()), None));
}
