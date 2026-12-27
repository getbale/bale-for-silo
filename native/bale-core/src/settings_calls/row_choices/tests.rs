use std::collections::HashMap;

use serde::Deserialize;
use serde_json::json;

use super::*;
use crate::api::Stop;
use crate::grid_calls::tests::together;
use crate::landing_calls::tests::{api, ok};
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

fn read(server: &TestServer) -> Result<RowChoices, ApiError> {
    choices(api(server, &Stop::default()))
}

fn listed<'a, T>(list: &'a [T], field: impl Fn(&'a T) -> &'a str) -> Vec<&'a str> {
    list.iter().map(field).collect()
}

#[test]
fn the_sources_are_read_at_once_and_then_the_libraries_collections() {
    for (count, paths) in [
        (3, [RECIPES, OWN, LIBRARIES].as_slice()),
        (2, &[FILMS, SHOWS]),
    ] {
        let choices = read(&together(count, paths, everything)).unwrap();
        assert_eq!(listed(&choices.recipes, |c| &c.key), ["trending"]);
        assert_eq!(listed(&choices.own, |c| &c.id), ["u1"]);
        let server = &choices.server;
        assert_eq!(listed(server, |c| &c.collection_id), ["c1", "u2"]);
        assert_eq!(listed(server, |c| &c.detail), ["Shows", "Films"]);
    }
}

#[test]
fn a_source_that_fails_costs_only_itself() {
    for (failing, own, server) in [
        // The profile's own collection is only left out of the libraries' when it is known to be its own.
        (OWN, 0, 3),
        (LIBRARIES, 1, 0),
        (FILMS, 1, 1),
        (SHOWS, 1, 1),
    ] {
        let answers = TestServer::start(move |request| match request.path() == failing {
            true => Reply::status(500),
            false => everything(request),
        });
        let choices = read(&answers).unwrap();
        let found = (choices.recipes.len(), choices.own.len());
        assert_eq!(found, (1, own), "{failing}");
        assert_eq!(choices.server.len(), server, "{failing}");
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

fn with_recipes(answer: &'static str) -> RowChoices {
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
    let recipes = &choices.recipes;
    assert_eq!(listed(recipes, |c| &c.key), ["b", "c"]);
    let config = r#"{"least":1.50,"window":"7d"}"#;
    assert_eq!(recipes[0].config.as_deref(), Some(config));
    assert_eq!(recipes[0].description, "");
    assert_eq!(recipes[1].config, None);
}

#[test]
fn without_a_recipe_to_offer_the_curated_ones_are() {
    for answer in [
        "",
        "<html>",
        "{}",
        r#"{ "categories": [{ "category": "popular", "recipes": [{ "type": "next_up", "presets": [{ "key": "a" }] }] }] }"#,
    ] {
        let choices = with_recipes(answer);
        assert_eq!(choices.recipes, curated_recipes(), "{answer}");
    }
}

fn told(choices: &RowChoices) -> Vec<(&str, &str)> {
    let recipes = choices.recipes.iter();
    recipes
        .map(|choice| (choice.group.as_str(), choice.key.as_str()))
        .collect()
}

#[test]
fn recipes_come_under_the_official_headings_and_then_the_servers_by_name() {
    let recipe = |kind: &str, admin_only: bool| {
        json!({ "type": kind, "admin_only": admin_only,
            "presets": [{ "key": kind, "display_name": kind }] })
    };
    let server = TestServer::start(move |request| match request.path() {
        RECIPES => ok(json!({ "categories": [
            { "category": "zany_extras", "recipes": [recipe("random", false)] },
            { "category": "odd_ones", "recipes": [recipe("odd", false)] },
            { "category": "popular", "recipes": [recipe("most_watched", false)] },
            { "category": "keep_watching", "recipes": [recipe("continue_watching", false), recipe("next_up", false),
                recipe("collection", false), recipe("favorites", true)] },
            { "category": "zany_extras", "recipes": [recipe("wild", false), recipe("most_watched", false)] }] })),
        _ => ok(json!({})),
    });
    let read = read(&server).unwrap();
    assert_eq!(
        told(&read),
        [
            ("Keep Watching", "continue_watching"),
            ("Popular", "most_watched"),
            ("Odd Ones", "odd"),
            ("Zany Extras", "random"),
            ("Zany Extras", "wild"),
        ]
    );
}

#[test]
fn each_collection_of_the_shown_libraries_is_listed_once_by_title() {
    let server = TestServer::start(|request| match request.path() {
        OWN => ok(json!({ "items": [{ "id": "u1", "name": "Mine", "item_count": 2 }] })),
        LIBRARIES => ok(json!({ "items": [
            { "id": "1", "name": "Films", "type": "movies" }, { "id": "2", "name": "Shows", "type": "series" },
            { "id": "3", "name": "Books", "type": "ebooks" }, { "id": "4", "name": "Broken", "type": "movies" }] })),
        FILMS => ok(json!({ "groups": [
            { "name": "Sagas", "collections": [{ "id": "c1", "title": "Zebra" }, { "id": "", "title": "No id" }] },
            { "name": "Personal", "kind": "user_collections", "collections": [
                { "id": "u1", "title": "Mine" }, { "id": "u2", "title": "Shared" }] }] })),
        SHOWS => ok(json!({ "collections": [
            { "id": "c1", "title": "Zebra" }, { "id": "c2", "title": "alpha" }] })),
        _ => Reply::status(500),
    });
    let read = read(&server).unwrap();
    let own: Vec<_> = read
        .own
        .iter()
        .map(|own| (own.id.as_str(), own.name.as_str(), own.item_count))
        .collect();
    assert_eq!(own, [("u1", "Mine", 2)]);
    let listed: Vec<_> = read
        .server
        .iter()
        .map(|c| {
            (
                c.collection_id.as_str(),
                c.title.as_str(),
                c.is_user_collection,
                c.detail.as_str(),
            )
        })
        .collect();
    assert_eq!(
        listed,
        [
            ("c2", "alpha", false, "Shows"),
            ("u2", "Shared", true, "Films"),
            ("c1", "Zebra", false, "Films"),
        ]
    );
    assert_eq!(told(&read), told(&RowChoices::curated()));
    let asked = server.requests();
    assert!(asked.iter().all(|r| !r.target.contains("library/3")));
}

/// Each word a server may file its recipes under, by the heading it gives. Unknown ones are put in words.
#[test]
fn every_category_has_its_heading() {
    for (heading, categories) in [
        (
            "Keep Watching",
            &[
                "keep_watching",
                "personal",
                "watch_activity",
                "KEEP_Watching",
            ][..],
        ),
        (
            "What's New",
            &["whats_new", "library_staples", "new", "fresh"],
        ),
        ("Popular", &["popular", "trending", "community", "social"]),
        ("For You", &["for_you", "personalized", "recommendations"]),
        (
            "Moods & Discovery",
            &[
                "moods",
                "mood",
                "discovery",
                "curated",
                "seasonal",
                "editorial",
            ],
        ),
        ("Your Collections", &["hand_picked"]),
        ("Keep Watching", &["keep__watching"]),
        ("Zany Extras", &["zany_extras", "Zany_Extras"]),
        ("Äpples", &["Äpples"]),
        ("", &["_", ""]),
    ] {
        for category in categories {
            assert_eq!(group_title(category), heading, "{category}");
        }
    }
}

/// The app's first version (HomeSectionsFeed.cs) read these answers.
#[derive(Deserialize)]
struct Recorded {
    /// Each path's status and body.
    answers: HashMap<String, (u16, String)>,
    /// Group, type, key, title, description and config.
    recipes: Vec<[Option<String>; 6]>,
    /// Id, title and the second line.
    own: Vec<[String; 3]>,
    /// Id, title, whether it is a profile's, and the library.
    server: Vec<(String, String, bool, String)>,
}

/// But for the order of names, which that version took from another table (name_order.rs).
#[test]
fn odd_answers_are_read_as_the_first_version_read_them() {
    let recorded = include_str!("../../../tests/fixtures/row-choices-answers.json");
    let recorded: Vec<Recorded> = serde_json::from_str(recorded).unwrap();
    assert_eq!(recorded.len(), 40);
    for (number, mut case) in recorded.into_iter().enumerate() {
        let answers = std::mem::take(&mut case.answers);
        let server = TestServer::start(move |request| match &answers[request.path()] {
            (200, body) => Reply::ok(body.clone().into_bytes()),
            (status, _) => Reply::status(*status),
        });
        let read = read(&server).unwrap();
        let mut recipes: Vec<_> = read.recipes.into_iter().map(fields).collect();
        for recipes in [&mut recipes, &mut case.recipes] {
            // Behind the official headings; a stable sort, so each heading keeps its recipes' order.
            let others = recipes.partition_point(|recipe| is_official(&recipe[0]));
            assert!(!recipes[others..].iter().any(|r| is_official(&r[0])));
            recipes[others..].sort_by(|a, b| a[0].cmp(&b[0]));
        }
        assert_eq!(recipes, case.recipes, "{number}");
        let own = read.own.into_iter();
        let own = own.map(|own| (own.id, own.name, own.item_count.max(0)));
        let first = case.own.into_iter();
        let first = first.map(|[id, title, count]| (id, title, count_in(&count)));
        assert!(own.eq(first), "{number}");
        let server = read.server.into_iter();
        let mut server: Vec<_> = server
            .map(|c| (c.collection_id, c.title, c.is_user_collection, c.detail))
            .collect();
        server.sort();
        case.server.sort();
        assert_eq!(server, case.server, "{number}");
    }
}

/// "1,284 titles" as 1284; it said nothing of a collection without titles.
fn count_in(line: &str) -> i64 {
    let digits: String = line.chars().filter(char::is_ascii_digit).collect();
    digits.parse().unwrap_or(0)
}

fn fields(recipe: RecipeChoice) -> [Option<String>; 6] {
    let RecipeChoice {
        group,
        section_type,
        key,
        title,
        description,
        config,
    } = recipe;
    let texts = [group, section_type, key, title, description].map(Some);
    let [group, section_type, key, title, description] = texts;
    [group, section_type, key, title, description, config]
}

fn is_official(group: &Option<String>) -> bool {
    GROUPS.contains(&group.as_deref().unwrap_or_default())
}
