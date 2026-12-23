//! What the viewer changes on the page, and the state it takes from the server afterwards.

use serde_json::{Value, json};

use super::*;

fn series(counts: &[usize]) -> Driven {
    Driven::opened(Server::series(counts), "s", "series")
}

fn movie() -> Driven {
    let mut server = Server::series(&[]);
    server.put(
        "title m",
        json!({ "content_id": "m", "type": "movie", "title": "Movie" }),
    );
    Driven::opened(server, "m", "movie")
}

fn is_on_watchlist(page: &Driven) -> bool {
    let at = page.buttons().iter().position(|kind| kind == "watchlist");
    page.screen["actions"][at.unwrap()]["on"] == true
}

fn card_flags(id: &str, played: bool, clear_progress: bool) -> Value {
    json!({ "event": "card_flags", "id": id, "watchlist": false, "favorite": false,
        "played": played, "clear_progress": clear_progress })
}

/// The label of the "…" row that starts so.
fn more(page: &mut Driven, start: &str) -> String {
    let rows = page.ask("more", json!({}));
    let mut rows = rows.as_array().unwrap().iter();
    let mut labels = rows.by_ref().map(|row| row["label"].as_str().unwrap());
    labels
        .find(|label| label.starts_with(start))
        .unwrap()
        .to_owned()
}

const REFUSED: &str = "Couldn't update that. Try again.";

#[test]
fn a_write_shows_at_once_and_goes_back_when_it_is_refused() {
    let mut page = movie();
    page.toggle("watchlist");
    assert_eq!(page.drew, "top");
    assert!(is_on_watchlist(&page));
    let (ask, write) = page.write.clone().unwrap();
    let expected =
        json!({ "step": "write", "ask": ask, "id": "m", "flag": "watchlist", "on": true });
    assert_eq!(write, expected);
    page.end_write(false);
    assert_eq!(
        (page.drew.as_str(), page.alert().as_str()),
        ("top", REFUSED)
    );
    assert!(!is_on_watchlist(&page));

    // The next one starts without the message, and stays when it's taken. Nothing is read for it.
    page.toggle("watchlist");
    assert_eq!(page.alert(), "");
    page.end_write(true);
    assert_eq!((page.drew.as_str(), page.asked()), ("", names(&[])));
    assert!(is_on_watchlist(&page));
}

#[test]
fn a_toggle_while_another_write_runs_does_nothing() {
    let mut page = movie();
    page.toggle("favorite");
    // Another write would fail the test: only one may wait for its answer.
    page.toggle("favorite");
    page.toggle("watched");
    page.event(json!({ "event": "toggle_season" }));
    assert_eq!(page.drew, "");
    assert_eq!(more(&mut page, "Remove"), "Remove from Favorites");
    assert_eq!(more(&mut page, "Mark"), "Mark Movie Watched");
    page.end_write(true);
    page.toggle("favorite");
    assert_eq!(page.write.as_ref().unwrap().1["on"], false);
}

#[test]
fn a_writes_answer_counts_after_the_viewer_has_left() {
    let mut page = movie();
    page.toggle("watchlist");
    page.leave();
    page.end_write(false);
    page.come_back(false, Value::Null);
    assert!(!is_on_watchlist(&page));
    page.toggle("watched");
    page.leave();
    page.end_write(true);
    // Read when the viewer is back, though nothing has changed elsewhere.
    assert!(!page.asked().contains(&"state".to_owned()));
    page.come_back(false, Value::Null);
    assert!(page.asked().contains(&"state".to_owned()));
}

#[test]
fn a_seasons_watched_changes_nothing_before_the_state_is_read() {
    let mut page = series(&[2, 2]);
    page.on_episode("2.1");
    page.event(json!({ "event": "toggle_season" }));
    let write = &page.write.as_ref().unwrap().1;
    assert_eq!(
        (&write["id"], &write["flag"]),
        (&json!("season-2"), &json!("watched"))
    );
    assert_eq!(page.watched(), names(&["1.1"]));
    page.end_write(false);
    assert_eq!(page.alert(), REFUSED);
    // Which leaves the title's own flag alone.
    assert_eq!(more(&mut page, "Mark Series"), "Mark Series Watched");

    page.event(json!({ "event": "toggle_season" }));
    page.end_write(true);
    assert_eq!(page.watched(), names(&["1.1"]));
    page.server.watch(&["2.1", "2.2"]);
    page.answer("state");
    assert_eq!(page.watched(), names(&["1.1", "2.1", "2.2"]));
}

#[test]
fn after_a_watched_write_the_new_state_is_put_in_place_in_one_drawing() {
    let mut page = series(&[3, 2]);
    page.on_episode("1.3");
    page.answer_all();
    page.on_button("more");
    page.toggle("watched");
    page.end_write(true);
    assert_eq!(page.drew, "");
    let (_, asked) = &page.asked[0];
    let state = json!({ "step": "read", "ask": asked["ask"], "what": "state", "id": "s",
        "series": "s", "playing": "1.3", "seasons": [1, 2] });
    assert_eq!(asked, &state);

    // The server has other texts by now too, and lists the seasons in another order.
    let started = json!({ "position_seconds": 600, "duration_seconds": 3600 });
    page.server.watch(&["1.1", "1.2"]);
    page.server.set("title 1.3", "user_data", started.clone());
    page.server
        .set("title 1.3", "ratings", driven::rated("new"));
    page.server.episode("1.3")["user_data"] = started;
    page.server
        .set("title s", "overview", json!("Another text"));
    page.server
        .set("title s", "user_state", json!({ "played": true }));
    let counts = json!({ "unplayed_count": 1, "watched_count": 2 });
    page.server.0.get_mut("seasons").unwrap()["items"][0]["user_data"] = counts;
    page.answer("state");
    assert_eq!(page.drew, "all");
    assert_eq!(
        page.steps,
        [json!({ "step": "keep", "titles": ["s", "1.3"] })]
    );
    assert_eq!(page.watched(), names(&["1.1", "1.2"]));
    assert_eq!(
        page.section("episodes").unwrap()["tabs"][0]["count"],
        "1 left"
    );
    assert_eq!(page.play(), "Resume S01E03");
    assert_eq!(page.scores(), "1.3");
    assert_eq!(more(&mut page, "Mark Series"), "Mark Series Unwatched");
    // The rail stays where it is, and so does focus.
    assert_eq!(page.rail(), "S1: 1.1 1.2 [1.3] 2.1 2.2");
    assert!(!page.sends_focus());
    page.event(json!({ "event": "info" }));
    assert_eq!(page.synopsis(), "About the show");
}

#[test]
fn a_re_read_changes_no_season_it_does_not_name_and_adds_none() {
    let season = |number: i64, watched: i64| {
        json!({ "season_number": number, "episode_count": 3, "content_id": format!("season-{number}"),
            "user_data": { "watched_count": watched, "unplayed_count": 3 - watched } })
    };
    let mut server = Server::series(&[3, 3]);
    server.put("seasons", json!({ "items": [season(1, 1), season(2, 1)] }));
    let mut page = Driven::opened(server, "s", "series");
    let tabs = |page: &Driven| {
        let tabs = page.section("episodes").unwrap()["tabs"].clone();
        let tabs = tabs.as_array().unwrap().iter();
        let tabs = tabs.map(|tab| format!("{}: {}", tab["number"], tab["count"].as_str().unwrap()));
        tabs.collect::<Vec<_>>()
    };
    assert_eq!(tabs(&page), ["1: 2 left", "2: 2 left"]);
    page.toggle("watched");
    page.end_write(true);
    let items = json!({ "items": [season(3, 0), season(1, 2)] });
    page.server.put("seasons", items);
    page.answer("state");
    assert_eq!(tabs(&page), ["1: 1 left", "2: 2 left"]);
}

#[test]
fn a_title_without_episodes_draws_its_new_state_in_the_top_alone() {
    let mut page = movie();
    page.toggle("watched");
    page.end_write(true);
    let state = json!({ "played": true });
    page.server.set("title m", "user_state", state);
    page.answer("state");
    assert_eq!(page.drew, "top");
    assert_eq!(more(&mut page, "Mark"), "Mark Movie Unwatched");
}

#[test]
fn a_re_read_that_fails_keeps_the_page_and_says_so() {
    let mut page = series(&[2]);
    page.server.refuse("state");
    page.toggle("watched");
    page.end_write(true);
    page.answer("state");
    assert_eq!(page.drew, "top");
    assert_eq!(
        page.alert(),
        "Updated, but couldn't refresh episodes. Try again."
    );
    // The write itself stands, and nothing asks again by itself.
    assert_eq!(more(&mut page, "Mark"), "Mark Series Unwatched");
    assert_eq!(page.asked(), names(&[]));

    let mut page = movie();
    page.server.refuse("state");
    page.toggle("watched");
    page.end_write(true);
    page.answer("state");
    assert_eq!(
        page.alert(),
        "Updated, but couldn't refresh this title. Try again."
    );
}

#[test]
fn a_newer_watched_write_replaces_the_re_read_under_way() {
    let mut page = series(&[3]);
    page.toggle("watched");
    page.end_write(true);
    page.toggle("watched");
    page.end_write(true);
    assert_eq!(page.asked(), names(&["state"]));
    assert_eq!(page.dropped.len(), 1);
    let new = std::mem::take(&mut page.asked);
    page.asked = std::mem::take(&mut page.dropped);
    page.server.watch(&["1.2"]);
    page.answer("state");
    assert_eq!((page.drew.as_str(), page.watched()), ("", names(&["1.1"])));
    page.asked = new;
    page.answer("state");
    assert_eq!(page.watched(), names(&["1.1", "1.2"]));
}

#[test]
fn reads_from_before_a_watched_write_are_made_again() {
    let mut page = Driven::new(Server::series(&[2, 2]));
    page.open("s", "series");
    for read in ["title s", "art", "seasons", "episodes 1"] {
        page.answer(read);
    }
    page.toggle("watched");
    page.end_write(true);
    // What isn't about the viewer goes on.
    let again = [
        "collections",
        "similar",
        "episodes 2",
        "state",
        "episode 1.2",
    ];
    assert_eq!(page.asked(), names(&again));
    assert_eq!(page.dropped.len(), 2);
    let new = std::mem::take(&mut page.asked);
    page.asked = std::mem::take(&mut page.dropped);
    while !page.asked.is_empty() {
        page.answer_at(0);
        assert_eq!(page.drew, "");
    }
    page.asked = new;
    page.answer_all();
    assert_eq!(page.rail(), "S1: 1.1 [1.2] 2.1 2.2");
}

#[test]
fn a_flag_written_since_the_re_read_was_asked_for_stays() {
    let mut page = series(&[2]);
    page.toggle("watched");
    page.end_write(true);
    page.toggle("watchlist");
    let elsewhere = json!({ "in_watchlist": false, "is_favorite": true, "played": true });
    page.server.set("title s", "user_state", elsewhere);
    page.answer("state");
    assert!(is_on_watchlist(&page));
    assert_eq!(more(&mut page, "Remove"), "Remove from Favorites");
    page.end_write(true);
    // The next one knows of it, but not of one that is still running.
    page.toggle("watched");
    page.end_write(true);
    page.answer("state");
    assert!(!is_on_watchlist(&page));
}

#[test]
fn a_remembered_episode_that_is_gone_gives_its_place_to_the_next() {
    let mut page = series(&[4]);
    page.on_episode("1.2");
    page.toggle("watched");
    page.end_write(true);
    let rows = page.server.0.get_mut("episodes 1").unwrap();
    rows["items"].as_array_mut().unwrap().remove(1);
    page.answer("state");
    assert_eq!(page.rail(), "S1: 1.1 [1.3] 1.4");
    assert_eq!(
        (page.play().as_str(), page.focus().as_str()),
        ("Play S01E03", "episodes 1.3")
    );
    assert_eq!(page.asked(), names(&["episode 1.3"]));

    // Its file belongs to the one before it now: that row plays it.
    let mut page = series(&[4]);
    page.on_episode("1.2");
    page.toggle("watched");
    page.end_write(true);
    let rows = page.server.0.get_mut("episodes 1").unwrap();
    let folded = rows["items"].as_array_mut().unwrap().remove(1);
    let first = page.server.episode("1.1");
    first["episode_number_end"] = json!(2);
    first["spanned_episodes"] = json!([folded]);
    page.answer("state");
    assert_eq!(page.rail(), "S1: [1.1] 1.3 1.4");
    assert_eq!(
        (page.play().as_str(), page.focus().as_str()),
        ("Play S01E01–E02", "episodes 1.1")
    );
    assert_eq!(page.asked(), names(&["episode 1.1"]));
}

#[test]
fn the_card_menus_change_shows_at_once_and_goes_back_when_it_is_refused() {
    let mut page = series(&[3]);
    page.event(card_flags("1.2", true, true));
    assert_eq!(page.drew, "all");
    assert_eq!(page.watched(), names(&["1.1", "1.2"]));
    page.event(json!({ "event": "card_restore", "id": "1.2" }));
    assert_eq!(
        (page.drew.as_str(), page.watched()),
        ("all", names(&["1.1"]))
    );
    // An episode's list says nothing about the other flags.
    page.event(card_flags("1.2", true, false));
    assert_eq!(page.drew, "");

    page.event(card_flags("1.3", true, true));
    page.event(json!({ "event": "card_watched", "id": "1.3" }));
    assert_eq!(page.asked(), names(&["state"]));
    page.server.watch(&["1.3"]);
    page.answer("state");
    assert_eq!(page.watched(), names(&["1.1", "1.3"]));
}

/// The episode's own title was read before that, and still says where it would resume.
#[test]
fn play_starts_an_episode_marked_in_the_card_menu_from_its_beginning() {
    let mut server = Server::series(&[3]);
    let started = json!({ "position_seconds": 600, "duration_seconds": 3600 });
    server.episode("1.2")["user_data"] = started.clone();
    server.set("title 1.2", "user_data", started);
    let mut page = Driven::opened(server, "s", "series");
    assert_eq!(page.play(), "Resume S01E02");
    for played in [true, false] {
        page.event(card_flags("1.2", played, true));
        assert_eq!(page.play(), "Play S01E02");
        page.event(json!({ "event": "card_restore", "id": "1.2" }));
        assert_eq!(page.play(), "Resume S01E02");
    }
}

#[test]
fn a_marked_episode_is_read_again_though_its_season_was_dropped_meanwhile() {
    let mut page = series(&[2; 7]);
    page.event(card_flags("1.2", true, true));
    page.rest_on_tab(7);
    page.answer_all();
    page.rest_on_tab(1);
    assert_eq!(page.asked(), names(&["episodes 1"]));
    page.event(json!({ "event": "card_watched", "id": "1.2" }));
    // The answer that was on its way may be from before the write.
    assert_eq!(page.dropped.len(), 1);
    assert_eq!(page.asked(), names(&["episodes 1", "state"]));
}

#[test]
fn a_change_of_another_titles_card_reads_nothing() {
    let mut server = Server::series(&[]);
    let facts = json!({ "title": "The set", "collection": null, "library_types": {} });
    let cards = json!([driven::movie_card("m1"), driven::movie_card("m7")]);
    server.put("collections", json!({ "facts": facts, "cards": cards }));
    let mut page = Driven::opened(server, "s", "series");
    let watched = |page: &Driven| {
        let rows = ["collections", "related"].map(|row| page.section(row).unwrap());
        rows.map(|row| row["cards"][0]["watched"] == true)
    };
    page.event(card_flags("m1", true, true));
    // On both rows that show it.
    assert_eq!((page.drew.as_str(), watched(&page)), ("all", [true, true]));
    page.event(json!({ "event": "card_watched", "id": "m1" }));
    assert_eq!(page.asked(), names(&[]));
    page.event(json!({ "event": "card_restore", "id": "m1" }));
    assert_eq!(watched(&page), [false, false]);
    page.event(json!({ "event": "card_restore", "id": "m1" }));
    assert_eq!(page.drew, "");
}

#[test]
fn an_alert_takes_the_place_of_the_details_line_until_the_next_action_starts() {
    let mut page = series(&[2]);
    let details = page.screen["hero"]["details"].clone();
    let alert = |text: &str| json!({ "event": "alert", "text": text });
    let hero = |page: &Driven| {
        let hero = &page.screen["hero"];
        [
            hero["alert"].clone(),
            hero["details"].clone(),
            hero["credit"].clone(),
        ]
    };
    let next_actions = [
        alert(""),
        json!({ "event": "toggle", "flag": "favorite" }),
        card_flags("m1", false, false),
        json!({ "event": "toggle_season" }),
    ];
    for next in next_actions {
        page.event(alert("Playback didn't start."));
        assert_eq!(page.drew, "top");
        assert_eq!(
            hero(&page),
            [json!("Playback didn't start."), json!(""), json!("")]
        );
        page.event(next);
        assert_eq!(hero(&page)[1], details);
        assert_eq!(page.alert(), "");
        if page.write.is_some() {
            page.end_write(true);
        }
    }
    page.event(alert(""));
    assert_eq!(page.drew, "");
}
