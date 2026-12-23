use super::*;
use crate::api::Stop;
use crate::landing_calls::tests::{api, ok};
use crate::settings_calls::tests::{arguments, asked};
use crate::test_http::{Reply, TestServer};
use serde_json::{Value, json};

/// 2024-02-01, a month of 29 days.
const FEBRUARY: i32 = 738_916;

fn february(change: Value) -> MonthArguments {
    let mut json = json!({
        "start": FEBRUARY, "end": FEBRUARY + 28, "filter": "following", "timezone": "Europe/Berlin",
        "offsets": [[1_706_000_000, 60]], "settings": { "title_art": true, "episode_images": "show" },
    });
    let changes = change.as_object().unwrap().clone();
    json.as_object_mut().unwrap().extend(changes);
    arguments(json)
}

/// The clock of English in the United States, with what the question needs besides.
fn question(mut json: Value) -> Vec<u8> {
    json["clock"] = json!({
        "locale": crate::calendar_locale::find(["en-US", "en"]),
        "pattern": "h:mm tt", "separator": ":", "am": "AM", "pm": "PM",
    });
    json.to_string().into_bytes()
}

fn answer(month: &Month, name: &str, input: &[u8]) -> Value {
    serde_json::from_slice(&month.answer(name, input).unwrap().unwrap()).unwrap()
}

/// February with `events` as the server has them.
fn read(events: Value) -> Result<(MonthFacts, Month), ApiError> {
    let server = TestServer::start(move |_| ok(json!({ "events": events.clone() })));
    month(
        api(&server, &Stop::default()),
        &KnownContract::default(),
        &february(json!({})),
    )
}

fn release(id: &str, change: Value) -> Value {
    let mut json = json!({ "content_id": id, "type": "episode", "title": id });
    let changes = change.as_object().unwrap().clone();
    json.as_object_mut().unwrap().extend(changes);
    json
}

/// What the page draws of a day: `id: name`.
fn drawn(month: &Month, day: usize) -> Vec<String> {
    let cards = answer(month, "day", &question(json!({ "day": day })));
    let cards = cards.as_array().unwrap().iter();
    let text = |card: &Value, field: &str| card[field].as_str().unwrap().to_owned();
    cards
        .map(|card| format!("{}: {}", text(card, "id"), text(card, "name")))
        .collect()
}

#[test]
fn a_month_is_read_with_its_settings_unless_the_visit_knows_them() {
    let server = TestServer::start(|request| match request.path() {
        "/api/v2/calendar" => ok(json!({ "events": [
            { "date": "2024-02-29", "items": [release("a", json!({})), release("b", json!({}))] },
        ] })),
        "/api/v2/settings/contract/capabilities" => Reply::status(404),
        _ => Reply::status(500),
    });
    let contract = KnownContract::default();
    let facts = |settings: Value| {
        let arguments = february(json!({ "settings": settings }));
        let (answer, mut requests) = asked(&server, |api| {
            month(api, &contract, &arguments).map(|(facts, _)| facts)
        });
        requests.sort();
        (answer.unwrap(), requests)
    };
    let mut releases = vec![0; 28];
    releases.push(2);
    let calendar = "GET /api/v2/calendar?end=2024-02-29&start=2024-02-01&filter=following&timezone=Europe%2FBerlin";
    let (read, requests) = facts(json!(null));
    assert_eq!(
        read,
        json!({ "releases": releases, "title_art": true, "episode_images": "unsupported" })
    );
    assert_eq!(
        requests,
        [calendar, "GET /api/v2/settings/contract/capabilities"]
    );
    let known = json!({ "title_art": false, "episode_images": "hide_unwatched" });
    let (read, requests) = facts(known);
    assert_eq!(
        read,
        json!({ "releases": releases, "title_art": false, "episode_images": "hide_unwatched" })
    );
    assert_eq!(requests.len(), 3, "only the calendar again");
}

#[test]
fn an_incomplete_answer_is_an_error_and_so_is_a_refused_login_of_either_read() {
    for events in [
        json!(null),
        json!([{ "items": [] }]),
        json!([{ "date": "soon", "items": [] }]),
        json!([{ "date": "2024-02-01" }]),
        json!([{ "date": "2024-02-01", "items": [] }, null]),
        json!([{ "date": "2024-02-01", "items": [release("a", json!({})), 5] }]),
        json!([{ "date": "2024-02-01", "items": [release("a", json!({})), { "title": "no id" }] }]),
        // Also on a day outside the month.
        json!([{ "date": "2024-03-01", "items": [release(" \t", json!({}))] }]),
    ] {
        let error = read(events.clone()).err();
        assert!(matches!(error, Some(ApiError::Invalid(_))), "{events}");
    }
    // Anything but a list is an empty one.
    for events in [
        json!({}),
        json!([{ "date": "2024-02-01", "items": "none" }]),
    ] {
        assert_eq!(read(events).unwrap().0.releases, [0; 29]);
    }
    for refused in ["/api/v2/calendar", "/api/v2/settings/contract/capabilities"] {
        let server = TestServer::start(move |request| match request.path() {
            path if path == refused => Reply::status(401),
            _ => ok(json!({ "events": [] })),
        });
        let arguments = february(json!({ "settings": null }));
        let answer = month(
            api(&server, &Stop::default()),
            &KnownContract::default(),
            &arguments,
        );
        assert!(answer.err().unwrap().is_login_rejected(), "{refused}");
    }
}

#[test]
fn the_servers_days_and_order_stay_and_releases_without_a_time_go_last_by_title() {
    let (facts, month) = read(json!([
        { "date": "2024-02-02", "items": [
            release("late", json!({ "air_time": "22:00" })),
            release("b", json!({ "title": "b" })),
            release("noon", json!({ "air_at": "2024-02-02T11:00:00Z", "air_time": "23:00" })),
            // The same title: the server's order stays. Capitals come before small letters.
            release("a1", json!({ "title": "a", "air_time": "00:00" })),
            release("a2", json!({ "title": "a", "air_time": " " })),
            release("B", json!({ "title": "B" })),
            release("odd", json!({ "air_time": "late night" })),
        ] },
        // A second bucket of the same day, and a day of the next month, are not shown.
        { "date": "2024-02-02", "items": [release("again", json!({}))] },
        { "date": "2024-03-01", "items": [release("march", json!({}))] },
        { "date": "2024-02-01", "items": [release("first", json!({}))] },
    ]))
    .unwrap();
    assert_eq!(facts.releases[..3], [1, 7, 0]);
    assert_eq!(facts.releases.len(), 29);
    assert_eq!(drawn(&month, 0), ["first: first"]);
    assert_eq!(
        drawn(&month, 1),
        [
            "late: late, 10:00 PM",
            "noon: noon, 12:00 PM",
            "odd: odd, late night",
            "B: B",
            "a1: a",
            "a2: a",
            "b: b"
        ]
    );
    for empty in [2, 29, 1000] {
        assert!(drawn(&month, empty).is_empty(), "{empty}");
    }
}

#[test]
fn the_caption_names_the_release_and_its_time() {
    let captions = [
        (
            json!({ "season_number": 1, "episode_number": 2, "air_time": "20:00" }),
            "S01E02 · 8:00 PM",
        ),
        (
            json!({ "type": " Episode ", "season_number": -1, "episode_number": 120 }),
            "S-01E120",
        ),
        (json!({ "episode_number": 0 }), "E00"),
        (json!({ "season_number": 3, "air_time": "9:05" }), "9:05 AM"),
        (
            json!({ "type": "season_premiere", "season_number": 12, "episode_number": 1 }),
            "Season 12",
        ),
        (
            json!({ "type": "season_premiere", "air_time": "9:05" }),
            "9:05 AM",
        ),
        (json!({ "type": "movie", "air_time": "20:00" }), "Movie"),
        (
            json!({ "type": "movie", "badges": ["finale", 5, "physical"] }),
            "Physical",
        ),
        (
            json!({ "type": "movie", "badges": ["physical", "digital"] }),
            "Digital",
        ),
        (
            json!({ "type": "special", "season_number": 1, "episode_number": 2 }),
            "",
        ),
    ];
    let items: Vec<_> = captions
        .iter()
        .enumerate()
        .map(|(at, (change, _))| {
            // One day each, so that a time doesn't move them.
            let release = release("x", change.clone());
            json!({ "date": format!("2024-02-{:02}", at + 1), "items": [release] })
        })
        .collect();
    let (_, month) = read(json!(items)).unwrap();
    for (day, (change, expected)) in captions.iter().enumerate() {
        let card = &answer(&month, "day", &question(json!({ "day": day })))[0];
        assert_eq!(card["caption"], *expected, "{change}");
        let name = ["x", expected].join(if expected.is_empty() { "" } else { ", " });
        assert_eq!(card["name"], name, "{change}");
        assert_eq!(card["art"], json!({ "kind": "none" }));
    }
}

#[test]
fn a_release_says_what_opening_it_needs() {
    let (_, month) = read(json!([{ "date": "2024-02-01", "items": [
        release("e", json!({ "series_id": " s ", "season_number": 0, "episode_number": 4, "watched": true })),
        release("no season", json!({ "series_id": "s" })),
        release("no series", json!({ "series_id": " ", "season_number": 1 })),
        release("season", json!({ "type": "season_premiere", "series_id": "s", "season_number": 1 })),
    ] }]))
    .unwrap();
    let facts = |index: usize| {
        answer(
            &month,
            "release",
            &question(json!({ "day": 0, "index": index })),
        )
    };
    assert_eq!(
        facts(0),
        json!({
            "content_id": "e", "type": "episode", "title": "e", "caption": "S00E04", "played": true,
            "series": { "series_id": "s", "season_number": 0, "episode_id": "e" },
        })
    );
    for index in 1..4 {
        assert_eq!(facts(index)["series"], json!(null), "{index}");
        assert_eq!(facts(index)["played"], false);
    }
    assert_eq!(facts(4), json!(null));
}

#[test]
fn focus_returns_to_the_card_or_to_what_took_its_place() {
    let items: Vec<_> = ["a", "b", "c", "b"]
        .map(|id| release(id, json!({ "title": "t" })))
        .into();
    let (_, month) = read(json!([{ "date": "2024-02-01", "items": items }])).unwrap();
    let find = |day: usize, id: &str, index: usize| {
        let question = json!({ "day": day, "id": id, "index": index });
        answer(&month, "find", question.to_string().as_bytes())
    };
    assert_eq!(find(0, "b", 3), 1);
    assert_eq!(find(0, "gone", 2), 2);
    assert_eq!(find(0, "gone", 9), 3);
    assert_eq!(find(1, "a", 0), json!(null));
}

#[test]
fn a_question_with_another_input_quotes_nothing_of_it() {
    let (_, month) = read(json!([])).unwrap();
    let error = month
        .answer("day", br#"{"day": "Secret"}"#)
        .unwrap()
        .unwrap_err();
    assert!(!error.contains("Secret"), "{error}");
    assert!(month.answer("rows", b"null").is_none());
}
