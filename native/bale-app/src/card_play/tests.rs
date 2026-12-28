use bale_core::api::{Api, ApiError, Stop};
use bale_core::session_memory::Memory;
use bale_core::test_http::{Reply, TestServer};
use serde_json::{Value, json};

use super::{CardPlay, Playable};
use crate::page::Call as _;

fn film() -> Value {
    json!({ "content_id": "film", "type": "movie", "title": "Night Drive", "versions": [{ "file_id": "42",
        "resolution": "1080p", "audio_tracks": [{ "language": "eng", "codec": "aac", "channels": 2 }],
        "subtitle_tracks": [] }] })
}

/// A server that has this title and refuses everything else.
fn server(title: Value) -> TestServer {
    TestServer::start(move |request| match request.target.contains("/film") {
        true => Reply::Full {
            status: 200,
            headers: vec![("Content-Type".to_owned(), "application/json".to_owned())],
            body: title.to_string().into_bytes(),
        },
        false => Reply::status(404),
    })
}

fn play(server: &TestServer, memory: &Memory) -> Result<Playable, ApiError> {
    let call = CardPlay {
        content_id: "film".to_owned(),
        library: Some("9".to_owned()),
        audio_language: None,
        display_match: None,
    };
    let headers = [("X-Profile-Id".to_owned(), "own".to_owned())];
    let api = Api {
        server: &server.base,
        headers: &headers,
        stop: &Stop::default(),
    };
    call.make(api, memory)
}

#[test]
fn a_film_starts_with_auto_even_when_the_viewers_settings_cant_be_read() {
    let server = server(film());
    let (title, launch) = play(&server, &Memory::default()).unwrap().unwrap();
    assert_eq!(title.content_id, "film");
    // The server resolves the tracks nobody picked.
    assert_eq!((launch.file_id, launch.audio_index), (None, None));
    assert!(!launch.starts_over);
}

#[test]
fn the_title_is_read_afresh_each_time() {
    let server = server(film());
    let memory = Memory::default();
    let titles = || {
        let requests = server.requests();
        let title = |request: &&bale_core::test_http::Request| request.target.contains("/film");
        requests.iter().filter(title).count()
    };
    play(&server, &memory).unwrap();
    let first = titles();
    play(&server, &memory).unwrap();
    assert_eq!(titles(), 2 * first);
}

#[test]
fn a_series_never_plays_itself() {
    let server = server(json!({ "content_id": "film", "type": "series", "title": "Harbor" }));
    assert!(play(&server, &Memory::default()).unwrap().is_none());
}

#[test]
fn a_title_that_cant_be_read_is_an_error() {
    let server = TestServer::start(|_| Reply::status(500));
    assert!(play(&server, &Memory::default()).is_err());
}
