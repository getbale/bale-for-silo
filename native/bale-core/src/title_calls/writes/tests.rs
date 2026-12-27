//! A title's flags as the server is asked to change them.

use super::*;
use crate::api::Stop;
use crate::landing_calls::tests::api;
use crate::test_http::{Reply, TestServer};

/// Ids as the server makes them, and one that has everything in it that a path can't hold.
const IDS: [(&str, &str); 3] = [
    ("m", "m"),
    ("series:show-S01", "series%3Ashow-S01"),
    ("a b/c?d=\u{e9}&%41", "a%20b%2Fc%3Fd%3D%C3%A9%26%2541"),
];

const FLAGS: [(Flag, &str, &str); 3] = [
    (Flag::Watchlist, "watchlist", "PUT"),
    (Flag::Favorite, "favorites", "PUT"),
    (Flag::Watched, "watched", "POST"),
];

fn flag(id: &str, flag: Flag, on: bool) -> FlagArguments {
    let id = id.to_owned();
    FlagArguments { id, flag, on }
}

fn reply(status: u16, body: &str) -> Reply {
    Reply::Full {
        status,
        headers: Vec::new(),
        body: body.as_bytes().to_vec(),
    }
}

/// The server expands a season's and a series' id to their episodes.
#[test]
fn every_flag_is_set_and_taken_back_at_its_own_address() {
    let server = TestServer::start(|_| Reply::status(204));
    let stop = Stop::default();
    for (id, in_path) in IDS {
        for (what, address, sets) in FLAGS {
            for on in [true, false] {
                set_flag(api(&server, &stop), &flag(id, what, on)).unwrap();
                let request = server.requests().pop().unwrap();
                let method = if on { sets } else { "DELETE" };
                let target = format!("/api/v2/{address}/{in_path}");
                assert_eq!((request.method.as_str(), request.target), (method, target));
                assert!(request.body.is_empty());
                // The server refuses with 406 a request that takes nothing but a problem document.
                let accepts = request.headers.iter().any(|(name, value)| {
                    name.eq_ignore_ascii_case("accept") && value == "application/json"
                });
                assert!(accepts, "{:?}", request.headers);
            }
        }
    }
}

#[test]
fn a_change_is_taken_with_any_answer_of_success_and_else_refused() {
    let stop = Stop::default();
    for (what, ..) in FLAGS {
        for on in [true, false] {
            for (status, body, is_taken) in [
                (204, "", true),
                (200, "{}", true),
                (403, r#"{"title":"Forbidden"}"#, false),
                (404, r#"{"title":"Not found"}"#, false),
                (500, r#"{"title":"Down"}"#, false),
            ] {
                let server = TestServer::start(move |_| reply(status, body));
                match set_flag(api(&server, &stop), &flag("m", what, on)) {
                    Ok(()) => assert!(is_taken, "{status}"),
                    Err(ApiError::Refused(refusal)) => {
                        assert_eq!((refusal.status, is_taken), (status, false));
                    }
                    Err(error) => panic!("{error:?}"),
                }
            }
        }
    }
}

/// Only 404 and an empty answer say that it is none.
#[test]
fn an_episode_is_a_favorite_when_the_server_has_an_entry_of_it() {
    let stop = Stop::default();
    for (status, body, expected) in [
        (200, r#"{"item_id":"e"}"#, Some(true)),
        (200, "{}", Some(true)),
        (200, "null", Some(true)),
        (200, "", Some(false)),
        (204, "", Some(false)),
        (404, r#"{"title":"Not found"}"#, Some(false)),
        (404, "", Some(false)),
        (403, r#"{"title":"No"}"#, None),
        (500, r#"{"title":"Down"}"#, None),
        (200, "<html>", None),
    ] {
        for (id, in_path) in IDS {
            let server = TestServer::start(move |_| reply(status, body));
            let id = id.to_owned();
            let read = is_favorite(api(&server, &stop), &FavoriteArguments { id });
            assert_eq!(read.ok(), expected, "{status} {body}");
            let request = server.requests().pop().unwrap();
            let target = format!("/api/v2/favorites/{in_path}");
            assert_eq!((request.method.as_str(), request.target), ("GET", target));
        }
    }
}

#[test]
fn a_stopped_change_sends_nothing() {
    let server = TestServer::start(|_| Reply::status(204));
    let stop = Stop::default();
    stop.stop();
    let written = set_flag(api(&server, &stop), &flag("m", Flag::Watched, true));
    assert!(matches!(written, Err(ApiError::Stopped)));
    let id = "m".to_owned();
    let read = is_favorite(api(&server, &stop), &FavoriteArguments { id });
    assert!(matches!(read, Err(ApiError::Stopped)));
    assert!(server.requests().is_empty());
}
