//! What the comparison with C# (HomeSectionsFeedTests.cs) does not see.

use serde_json::{Value, json};

use super::*;
use crate::grid_calls::tests::together;
use crate::landing_calls::tests::ok;
use crate::settings_calls::tests::asked;
use crate::test_http::{Reply, Request, TestServer};

const RECIPES: &str = "/api/v2/sections/recipes";
const OWN: &str = "/api/v2/collections";
const LIBRARIES: &str = "/api/v2/user/libraries";
const FILMS: &str = "/api/v2/library/1/collections";
const SHOWS: &str = "/api/v2/library/2/collections";

fn everything(request: &Request) -> Reply {
    ok(match request.path() {
        RECIPES => json!({ "categories": [{ "category": "popular",
            "recipes": [{ "type": "trending", "presets": [{ "key": "trending" }] }] }] }),
        OWN => json!({ "items": [{ "id": "u1", "name": "Mine", "item_count": 3 }] }),
        LIBRARIES => json!({ "items": [{ "id": "1", "type": "movies", "name": "Films" },
            { "id": "2", "type": "series", "name": "Shows" }] }),
        FILMS => json!({ "groups": [{ "kind": "user_collections",
            "collections": [{ "id": "u1", "title": "Mine" }, { "id": "u2", "title": "Shared" }] }] }),
        SHOWS => json!({ "collections": [{ "id": "c1", "title": "Sagas" }] }),
        path => panic!("{path}"),
    })
}

fn read(server: &TestServer) -> Result<Value, ApiError> {
    asked(server, choices).0
}

fn texts<'a>(choices: &'a Value, list: &str, field: &str) -> Vec<&'a str> {
    let entries = choices[list].as_array().unwrap().iter();
    entries
        .map(|entry| entry[field].as_str().unwrap())
        .collect()
}

#[test]
fn the_sources_are_read_at_once_and_then_the_libraries_collections() {
    for (count, paths) in [
        (3, [RECIPES, OWN, LIBRARIES].as_slice()),
        (2, &[FILMS, SHOWS]),
    ] {
        let choices = read(&together(count, paths, everything)).unwrap();
        assert_eq!(texts(&choices, "recipes", "key"), ["trending"]);
        assert_eq!(texts(&choices, "own", "id"), ["u1"]);
        assert_eq!(texts(&choices, "server", "collection_id"), ["u2", "c1"]);
        assert_eq!(texts(&choices, "server", "detail"), ["Films", "Shows"]);
    }
}

#[test]
fn a_source_that_fails_costs_only_itself() {
    for (failing, lost) in [
        (OWN, "own"),
        (LIBRARIES, "server"),
        (FILMS, "server"),
        (SHOWS, "server"),
    ] {
        let server = TestServer::start(move |request| match request.path() == failing {
            true => Reply::status(500),
            false => everything(request),
        });
        let choices = read(&server).unwrap();
        for list in ["recipes", "own", "server"] {
            let expected = match (list == lost, failing) {
                (true, FILMS) => 1,
                (true, SHOWS) => 1,
                (true, _) => 0,
                // Its own collection is only in the list that could be read.
                (false, OWN) if list == "server" => 3,
                (false, _) if list == "server" => 2,
                (false, _) => 1,
            };
            let found = choices[list].as_array().unwrap().len();
            assert_eq!(found, expected, "{failing}: {list}");
        }
    }
}

#[test]
fn a_rejected_login_ends_the_read() {
    for rejected in [RECIPES, OWN, LIBRARIES, FILMS, SHOWS] {
        let server = TestServer::start(move |request| match request.path() == rejected {
            true => Reply::status(401),
            false => everything(request),
        });
        let ended = read(&server).is_err_and(|error| error.is_login_rejected());
        assert!(ended, "{rejected}");
    }
}

fn with_recipes(answer: &'static str) -> Value {
    let server = TestServer::start(move |request| match request.path() {
        RECIPES => Reply::ok(answer.into()),
        _ => ok(json!({})),
    });
    read(&server).unwrap()
}

#[test]
fn a_recipe_whose_config_is_lost_is_not_offered() {
    let choices = with_recipes(
        r#"{ "categories": [{ "category": "popular", "recipes": [{ "type": "trending", "presets": [
            { "key": "a", "default_params": { "genre": "\ud800" } },
            { "key": "b", "default_params": { "window": "7d", "least": 1.50 }, "description_short": "\ud800" },
            { "key": "c", "default_params": {} }] }] }] }"#,
    );
    assert_eq!(texts(&choices, "recipes", "key"), ["b", "c"]);
    let config = r#"{"least":1.50,"window":"7d"}"#;
    assert_eq!(choices["recipes"][0]["config"], config);
    assert_eq!(choices["recipes"][0]["description"], "");
    assert_eq!(choices["recipes"][1]["config"], Value::Null);
}

#[test]
fn without_a_recipe_to_offer_the_curated_ones_are() {
    let curated = serde_json::to_value(curated_recipes()).unwrap();
    for answer in [
        "",
        "<html>",
        "{}",
        r#"{ "categories": [{ "category": "popular", "recipes": [{ "type": "next_up", "presets": [{ "key": "a" }] }] }] }"#,
    ] {
        let choices = with_recipes(answer);
        assert_eq!(choices["recipes"], curated, "{answer}");
        assert_eq!(choices["other_recipes"], json!([]));
    }
}
