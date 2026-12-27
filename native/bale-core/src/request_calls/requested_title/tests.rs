use super::*;
use crate::catalog::wire;
use crate::request_calls::memory::tests::request;
use crate::request_calls::memory::{Features, RequestsMemory, Write};
use crate::request_detail::{ActionKind, StatusIcon};
use serde_json::{Value, json};

/// The title for the viewer 1.
pub fn title(memory: &RequestsMemory, detail: Value) -> RequestedTitle {
    let detail: RequestDetail = wire::read(detail.to_string().as_bytes()).unwrap();
    let id = TitleId {
        media_type: detail.media_type.clone().unwrap(),
        tmdb_id: detail.tmdb_id.unwrap(),
    };
    RequestedTitle::new(memory.viewer(1).unwrap(), id, detail)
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

/// Of one who has requested something.
fn memory_with(own: Value) -> RequestsMemory {
    let memory = memory();
    let viewer = memory.viewer(1).unwrap();
    viewer.state().unwrap().confirm(request(own));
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

/// `harbor`, of which the server says this.
fn stands(request: Value) -> Value {
    let mut harbor = harbor();
    harbor["request"] = request;
    harbor
}

/// The viewer's request for `harbor`.
fn own(state: &str, outcome: &str) -> Value {
    json!({
        "id": "r1", "media_type": "movie", "tmdb_id": 7, "state": state, "status": "pending", "outcome": outcome,
        "created_at": "2026-01-02T03:04:05Z", "targets": [{ "quality": "4K" }],
    })
}

fn show(title: &RequestedTitle) -> Shown {
    title.shown(Doing::default())
}

/// The buttons: their kinds and labels.
fn buttons(shown: &Shown) -> Vec<(ActionKind, &str)> {
    let actions = shown.actions.iter();
    actions
        .map(|action| (action.kind, action.label.as_str()))
        .collect()
}

const REQUEST: (ActionKind, &str) = (ActionKind::Request, "Request");
const CANCEL: (ActionKind, &str) = (ActionKind::Cancel, "Cancel request");
const NOTIFY: (ActionKind, &str) = (ActionKind::Follow { on: false }, "Notify me when available");
const STOP: (ActionKind, &str) = (ActionKind::Follow { on: true }, "Stop notifying me");

fn clock(label: &str) -> (ActionKind, &str) {
    (ActionKind::Status(StatusIcon::Clock), label)
}

fn download(label: &str) -> (ActionKind, &str) {
    (ActionKind::Status(StatusIcon::Download), label)
}

fn info(label: &str) -> (ActionKind, &str) {
    (ActionKind::Status(StatusIcon::Info), label)
}

#[test]
fn a_title_shows_its_facts_its_button_and_more_like_it() {
    let page = title(&memory(), harbor());
    let shown = show(&page);
    assert_eq!(buttons(&shown), [REQUEST]);
    assert_eq!((&shown.library, &shown.cancel), (&None, &None));
    let hero = page.hero(&shown, "");
    assert_eq!((&*hero.title, &*hero.subtitle), ("HARBOR", "NIGHT"));
    assert_eq!(hero.backdrop, Some("image.tmdb.org/t/p/w780/b.jpg"));
    assert_eq!(hero.logo, None);
    assert_eq!(
        hero.metadata,
        [
            "2024 · 1h 58m · PG-13 · Drama · Crime",
            "2024 · 1h 58m · PG-13 · Drama"
        ]
    );
    assert_eq!(hero.ratings[0].text, "7.0");
    assert_eq!(hero.synopsis, "A harbor.");
    assert_eq!(
        (&*hero.details, hero.credit, hero.alert),
        ("Directed by D. Rector", "Directed by D. Rector", "")
    );

    let cards = page.recommendations().iter();
    let cards = cards.map(|card| {
        let face = card.face();
        let name = face.name.into_owned();
        (card.key.as_str(), name, face.watched, card.library())
    });
    assert_eq!(
        cards.collect::<Vec<_>>(),
        [
            (
                "tmdb:movie:8",
                "Lantern, In your library".into(),
                true,
                Some("m8")
            ),
            ("tmdb:series:10", "Mill".into(), false, None),
        ]
    );
    let keys = [
        "image.tmdb.org/t/p/w500/l.jpg",
        "image.tmdb.org/t/p/w780/b.jpg",
        "image.tmdb.org/t/p/w500/p.jpg",
    ];
    let pictures = page.pictures(keys.map(str::to_owned).into()).into_iter();
    let urls = pictures.map(|(_, address)| Some(address?.url().to_owned()));
    assert_eq!(
        urls.collect::<Vec<_>>(),
        [
            Some("https://image.tmdb.org/t/p/w500/l.jpg".into()),
            Some("https://image.tmdb.org/t/p/w780/b.jpg".into()),
            None
        ]
    );
}

#[test]
fn only_titles_that_can_be_requested_are_more_like_it() {
    let mut detail = harbor();
    detail["recommendations"] =
        json!([{ "media_type": "ebook", "tmdb_id": 9 }, { "media_type": "person", "tmdb_id": 4 }]);
    assert!(title(&memory(), detail).recommendations().is_empty());
}

#[test]
fn the_pill_says_how_the_viewers_request_stands() {
    for (state, status, outcome, pill) in [
        (
            json!("pending"),
            "completed",
            "failed",
            clock("Requested · Pending"),
        ),
        (
            json!("approved"),
            "queued",
            "active",
            download("Queued for download"),
        ),
        (
            json!("processing"),
            "completed",
            "active",
            download("Adding to your library"),
        ),
        (
            json!("partially_available"),
            "downloading",
            "active",
            download("Partly in your library"),
        ),
        (
            json!("available"),
            "downloading",
            "active",
            info("In your library"),
        ),
        (json!("declined"), "pending", "active", info("Declined")),
        (json!("failed"), "pending", "active", info("Request failed")),
        (json!("cancelled"), "pending", "active", info("Unavailable")),
        (Value::Null, "pending", "declined", info("Declined")),
        (Value::Null, "completed", "active", info("In your library")),
        (
            json!("future_state"),
            "downloading",
            "active",
            download("Downloading"),
        ),
        (
            Value::Null,
            "future_status",
            "active",
            download("On the way"),
        ),
    ] {
        let mut mine = own("", outcome);
        (mine["state"], mine["status"]) = (state, json!(status));
        // The server names the viewer's request, and says nothing else of the title.
        let page = title(&memory_with(mine), stands(json!({ "request_id": "r1" })));
        assert_eq!(buttons(&show(&page))[0], pill, "{status} {outcome}");
    }
}

#[test]
fn a_library_title_is_opened_unless_more_of_it_is_on_its_way() {
    let library = |request: Value| {
        let mut detail = stands(request);
        detail["availability"] = json!("available");
        detail["library_content_id"] = json!("m7");
        show(&title(&memory(), detail))
    };
    let shown = library(json!({ "state": "processing", "status": "completed" }));
    assert_eq!(buttons(&shown), [download("Adding to your library")]);
    assert_eq!(shown.library, None);
    for state in ["future_state", "available"] {
        let shown = library(json!({ "state": state, "reason": "already_requested" }));
        assert_eq!(
            buttons(&shown),
            [(ActionKind::OpenInLibrary, "Open in Library")]
        );
        assert_eq!(shown.library.as_deref(), Some("m7"));
    }
    // Nobody says which title of the library it is.
    let page = title(&memory(), stands(json!({ "state": "available" })));
    assert_eq!(buttons(&show(&page)), [info("In your library")]);
}

#[test]
fn a_title_that_cant_be_requested_says_why() {
    let page = title(&memory(), stands(json!({ "reason": "quota_exceeded" })));
    assert_eq!(buttons(&show(&page)), [info("Request limit reached")]);
}

#[test]
fn a_request_the_memory_learns_of_shows_at_once() {
    let memory = memory();
    let page = title(&memory, harbor());
    assert_eq!(page.requested_at(), None);
    let viewer = memory.viewer(1).unwrap();
    viewer
        .state()
        .unwrap()
        .confirm(request(own("pending", "active")));

    assert_eq!(page.requested_at().as_deref(), Some("2026-01-02T03:04:05Z"));
    let shown = page.shown(Doing {
        day: Some("2 Jan"),
        ..Doing::default()
    });
    assert_eq!(buttons(&shown), [clock("Requested · Pending"), CANCEL]);
    assert_eq!(shown.cancel.as_deref(), Some("r1"));
    let hero = page.hero(&shown, "It failed.");
    assert_eq!(
        (&*hero.details, hero.alert),
        ("Directed by D. Rector · Requested 2 Jan · 4K", "It failed.")
    );
    // While it is taken back the button stays, and can't be pressed again.
    let cancelling = page.shown(Doing {
        cancelling: true,
        ..Doing::default()
    });
    assert_eq!(buttons(&cancelling), buttons(&shown));
    assert_eq!(cancelling.cancel, None);

    // Another account or profile: none of it is theirs.
    memory.viewer(2).unwrap();
    assert_eq!(buttons(&show(&page)), [REQUEST]);
    assert_eq!(page.requested_at(), None);
    assert_eq!(page.new_request(), None);
    assert!(!page.is_enabled());
}

#[test]
fn a_cancellation_nobody_confirmed_takes_its_button_away() {
    let memory = memory_with(own("pending", "active"));
    let page = title(&memory, harbor());
    let viewer = memory.viewer(1).unwrap();
    let mut state = viewer.state().unwrap();
    let mine = Arc::clone(state.request("r1").unwrap());
    state.hold_cancellation(&mine, Instant::now());
    drop(state);
    let shown = show(&page);
    assert_eq!(buttons(&shown), [clock("Requested · Pending")]);
    assert_eq!(shown.cancel, None);
}

#[test]
fn only_an_ended_request_can_be_made_again() {
    let under_way = title(&memory_with(own("processing", "active")), harbor());
    assert_eq!(buttons(&show(&under_way)), [download("On the way")]);
    assert_eq!(under_way.new_request(), None);

    let mut declined = own("declined", "declined");
    declined["outcome_reason"] = json!("quota_exceeded");
    let memory = memory_with(declined);
    let ended = title(&memory, harbor());
    let shown = show(&ended);
    assert_eq!(
        buttons(&shown),
        [(ActionKind::RequestAgain, "Request Again")]
    );
    assert_eq!(
        shown.details,
        "Directed by D. Rector · Declined · Request limit reached"
    );
    assert!(ended.new_request().is_some());

    // It came all the same.
    let landed = show(&title(&memory, stands(json!({ "state": "available" }))));
    assert_eq!(buttons(&landed), [info("In your library")]);
    assert_eq!(landed.details, "Directed by D. Rector");
}

#[test]
fn someone_elses_request_can_be_followed() {
    let theirs = |more: Value| {
        let mut request = json!({ "state": "pending", "reason": "already_requested" });
        let more = more.as_object().unwrap().clone();
        request.as_object_mut().unwrap().extend(more);
        stands(request)
    };
    let shown = |detail| show(&title(&memory(), detail));
    let waiting = shown(theirs(json!({})));
    assert_eq!(buttons(&waiting), [clock("Requested · Pending"), NOTIFY]);
    assert_eq!(
        waiting.details,
        "Directed by D. Rector · Requested by another member"
    );
    let followed = shown(theirs(json!({ "following": true, "state": "processing" })));
    assert_eq!(buttons(&followed), [download("On the way"), STOP]);
    let own = shown(theirs(json!({ "requested_by_viewer": true })));
    assert_eq!(buttons(&own), [clock("Requested · Pending")]);

    // On a server without it.
    let memory = memory();
    let page = title(&memory, theirs(json!({})));
    let viewer = memory.viewer(1).unwrap();
    let only_requests = Features {
        enabled: true,
        ..Features::default()
    };
    viewer.state().unwrap().set_features(only_requests);
    assert_eq!(buttons(&show(&page)), [clock("Requested · Pending")]);
}

#[test]
fn the_details_line_ends_with_why_the_request_failed() {
    for (reason, details) in [
        ("quota_exceeded", "Request failed · Request limit reached"),
        ("future_code", "Request failed"),
        (
            "one or more targets failed",
            "Request failed · One or more targets failed",
        ),
    ] {
        let mut failed = own("failed", "failed");
        failed["last_error"] = json!(reason);
        let shown = show(&title(&memory_with(failed), harbor()));
        assert_eq!(shown.details, format!("Directed by D. Rector · {details}"));
    }
}

#[test]
fn a_title_is_asked_for_with_what_the_server_said_of_it() {
    let page = title(&memory(), harbor());
    let asked = |page: &RequestedTitle| serde_json::to_value(page.new_request()).unwrap();
    assert_eq!(
        asked(&page),
        json!({
            "backdrop_path": "/b.jpg", "imdb_id": "tt7", "media_type": "movie", "overview": "A harbor.",
            "poster_path": "/p.jpg", "title": "Harbor - Night", "tmdb_id": 7, "tvdb_id": 70, "year": 2024,
        })
    );
    let bare = json!({ "media_type": "series", "tmdb_id": 8, "title": "Mill", "request": { "requestable": true } });
    assert_eq!(
        asked(&title(&memory(), bare)),
        json!({ "media_type": "series", "title": "Mill", "tmdb_id": 8 })
    );
    let submitting = page.shown(Doing {
        submitting: true,
        ..Doing::default()
    });
    assert_eq!(
        buttons(&submitting),
        [(ActionKind::Requesting, "Requesting…")]
    );
}

#[test]
fn a_title_that_cant_be_asked_for_now_has_nothing_to_send() {
    let nothing =
        |memory: &RequestsMemory, detail: Value| title(memory, detail).new_request().is_none();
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
    let off = RequestsMemory::default();
    assert!(nothing(&off, harbor()));
    assert!(!title(&off, harbor()).is_enabled() && title(&asked, harbor()).is_enabled());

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
    let shown = show(&title(&asked, harbor()));
    assert_eq!(buttons(&shown), [clock("Not confirmed yet")]);
}

#[test]
fn a_follows_answer_replaces_how_the_title_stands() {
    let page = title(
        &memory(),
        stands(
            json!({ "state": "pending", "reason": "already_requested", "request_id": "theirs" }),
        ),
    );
    assert_eq!(buttons(&show(&page))[1], NOTIFY);
    let followed = page.with_follow(Some(MediaState {
        state: Some("approved".into()),
        reason: Some("already_requested".into()),
        following: Some(true),
        ..MediaState::default()
    }));
    assert_eq!(buttons(&show(&followed)), [download("On the way"), STOP]);
    assert_eq!(followed.request.request_id.as_deref(), Some("theirs"));
    let left = followed.with_follow(None);
    assert_eq!(buttons(&show(&left)), [download("On the way"), NOTIFY]);
}

#[test]
fn the_reader_has_the_whole_synopsis_and_the_metadata_line() {
    let with = |mut detail: Value, overview: &str| {
        detail["overview"] = json!(overview);
        title(&memory(), detail)
    };
    let page = with(harbor(), " A harbor. ");
    assert_eq!(
        page.reader(),
        Some(ReaderContent {
            title: "Harbor - Night",
            facts: Some("2024 · 1h 58m · PG-13 · Drama · Crime · TMDB 7.0".into()),
            tagline: None,
            synopsis: " A harbor. ",
        })
    );
    assert_eq!(with(harbor(), " ").reader(), None);
    let bare = json!({ "media_type": "x", "tmdb_id": 7, "title": "T", "request": {} });
    assert_eq!(with(bare, "Text").reader().unwrap().facts, None);
}
