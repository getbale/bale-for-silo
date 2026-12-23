//! How a page opens: what it reads, what it shows meanwhile, and what a failure leaves of it.

use serde_json::{Value, json};

use super::*;

const ALL: &[usize] = &[4, 4, 4];

fn state_of(page: &Driven) -> &Value {
    let mut states = page.steps.iter().filter(|step| step["step"] == "state");
    let state = states.next().expect("the page's state changes");
    assert!(states.next().is_none());
    state
}

#[test]
fn the_loading_shape_follows_the_card_that_opened_the_page() {
    for (kind, loading) in [
        (json!("series"), "series"),
        (json!("Season "), "series"),
        (json!("episode"), "series"),
        (json!("movie"), "movie"),
        (json!("audiobook"), "movie"),
        (Value::Null, "none"),
    ] {
        let mut page = Driven::new(Server::series(ALL));
        page.event(json!({ "event": "open", "id": "s", "kind": kind }));
        assert_eq!(state_of(&page)["loading"], loading, "{kind}");
        assert_eq!(page.asked(), names(&["title s"]));
        assert_eq!(page.drew, "");
        assert_eq!(page.ask("draw", driven::options()), Value::Null);
    }
}

#[test]
fn the_title_comes_first_and_the_rest_side_by_side() {
    let mut page = Driven::new(Server::series(ALL));
    page.open("s", "series");
    page.answer("title s");
    assert_eq!(page.drew, "all");
    assert_eq!(page.steps, [json!({ "step": "keep", "titles": ["s"] })]);
    let rest = ["seasons", "art", "collections", "similar"];
    assert_eq!(page.asked(), names(&rest));
    assert_eq!(page.sections(), names(&["episodes", "cast", "details"]));

    // Each is drawn when it comes, whichever is first.
    page.answer("similar");
    assert_eq!(page.drew, "all");
    assert_eq!(
        page.sections(),
        names(&["episodes", "cast", "related", "details"])
    );
    page.answer("seasons");
    assert_eq!(page.rail(), "S1: +4");
    // There is no row to draw without a card.
    page.answer("collections");
    assert_eq!(page.drew, "");
}

#[test]
fn what_is_read_depends_on_the_type() {
    let asked = |kind: &str| {
        let mut server = Server::series(&[]);
        server.put("title t", json!({ "content_id": "t", "type": kind }));
        let mut page = Driven::new(server);
        page.open("t", kind);
        page.answer("title t");
        page.asked()
    };
    assert_eq!(asked("movie"), names(&["collections", "similar"]));
    assert_eq!(asked("video"), names(&["similar"]));
    assert_eq!(asked("audiobook"), names(&[]));
    // Neither names its series.
    assert_eq!(asked("episode"), names(&[]));
    assert_eq!(asked("season"), names(&["similar"]));
}

#[test]
fn an_episode_becomes_its_series_and_is_in_the_hero_from_the_first_drawing_on() {
    let mut page = Driven::new(Server::series(ALL));
    page.open("2.3", "episode");
    page.answer("title 2.3");
    assert_eq!(page.asked(), names(&["title s"]));
    // Its title is kept: it is the one of the episode Play plays.
    assert_eq!(page.steps, [json!({ "step": "keep", "titles": ["2.3"] })]);
    assert_eq!(page.drew, "");

    page.answer("title s");
    assert_eq!(
        page.steps,
        [json!({ "step": "keep", "titles": ["s", "2.3"] })]
    );
    assert_eq!(page.synopsis(), "Episode 2.3");
    assert_eq!(page.scores(), "2.3");
    assert_eq!(page.play(), "Play S02E03");
    assert_eq!(page.rail(), "loading");
    page.answer("seasons");
    page.answer("art");
    page.answer("episodes 2");
    assert_eq!(page.rail(), "S2: +3 2.1 2.2 [2.3]@1 2.4 +3");
    // Its own title is here already.
    assert!(!page.asked().contains(&"episode 2.3".to_owned()));
}

#[test]
fn a_season_becomes_its_series_and_opens_on_itself() {
    let mut server = Server::series(ALL);
    let season = json!({ "content_id": "season-3", "type": "season", "title": "Season 3",
        "series_id": "s", "season_number": 3 });
    server.put("title season-3", season);
    let page = Driven::opened(server, "season-3", "season");
    assert_eq!(page.synopsis(), "Episode 3.1");
    assert_eq!(page.scores(), "3.1");
    assert_eq!(page.play(), "Play S03E01");
    assert!(page.rail().starts_with("S3:"));
}

/// A release in the Calendar names its series, the season and the episode; "Go to Season 2" has no episode.
#[test]
fn a_series_opens_on_the_season_and_the_episode_it_was_opened_with() {
    let open = |season: i64, episode: Option<&str>| {
        let mut page = Driven::new(Server::series(ALL));
        page.event(
            json!({ "event": "open", "id": "s", "kind": "series", "season": season,
            "episode": episode }),
        );
        assert_eq!(state_of(&page)["loading"], "series");
        page.answer("title s");
        assert_eq!(page.synopsis(), "About the show");
        page.answer("seasons");
        page.answer("art");
        page
    };
    let mut page = open(2, Some("2.3"));
    page.answer("episodes 2");
    assert_eq!(page.rail(), "S2: +3 2.1 2.2 [2.3]@1 2.4 +3");
    assert_eq!(page.synopsis(), "Episode 2.3");
    assert_eq!(page.play(), "Play S02E03");

    // The season suggests one when it has none of that id.
    for episode in [Some("gone"), None] {
        let mut page = open(3, episode);
        page.answer("episodes 3");
        assert_eq!(page.rail(), "S3: +3 [3.1]@1 3.2 3.3 3.4");
        assert_eq!(page.synopsis(), "Episode 3.1");
    }

    // A season the series doesn't have is none it can open on.
    let mut page = open(9, None);
    page.answer("episodes 1");
    assert!(page.rail().starts_with("S1:"));

    // "Show Series Info" goes back to the season of the play target.
    let mut page = open(2, Some("2.3"));
    page.answer_all();
    page.event(json!({ "event": "info" }));
    assert_eq!(page.synopsis(), "About the show");
    assert_eq!(page.play(), "Play S01E02");
}

/// The series can't be read, or what it names is none.
#[test]
fn an_episode_without_its_series_stays_as_the_page() {
    let mut no_series = Server::series(ALL);
    no_series.set("title s", "type", json!("movie"));
    let mut refused = Server::series(ALL);
    refused.refuse("title s");
    for server in [no_series, refused] {
        let mut page = Driven::opened(server, "1.3", "episode");
        assert_eq!(page.synopsis(), "Episode 1.3");
        assert_eq!(page.play(), "Play");
        assert_eq!(page.sections(), names(&[]));
        assert_eq!(page.ask("play", json!({}))["id"], "1.3");
        assert_eq!(page.ask("debug", json!({}))["state"], "loaded");
    }
}

#[test]
fn a_season_that_stays_lists_the_episodes_of_its_series_with_itself_shown() {
    let mut server = Server::series(ALL);
    server.refuse("title s");
    let season = json!({ "content_id": "season-2", "type": "season", "title": "Season 2",
        "overview": "The second", "series_id": "s", "season_number": 2 });
    server.put("title season-2", season);
    let mut page = Driven::opened(server, "season-2", "season");
    assert_eq!(page.synopsis(), "The second");
    assert_eq!(page.play(), "Play E01");
    assert_eq!(
        page.rail(),
        "S2: 1.1 1.2 1.3 1.4 [2.1] 2.2 2.3 2.4 3.1 3.2 3.3 3.4"
    );
    page.on_episode("2.3");
    assert_eq!(page.synopsis(), "Episode 2.3");
    assert_eq!(page.play(), "Play E03");
}

#[test]
fn only_the_first_read_takes_the_page_away_when_it_fails() {
    let failed = |not_found: bool| {
        let mut page = Driven::new(Server::series(ALL));
        page.open("s", "series");
        let (ask, _) = page.asked.remove(0);
        page.event(
            json!({ "event": "failed", "ask": ask, "not_found": not_found,
            "message": "The server is away." }),
        );
        assert_eq!((page.asked(), page.drew.as_str()), (names(&[]), ""));
        page
    };
    let mut page = failed(false);
    assert_eq!(state_of(&page)["error"], "The server is away.");
    assert_eq!(page.ask("debug", json!({}))["state"], "failed");
    let mut page = failed(true);
    assert_eq!(
        state_of(&page)["error"],
        "This title isn't available anymore."
    );
    assert_eq!(page.ask("debug", json!({}))["state"], "not-found");

    // Retry opens it again.
    page.open("s", "series");
    page.answer_all();
    assert_eq!(page.play(), "Play S01E02");

    let mut server = Server::series(ALL);
    for later in ["seasons", "art", "collections", "similar"] {
        server.refuse(later);
    }
    let mut page = Driven::opened(server, "s", "series");
    assert_eq!(page.steps, Vec::<Value>::new());
    assert_eq!(page.sections(), names(&["cast", "details"]));
    assert_eq!(page.ask("debug", json!({}))["state"], "loaded");
}

#[test]
fn the_episodes_are_left_out_only_once_there_are_no_seasons() {
    for has_none in [true, false] {
        let mut server = Server::series(&[]);
        if !has_none {
            server.refuse("seasons");
        }
        let mut page = Driven::new(server);
        page.open("s", "series");
        page.answer("title s");
        assert_eq!(page.rail(), "loading");
        page.answer("seasons");
        assert_eq!((page.drew.as_str(), page.rail().as_str()), ("all", "none"));
        assert_eq!(page.play(), "Play");
        assert_eq!(page.ask("play", json!({})), Value::Null);
    }
}

/// An episode's still may be a spoiler.
#[test]
fn no_episode_is_drawn_before_the_art_settings_are_known_or_have_failed() {
    for fails in [true, false] {
        let mut server = Server::series(ALL);
        server.set(
            "episodes 1",
            "items",
            json!([{ "content_id": "1.1", "still_url": "/still" }]),
        );
        server.set("art", "episode_images", json!("hide_unwatched"));
        if fails {
            server.refuse("art");
        }
        let mut page = Driven::new(server);
        page.open("s", "series");
        page.answer("title s");
        page.answer("seasons");
        page.answer("episodes 1");
        assert_eq!(page.rail(), "S1: +4");
        page.answer("art");
        assert_eq!(page.drew, "all");
        assert_eq!(page.rail(), "S1: [1.1]@1 +3");
        let picture = &page.screen["sections"][0]["cards"][0]["picture"];
        assert_eq!(picture.is_null(), !fails);
    }
}
