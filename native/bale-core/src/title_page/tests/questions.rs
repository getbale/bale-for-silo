//! What C# asks about the page besides its drawing.

use serde_json::{Value, json};

use super::*;

#[test]
fn a_card_has_what_opening_it_and_its_menu_need() {
    let mut server = Server::series(&[2]);
    server.set(
        "title s",
        "cast",
        json!([{ "name": "Nobody" }, { "person_id": "p", "name": "A" }]),
    );
    let videos = json!([{ "site": "YouTube", "site_key": "k", "name": "First look" }]);
    server.set("title s", "videos", videos);
    let collection = json!({ "content_id": "c", "type": "collection",
        "collection": { "id": "c", "user_collection": false, "library_id": "7" } });
    let facts = json!({ "title": "The set", "collection": collection,
        "library_types": { "7": "series" } });
    let cards = json!([driven::movie_card("m9")]);
    server.put("collections", json!({ "facts": facts, "cards": cards }));
    let mut page = Driven::opened(server, "s", "series");
    let mut card = |row: &str, item: &str| page.ask("card", json!({ "row": row, "item": item }));

    let episode = card("episodes", "1.2");
    assert_eq!(episode["episode"]["content_id"], "1.2");
    assert_eq!(episode["episode"]["season_number"], 1);
    assert_eq!(card("cast", "cast:0")["person"]["name"], "Nobody");
    assert_eq!(card("cast", "p")["person"]["name"], "A");
    assert_eq!(card("related", "m1")["card"]["title"], "Movie m1");
    let title = card("collections", "m9");
    assert_eq!(
        (&title["card"]["title"], &title["library_type"]),
        (&json!("Movie m9"), &Value::Null)
    );
    let explore = card("collections", "\0collections-explore-all");
    assert_eq!(
        (&explore["card"], &explore["library_type"]),
        (&collection, &json!("series"))
    );
    for (row, item) in [
        ("episodes", "9.9"),
        ("cast", "cast:1"),
        ("related", "m9"),
        ("details", ""),
    ] {
        assert_eq!(card(row, item), Value::Null, "{row}");
    }
    let trailers = page.cards("trailers");
    assert_eq!(trailers.len(), 1);
    let trailer = page.ask("card", json!({ "row": "trailers", "item": trailers[0] }));
    assert_eq!(trailer["trailer"]["title"], "First look");
    assert_eq!(page.ask("trailer", json!({})), trailer["trailer"]);
    // C# reads what a source is before the rest of it.
    let name = json!({ "row": "trailers", "item": trailers[0] }).to_string();
    let written = page.page.call("card", name.as_bytes()).unwrap();
    let written = String::from_utf8(written).unwrap();
    assert!(
        written.contains(r#""source":{"kind":"remote""#),
        "{written}"
    );
}

#[test]
fn a_page_knows_the_address_of_each_of_its_pictures() {
    let mut server = Server::series(&[1]);
    server.set("title s", "logo_url", json!("/logo.png?token=1"));
    server.set(
        "title s",
        "cast",
        json!([{ "name": "A", "photo_url": "/a.png?token=2" }]),
    );
    let still = json!([{ "content_id": "1.1", "still_url": "/still.png?token=3" }]);
    server.set("episodes 1", "items", still);
    let poster = json!([{ "content_id": "m", "type": "movie", "poster_url": "/m.png?token=4",
        "original_language": "ja" }]);
    server.put("similar", poster);
    let mut page = Driven::opened(server, "s", "series");
    let section = |page: &Driven, kind: &str| {
        let mut sections = page.screen["sections"].as_array().unwrap().iter();
        let section = sections.find(|section| section["kind"] == kind).unwrap();
        section["cards"][0]["picture"].clone()
    };
    let keys = [
        page.screen["hero"]["logo"].clone(),
        section(&page, "cast"),
        section(&page, "episodes"),
        section(&page, "related"),
        json!("https://s/other.png"),
    ];
    let pictures = page.ask("pictures", json!({ "keys": keys }));
    let addresses = json!([
        "https://s/logo.png?token=1",
        "https://s/a.png?token=2",
        "https://s/still.png?token=3",
        "https://s/m.png?token=4",
        null
    ]);
    assert_eq!(pictures, addresses);
}

/// As `ShowMoreMenu` in C# adds them.
#[test]
fn the_rows_of_more_follow_what_the_page_shows() {
    let more = |page: &mut Driven| {
        let rows = page.ask("more", json!({}));
        let rows = rows.as_array().unwrap().iter();
        let rows = rows.map(|row| row["label"].as_str().unwrap().to_owned());
        rows.collect::<Vec<_>>()
    };
    let mut server = Server::series(&[2, 2]);
    server.set(
        "title s",
        "user_state",
        json!({ "is_favorite": true, "played": true }),
    );
    let mut page = Driven::opened(server, "s", "series");
    let of_series = ["Remove from Favorites", "Mark Series Unwatched"];
    assert_eq!(more(&mut page), of_series);
    page.on_episode("2.1");
    let with_episode = [
        "Show Series Info",
        "Remove from Favorites",
        "Mark Series Unwatched",
        "Mark Season 2 Watched",
    ];
    assert_eq!(more(&mut page), with_episode);

    let mut alone = Server::series(&[2]);
    alone.refuse("title s");
    let mut page = Driven::opened(alone, "1.2", "episode");
    let to_series = [
        "Add to Favorites",
        "Mark Episode Watched",
        "Go to Season 1",
        "Go to Series",
    ];
    assert_eq!(more(&mut page), to_series);
    let rows = page.ask("more", json!({}));
    let to_season = json!({ "action": "go_to_season", "label": "Go to Season 1",
        "series_id": "s", "season": 1 });
    assert_eq!(rows[2], to_season);
}

#[test]
fn an_episode_or_a_season_on_its_own_page_can_go_to_its_series() {
    let go_to = |kind: &str, series: &str, season: Value| {
        let mut server = Server::series(&[]);
        server.refuse("title s");
        let title = json!({ "content_id": "t", "type": kind, "series_id": series, "season_number": season });
        server.put("title t", title);
        let rows = Driven::opened(server, "t", kind).ask("more", json!({}));
        let rows = rows.as_array().unwrap().iter();
        let rows = rows.filter(|row| row["action"].as_str().unwrap().starts_with("go_to"));
        let labels: Vec<_> = rows.map(|row| row["label"].as_str().unwrap()).collect();
        labels.join(", ")
    };
    assert_eq!(
        go_to("episode", "s", json!(2)),
        "Go to Season 2, Go to Series"
    );
    for season in [json!(0), Value::Null] {
        assert_eq!(go_to("episode", "s", season), "Go to Series");
    }
    assert_eq!(go_to("season", "s", json!(2)), "Go to Series");
    assert_eq!(go_to("episode", " ", json!(2)), "");
    for kind in ["movie", "video"] {
        assert_eq!(go_to(kind, "s", json!(2)), "", "{kind}");
    }
}

#[test]
fn the_synopsis_reader_shows_what_the_hero_does() {
    let mut server = Server::series(&[2]);
    let rows = json!([{ "content_id": "1.1", "title": "Pilot", "overview": "It begins." }]);
    server.set("episodes 1", "items", rows);
    let mut page = Driven::opened(server, "s", "series");
    let reader = |page: &mut Driven| {
        let reader = page.ask("reader", json!({}));
        [reader["title"].clone(), reader["synopsis"].clone()]
    };
    assert_eq!(reader(&mut page), ["Show", "About the show"]);
    page.on_episode("1.1");
    assert_eq!(reader(&mut page), ["Pilot", "It begins."]);
}

#[test]
fn the_debug_server_learns_how_far_the_page_is() {
    let mut page = Driven::new(Server::series(&[2, 2]));
    let mut said = Vec::new();
    let mut say = |page: &mut Driven| {
        let progress = page.ask("debug", json!({}));
        said.push(format!(
            "{} {} {}",
            progress["state"].as_str().unwrap(),
            progress["seasons_read"],
            progress["play_loading"]
        ));
    };
    page.open("s", "series");
    say(&mut page);
    page.answer("title s");
    page.answer("seasons");
    say(&mut page);
    page.answer("episodes 1");
    say(&mut page);
    page.answer("episode 1.2");
    say(&mut page);
    let steps = [
        "loading false false",
        "loaded false false",
        "loaded true true",
        "loaded true false",
    ];
    assert_eq!(said, steps);
}
