//! What the comparison with C# (TitleFeedTests.cs) does not see: the calls that are new in Rust.

use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

use super::*;
use crate::api::Stop;
use crate::catalog::{Page, TitleState};
use crate::landing_calls::tests::{api, ok};
use crate::test_http::{Reply, Request, TestServer};

const SERIES: &str = "/api/v2/catalog/items/s";
const EPISODE: &str = "/api/v2/catalog/items/e";
const SEASONS: &str = "/api/v2/catalog/series/s/seasons";
const FIRST: &str = "/api/v2/catalog/series/s/seasons/1/episodes";
const SECOND: &str = "/api/v2/catalog/series/s/seasons/2/episodes";

fn answer(request: &Request) -> Reply {
    ok(match request.path() {
        SERIES => json!({ "content_id": "s", "type": "series", "versions": [{ "file_id": "1" }] }),
        EPISODE => json!({ "content_id": "e", "type": "episode" }),
        SEASONS => json!({ "items": [{ "season_number": 2 }, { "season_number": 1 }] }),
        FIRST => json!({ "items": [{ "content_id": "a" }, { "content_id": "b" }] }),
        SECOND => json!({ "items": [{ "content_id": "c" }] }),
        path => panic!("nothing asks for {path}"),
    })
}

fn read(server: &TestServer, arguments: Value) -> Result<TitleState, ApiError> {
    let arguments = serde_json::from_value(arguments).unwrap();
    state(api(server, &Stop::default()), &arguments)
}

fn a_series() -> Value {
    json!({ "id": "s", "series": "s", "playing": "e", "seasons": [1, 2], "backdrop_width": 1920 })
}

#[test]
fn a_titles_state_is_read_at_once() {
    let arrived = (Mutex::new(0), Condvar::new());
    let server = TestServer::start(move |request| {
        // Nothing is answered before all five have arrived.
        let mut number = arrived.0.lock().unwrap();
        *number += 1;
        arrived.1.notify_all();
        let wait = Duration::from_secs(10);
        let all = arrived.1.wait_timeout_while(number, wait, |n| *n < 5);
        if all.unwrap().1.timed_out() {
            return Reply::status(400);
        }
        answer(request)
    });
    let state = read(&server, a_series()).unwrap();
    assert_eq!(state.title.content_id, "s");
    assert_eq!(state.playing.unwrap().content_id, "e");
    let numbers: Vec<i64> = state.seasons.iter().map(|season| season.number).collect();
    assert_eq!(numbers, [1, 2]);
    let episodes = state.episodes.iter().map(|(season, episodes)| {
        let ids = episodes.iter().map(|episode| episode.content_id.as_str());
        (*season, ids.collect::<Vec<_>>())
    });
    let episodes: Vec<_> = episodes.collect();
    assert_eq!(episodes, [(1, vec!["a", "b"]), (2, vec!["c"])]);
}

#[test]
fn a_title_without_seasons_reads_itself_only() {
    let server = TestServer::start(answer);
    let alone =
        json!({ "id": "s", "series": null, "playing": null, "seasons": [], "backdrop_width": 1 });
    let state = read(&server, alone).unwrap();
    assert!(state.playing.is_none() && state.seasons.is_empty() && state.episodes.is_empty());
    assert_eq!(server.requests().len(), 1);
}

#[test]
fn one_failed_read_fails_the_state() {
    for failing in [SERIES, EPISODE, SEASONS, FIRST, SECOND] {
        let server = TestServer::start(move |request| match request.path() {
            path if path == failing => Reply::status(404),
            _ => answer(request),
        });
        let refused = read(&server, a_series()).unwrap_err();
        assert!(matches!(refused, ApiError::Refused(refusal) if refusal.status == 404));
    }
}

#[test]
fn a_rejected_login_goes_before_another_error() {
    let server = TestServer::start(|request| match request.path() {
        SECOND => Reply::status(401),
        _ => Reply::status(404),
    });
    let refused = read(&server, a_series()).unwrap_err();
    assert!(refused.is_login_rejected());
}

/// C# keeps each title with its files; the state itself is only for the page.
#[test]
fn a_states_titles_become_pages_of_their_own() {
    let server = TestServer::start(answer);
    let mut arguments = a_series();
    let state =
        |arguments: &Value| Page::TitleState(Box::new(read(&server, arguments.clone()).unwrap()));
    let both = state(&arguments);
    let title = both.edit(None, "title", b"null").unwrap();
    drop(both);
    let files = title.call("files", b"null").unwrap();
    let files: Vec<String> = serde_json::from_slice(&files).unwrap();
    assert!(files[0].starts_with("  version file=1 "));

    arguments["playing"] = Value::Null;
    let alone = state(&arguments);
    assert!(alone.edit(None, "playing", b"null").is_err());
    assert!(alone.edit(None, "flags", b"null").is_err());
    assert!(alone.call("rows", b"null").is_err());
}

#[test]
fn the_facts_of_a_state_are_its_titles() {
    let server = TestServer::start(answer);
    let state = read(&server, a_series()).unwrap();
    let facts = serde_json::to_value(StateFacts::from(&state)).unwrap();
    let title = |title: &Arc<Title>| serde_json::to_value(title.as_ref()).unwrap();
    assert_eq!(facts["title"], title(&state.title));
    assert_eq!(facts["playing"], title(state.playing.as_ref().unwrap()));
}

/// Every read of a page opened from a library says so; the server decides what that changes.
#[test]
fn a_pages_reads_name_the_library_it_was_opened_from() {
    let answer = |request: &Request| match request.path() {
        EPISODE => {
            ok(json!({ "content_id": "e", "type": "episode", "versions": [{ "file_id": "2" }] }))
        }
        _ => answer(request),
    };
    let targets = |arguments: Value| {
        let server = TestServer::start(answer);
        read(&server, arguments).unwrap();
        let requests = server.requests().into_iter();
        requests.map(|request| request.target).collect::<Vec<_>>()
    };
    let mut arguments = a_series();
    let named = |target: &String| target.contains("library_id");
    assert!(!targets(arguments.clone()).iter().any(named));
    arguments["library_id"] = json!("7");
    let targets = targets(arguments);
    assert_eq!(targets.len(), 5);
    let named = |target: &String| target.ends_with("library_id=7");
    assert!(targets.iter().all(named), "{targets:?}");
}

/// An episode of the library's series may have its files in another one; a series has none of its own.
#[test]
fn a_title_with_no_file_in_its_library_is_read_with_every_file() {
    let read = |id: &str, library: Option<&str>| {
        let server = TestServer::start(|request| {
            let kind = match request.path() {
                SERIES => "series",
                _ => "episode",
            };
            let has_files = kind == "episode" && !request.target.contains("library_id");
            let files = if has_files {
                json!([{ "file_id": "1" }])
            } else {
                json!([])
            };
            ok(json!({ "content_id": "x", "type": kind, "versions": files }))
        });
        let arguments = json!({ "id": id, "library_id": library, "backdrop_width": 1 });
        let arguments = serde_json::from_value(arguments).unwrap();
        let title = title(api(&server, &Stop::default()), &arguments).unwrap();
        (title.versions().len(), server.requests().len())
    };
    assert_eq!(read("e", Some("7")), (1, 2));
    assert_eq!(read("e", None), (1, 1));
    assert_eq!(read("s", Some("7")), (0, 1));
}

/// Servers from before December 2026 have no title under a library that doesn't hold it.
#[test]
fn what_an_older_server_does_not_find_in_the_library_is_read_from_anywhere() {
    let server = TestServer::start(|request| match request.target.contains("library_id") {
        true => Reply::status(404),
        false => answer(request),
    });
    let mut arguments = a_series();
    arguments["library_id"] = json!("7");
    let state = read(&server, arguments).unwrap();
    assert_eq!((state.seasons.len(), state.episodes.len()), (2, 2));
    assert_eq!(server.requests().len(), 10);

    let refusing = TestServer::start(|_| Reply::status(403));
    let arguments = json!({ "series_id": "s", "library_id": "7" });
    let arguments = serde_json::from_value(arguments).unwrap();
    let refused = seasons(api(&refusing, &Stop::default()), &arguments).unwrap_err();
    assert!(matches!(refused, ApiError::Refused(refusal) if refusal.status == 403));
    assert_eq!(refusing.requests().len(), 1);
}

mod season_episodes {
    use super::*;

    const GAPS: &str = "/api/v2/catalog/items/season-1/unavailable-episodes";

    /// The ids of the season's episodes and of those without a file.
    fn read(server: &TestServer, season_id: &str) -> Result<[Vec<String>; 2], ApiError> {
        let arguments = json!({ "series_id": "s", "season": 1, "season_id": season_id,
            "library_id": "3", "native": true });
        let arguments = serde_json::from_value(arguments).unwrap();
        let season = season_episodes(api(server, &Stop::default()), &arguments)?;
        let episodes = season.episodes.iter().map(|one| one.content_id.clone());
        let gaps = season.gaps.iter().map(|one| one.content_id.clone());
        Ok([episodes.collect(), gaps.collect()])
    }

    fn with_gaps(reply: impl Fn() -> Reply + Send + Sync + 'static) -> TestServer {
        TestServer::start(move |request| match request.path() {
            GAPS => reply(),
            _ => answer(request),
        })
    }

    #[test]
    fn come_with_those_that_have_no_file() {
        let server = with_gaps(|| {
            ok(
                json!({ "items": [{ "content_id": "g", "episode_number": 3, "air_date": "2027-01-01" }] }),
            )
        });
        assert_eq!(
            read(&server, "season-1").unwrap(),
            [vec!["a", "b"], vec!["g"]]
        );
        let targets = server.requests().into_iter().map(|request| request.target);
        let gaps = targets.into_iter().find(|target| target.starts_with(GAPS));
        assert_eq!(
            gaps.unwrap(),
            format!("{GAPS}?still_width=360&library_id=3")
        );
        // Nothing asks for those of a season the server gave no id.
        let server = TestServer::start(answer);
        assert_eq!(read(&server, "").unwrap(), [vec!["a", "b"], vec![]]);
        assert_eq!(server.requests().len(), 1);
    }

    #[test]
    fn come_alone_when_the_server_cannot_name_the_others() {
        for reply in [
            (|| Reply::status(404)) as fn() -> Reply,
            || Reply::status(500),
            || ok(json!("no list")),
        ] {
            let read = read(&with_gaps(reply), "season-1").unwrap();
            assert_eq!(read, [vec!["a", "b"], vec![]]);
        }
        // But a rejected login is renewed, whichever read was told.
        let refused = read(&with_gaps(|| Reply::status(401)), "season-1").unwrap_err();
        assert!(refused.is_login_rejected());
    }
}
