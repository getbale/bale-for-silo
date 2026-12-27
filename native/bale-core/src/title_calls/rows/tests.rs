//! The titles like another one. The collections that hold a title are compared with C# (TitleFeedTests.Rows.cs).

use serde_json::{Value, json};

use super::*;
use crate::api::Stop;
use crate::landing_calls::tests::api;
use crate::test_http::{Reply, Request, TestServer};

/// The ids of the cards, and what was asked for.
fn similar_to(id: &str, body: impl Into<Vec<u8>>) -> (Vec<String>, Vec<Request>) {
    let body = body.into();
    let server = TestServer::start(move |_| Reply::ok(body.clone()));
    let arguments = SimilarArguments { id: id.to_owned() };
    let page = similar(api(&server, &Stop::default()), &arguments).unwrap();
    let ids = page.cards().map(|card| card.content_id.clone()).collect();
    (ids, server.requests())
}

#[test]
fn similar_titles_are_those_tv_can_open_each_once() {
    let title = |id: &str, kind: &str| json!({ "content_id": id, "type": kind });
    let items = json!([
        title("m", "movie"),
        title("z", "movie"),
        title("b", "ebook"),
        title("b", "movie"),
        { "type": "movie" },
        title(" ", "movie"),
        title("a", "audiobook"),
        title("z", "movie"),
    ]);
    let (ids, asked) = similar_to("m", json!({ "items": items }).to_string());
    assert_eq!(ids, ["z", "b", "a"]);
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].path(), "/api/v2/recommendations/similar/m");
    let query = asked[0].target.split_once('?').unwrap().1;
    let mut parameters: Vec<&str> = query.split('&').collect();
    parameters.sort_unstable();
    assert_eq!(parameters, ["limit=12", "poster_width=260"]);
}

#[test]
fn an_answer_without_titles_has_no_row() {
    let itself = json!({ "items": [{ "content_id": "m", "type": "movie" }] }).to_string();
    for body in [itself.as_str(), r#"{"items":null}"#, "{}", "null", "[]", ""] {
        assert_eq!(similar_to("m", body).0, Vec::<String>::new(), "{body}");
    }
}

#[test]
fn an_id_stays_one_part_of_the_path() {
    let (_, asked) = similar_to("a b/c?d=é&%41", "{}");
    let path = "/api/v2/recommendations/similar/a%20b%2Fc%3Fd%3D%C3%A9%26%2541";
    assert_eq!(asked[0].path(), path);
}

#[test]
fn refused_similar_titles_keep_the_servers_words() {
    let words: Value = json!({ "title": "Not found", "detail": "No such title" });
    for status in [404, 500] {
        let body = words.to_string().into_bytes();
        let server = TestServer::start(move |_| Reply::Full {
            status,
            headers: vec![("Content-Type".into(), "application/problem+json".into())],
            body: body.clone(),
        });
        let arguments = SimilarArguments { id: "m".into() };
        let refused = similar(api(&server, &Stop::default()), &arguments);
        let Err(ApiError::Refused(refusal)) = refused else {
            panic!("{status} is no answer");
        };
        assert_eq!(refusal.status, status);
        assert_eq!(refusal.problem.detail.as_deref(), Some("No such title"));
    }
}
