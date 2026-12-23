use super::*;
use crate::catalog::wire;
use crate::request_calls::memory::tests::request;
use crate::request_calls::memory::{Features, RequestsMemory, Write};
use serde_json::{Value, json};

/// The page of the viewer 1.
pub fn title(memory: &RequestsMemory, detail: Value) -> RequestDetailPage {
    let detail: RequestDetail = wire::read(detail.to_string().as_bytes()).unwrap();
    let id = TitleId {
        media_type: detail.media_type.clone().unwrap(),
        tmdb_id: detail.tmdb_id.unwrap(),
    };
    RequestDetailPage::new(memory.viewer(1).unwrap(), id, detail)
}

/// Of a viewer who may do everything.
fn memory() -> RequestsMemory {
    let memory = RequestsMemory::default();
    let viewer = memory.viewer(1).unwrap();
    viewer.state().unwrap().set_features(Features {
        enabled: true,
        follow: true,
        remove: true,
    });
    memory
}

fn harbor() -> Value {
    json!({
        "media_type": "movie", "tmdb_id": 7, "tvdb_id": 70, "imdb_id": "tt7", "title": "Harbor - Night", "year": 2024,
        "overview": "A harbor.", "poster_path": "/p.jpg", "backdrop_path": "/b.jpg", "content_rating": " pg-13 ",
        "runtime": 118, "genres": ["Drama", " ", "Crime", "War"], "vote_average": 7.0, "director": "D. Rector",
        "request": { "requestable": true },
        "recommendations": [
            { "media_type": "movie", "tmdb_id": 8, "title": "Lantern", "poster_path": "/l.jpg", "availability": "available", "library_content_id": "m8" },
            { "media_type": "audiobook", "tmdb_id": 9, "title": "Read" },
            { "media_type": "series", "tmdb_id": 10, "title": "Mill", "request": { "requestable": true } },
        ],
    })
}

/// The viewer's request for `harbor`.
fn own(state: &str, outcome: &str) -> Value {
    json!({
        "id": "r1", "media_type": "movie", "tmdb_id": 7, "state": state, "status": "pending", "outcome": outcome,
        "created_at": "2026-01-02T03:04:05Z", "targets": [{ "quality": "4K" }],
    })
}

fn ask(page: &RequestDetailPage, name: &str, input: Value) -> Value {
    let answer = page.answer(name, input.to_string().as_bytes());
    serde_json::from_slice(&answer.unwrap().unwrap()).unwrap()
}

fn draw(page: &RequestDetailPage) -> Value {
    draw_with(page, json!({}))
}

fn draw_with(page: &RequestDetailPage, options: Value) -> Value {
    let mut all = json!({ "days": {}, "submitting": false, "cancelling": false, "alert": null });
    for (name, value) in options.as_object().unwrap() {
        all[name] = value.clone();
    }
    ask(page, "draw", all)
}

fn kinds(drawn: &Value) -> Vec<&str> {
    let actions = drawn["actions"].as_array().unwrap().iter();
    actions
        .map(|action| action["kind"].as_str().unwrap())
        .collect()
}

#[test]
fn a_title_is_drawn_with_its_facts_its_button_and_a_rail() {
    let page = title(&memory(), harbor());
    let drawn = draw(&page);
    let mut drawing = drawn["drawing"].clone();
    assert_eq!(drawing["hero"]["ratings"][0]["text"], "7.0");
    drawing["hero"]["ratings"] = Value::Null;
    let card = |id: &str, title: &str, name: &str, picture: Value, watched: bool| json!({ "id": id, "title": title, "name": name, "picture": picture, "progress": null, "watched": watched, "episodes_left": null, "badges": [] });
    assert_eq!(
        drawing,
        json!({
            "badge_style": null,
            "hero": {
                "title": "HARBOR", "subtitle": "NIGHT", "logo": null, "backdrop": "image.tmdb.org/t/p/w780/b.jpg",
                "metadata": ["2024 · 1h 58m · PG-13 · Drama · Crime", "2024 · 1h 58m · PG-13 · Drama"], "ratings": null,
                "synopsis": "A harbor.", "details": "Directed by D. Rector", "credit": "Directed by D. Rector",
            },
            "actions": [{ "kind": "request", "label": "Request", "detail": null, "progress": null, "on": false }],
            "sections": [{
                "title": "More like this", "count": null, "shape": "poster",
                "cards": [
                    card("tmdb:movie:8", "Lantern", "Lantern, In your library", json!("image.tmdb.org/t/p/w500/l.jpg"), true),
                    card("tmdb:series:10", "Mill", "Mill", Value::Null, false),
                ],
            }],
        })
    );
    assert_eq!(
        drawn["actions"],
        json!([{ "kind": "request", "label": "Request", "icon": null, "on": false, "focusable": true }])
    );
    assert_eq!(
        (&drawn["library"], &drawn["cancel"]),
        (&Value::Null, &Value::Null)
    );
    assert_eq!(
        drawn["cards"],
        json!([
            { "key": "tmdb:movie:8", "library": "m8", "type": "movie", "tmdb_id": 8 },
            { "key": "tmdb:series:10", "library": null, "type": "series", "tmdb_id": 10 },
        ])
    );
    let pictures = json!({ "keys": ["image.tmdb.org/t/p/w500/l.jpg", "image.tmdb.org/t/p/w780/b.jpg", "image.tmdb.org/t/p/w500/p.jpg"] });
    assert_eq!(
        ask(&page, "pictures", pictures),
        json!([
            "https://image.tmdb.org/t/p/w500/l.jpg",
            "https://image.tmdb.org/t/p/w780/b.jpg",
            null
        ])
    );
}

#[test]
fn a_title_alone_has_no_rail() {
    let mut detail = harbor();
    detail["recommendations"] = json!([{ "media_type": "ebook", "tmdb_id": 9 }]);
    let drawn = draw(&title(&memory(), detail));
    assert_eq!(drawn["drawing"]["sections"], json!([]));
}

#[test]
fn a_request_the_memory_learns_of_shows_at_once() {
    let memory = memory();
    let page = title(&memory, harbor());
    assert_eq!(ask(&page, "dates", Value::Null), json!([]));
    let viewer = memory.viewer(1).unwrap();
    viewer
        .state()
        .unwrap()
        .confirm(request(own("pending", "active")));

    let date = "2026-01-02T03:04:05Z";
    assert_eq!(ask(&page, "dates", Value::Null), json!([date]));
    let options = json!({ "days": { date: "2 Jan" }, "alert": "It failed." });
    let drawn = draw_with(&page, options);
    assert_eq!(kinds(&drawn), ["status", "cancel"]);
    assert_eq!(drawn["cancel"], "r1");
    let status = json!({ "kind": "status", "label": "Requested · Pending", "icon": "clock", "on": false, "focusable": false });
    assert_eq!(drawn["actions"][0], status);
    assert_eq!(drawn["drawing"]["actions"][0]["icon"], "clock");
    let hero = &drawn["drawing"]["hero"];
    assert_eq!(
        hero["details"],
        "Directed by D. Rector · Requested 2 Jan · 4K"
    );
    assert_eq!(hero["alert"], "It failed.");
    // While it is taken back the button stays, and can't be pressed again.
    let cancelling = draw_with(&page, json!({ "cancelling": true }));
    assert_eq!(kinds(&cancelling), ["status", "cancel"]);
    assert_eq!(cancelling["cancel"], Value::Null);

    // Another account or profile: none of it is theirs.
    memory.viewer(2).unwrap();
    let drawn = draw(&page);
    assert_eq!(kinds(&drawn), ["request"]);
    assert_eq!(ask(&page, "dates", Value::Null), json!([]));
    assert_eq!(ask(&page, "create", Value::Null), Value::Null);
}

#[test]
fn a_title_is_asked_for_with_what_the_server_said_of_it() {
    let page = title(&memory(), harbor());
    assert_eq!(
        ask(&page, "create", Value::Null),
        json!({
            "backdrop_path": "/b.jpg", "imdb_id": "tt7", "media_type": "movie", "overview": "A harbor.",
            "poster_path": "/p.jpg", "title": "Harbor - Night", "tmdb_id": 7, "tvdb_id": 70, "year": 2024,
        })
    );
    let bare = json!({ "media_type": "series", "tmdb_id": 8, "title": "Mill", "request": { "requestable": true } });
    assert_eq!(
        ask(&title(&memory(), bare), "create", Value::Null),
        json!({ "media_type": "series", "title": "Mill", "tmdb_id": 8 })
    );
    assert_eq!(
        kinds(&draw_with(&page, json!({ "submitting": true }))),
        ["requesting"]
    );
}

#[test]
fn a_title_that_cant_be_asked_for_now_has_nothing_to_send() {
    let nothing = |memory: &RequestsMemory, detail: Value| {
        ask(&title(memory, detail), "create", Value::Null) == Value::Null
    };
    let asked = memory();
    assert!(!nothing(&asked, harbor()));
    for (name, value) in [
        ("availability", json!("available")),
        ("request", json!({ "state": "pending" })),
        ("request", json!({ "requestable": false })),
        ("media_type", json!("audiobook")),
        ("tmdb_id", json!(0)),
    ] {
        let mut detail = harbor();
        detail[name] = value;
        assert!(nothing(&asked, detail.clone()), "{detail}");
    }
    // Requests are off.
    assert!(nothing(&RequestsMemory::default(), harbor()));

    let page = TitleId {
        media_type: "movie".into(),
        tmdb_id: 7,
    };
    let viewer = asked.viewer(1).unwrap();
    let on_its_way = viewer.begin(Write::Create(page.clone()), |_| true);
    assert!(nothing(&asked, harbor()));
    drop(on_its_way);
    assert!(!nothing(&asked, harbor()));
    let mut state = viewer.state().unwrap();
    state.hold_submission(page, Instant::now());
    drop(state);
    assert!(nothing(&asked, harbor()));
    let drawn = draw(&title(&asked, harbor()));
    assert_eq!(drawn["actions"][0]["label"], "Not confirmed yet");
}

#[test]
fn a_follows_answer_replaces_how_the_title_stands() {
    let mut detail = harbor();
    detail["request"] =
        json!({ "state": "pending", "reason": "already_requested", "request_id": "theirs" });
    let page = title(&memory(), detail);
    let edit = |page: &RequestDetailPage, state: Value| {
        let edited = page.edit("request", state.to_string().as_bytes());
        edited.unwrap().unwrap()
    };
    let follow = |page: &RequestDetailPage| {
        let action = draw(page)["actions"][1].clone();
        (action["label"].clone(), action["on"].clone())
    };
    assert_eq!(
        follow(&page),
        (json!("Notify me when available"), json!(false))
    );
    let answered = json!({ "state": "approved", "reason": "already_requested", "following": true });
    let followed = edit(&page, answered);
    assert_eq!(follow(&followed), (json!("Stop notifying me"), json!(true)));
    assert_eq!(followed.request.request_id.as_deref(), Some("theirs"));
    assert_eq!(draw(&followed)["actions"][0]["label"], "On the way");
    let left = edit(&followed, Value::Null);
    assert_eq!(
        follow(&left),
        (json!("Notify me when available"), json!(false))
    );
    assert_eq!(left.request.state.as_deref(), Some("approved"));
    assert!(page.edit("other", b"null").is_none());
}

#[test]
fn the_reader_has_the_whole_synopsis_and_the_metadata_line() {
    let reader = |overview: Value, bare: bool| {
        let mut detail = harbor();
        if bare {
            detail = json!({ "media_type": "x", "tmdb_id": 7, "title": "T", "request": {} });
        }
        detail["overview"] = overview;
        ask(&title(&memory(), detail), "reader", Value::Null)
    };
    assert_eq!(
        reader(json!(" A harbor. "), false),
        json!({
            "title": "Harbor - Night", "facts": "2024 · 1h 58m · PG-13 · Drama · Crime · TMDB 7.0", "tagline": null,
            "synopsis": " A harbor. ",
        })
    );
    assert_eq!(reader(json!(" "), false), Value::Null);
    assert_eq!(reader(json!("Text"), true)["facts"], Value::Null);
}
