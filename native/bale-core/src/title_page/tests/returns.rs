//! Leaving the page and coming back to it, with and without something played.

use serde_json::{Value, json};

use super::*;

fn series(counts: &[usize]) -> Driven {
    Driven::opened(Server::series(counts), "s", "series")
}

/// The player's record of `id`, which the page started with `started`.
fn played(started: &str, id: &str) -> Value {
    let season: i64 = id.split_once('.').unwrap().0.parse().unwrap();
    json!({ "episode_id": id, "season": season, "finished": null, "started": started })
}

/// The player went on by itself from 1.2 to the end of season 6, and season 7 has to be read.
fn looking_up() -> Driven {
    let mut page = series(&[2, 2, 2, 2, 2, 2, 2]);
    page.on_episode("1.2");
    page.answer_all();
    page.leave_and_return(true, finished("1.2", "6.2"));
    page
}

/// What follows 1.2 has to be read after a return from the player. It comes when the viewer has left again.
fn away_after_a_look_up(is_on_play: bool) -> Driven {
    let mut server = Server::series(&[2, 2]);
    let second = server.refuse("episodes 2");
    let mut page = Driven::opened(server, "s", "series");
    page.on_episode("1.2");
    if is_on_play {
        page.on_button("play");
    }
    page.server.put("episodes 2", second);
    page.leave_and_return(true, finished("1.2", "1.2"));
    assert_eq!(page.play(), "Play S01E02");
    page.leave();
    page.answer("episodes 2");
    page
}

/// The same when `id` was finished and the player didn't know what follows it.
fn finished(started: &str, id: &str) -> Value {
    let mut played = played(started, id);
    let number: i64 = id.split_once('.').unwrap().1.parse().unwrap();
    played["finished"] = json!(number);
    played
}

fn placed(page: &Driven, row: &str) -> [Value; 2] {
    let row = page.section(row).unwrap();
    [row["remember"].clone(), row["remember_slot"].clone()]
}

#[test]
fn a_return_draws_the_page_as_it_was_left_with_every_row_in_its_place() {
    let mut page = series(&[4, 4]);
    page.on_card("episodes", "2.2", 3);
    page.on_card("related", "m2", 1);
    page.answer_all();
    page.leave_and_return(false, Value::Null);
    assert_eq!(page.drew, "all");
    assert_eq!(page.focus(), "related m2");
    assert_eq!(placed(&page, "episodes"), [json!(5), json!(3)]);
    assert_eq!(placed(&page, "related"), [json!(1), json!(1)]);
    assert_eq!(placed(&page, "cast"), [Value::Null, Value::Null]);
    assert_eq!(page.play(), "Play S02E02");
    // Only what other titles may have changed is read again.
    assert_eq!(page.asked(), names(&["collections"]));
    page.answer_all();
    // All of that was for one drawing.
    page.draw_again();
    assert!(!page.sends_focus());
    assert_eq!(placed(&page, "related"), [Value::Null, Value::Null]);
    assert_eq!(placed(&page, "episodes"), [json!(5), Value::Null]);
}

#[test]
fn nothing_new_is_read_while_the_viewer_is_away() {
    let mut page = Driven::new(Server::series(&[2, 2]));
    page.open("s", "series");
    page.leave();
    page.answer("title s");
    assert_eq!(page.asked(), names(&[]));
    page.come_back(false, Value::Null);
    let missing = ["seasons", "art", "collections", "similar"];
    assert_eq!(page.asked(), names(&missing));
}

#[test]
fn a_return_before_the_title_is_here_shows_the_loading_shape_again() {
    let mut page = Driven::new(Server::series(&[2]));
    page.open("s", "series");
    page.leave_and_return(false, Value::Null);
    let loading = [json!({ "step": "state", "loading": "series" })];
    assert_eq!(page.steps, loading);
    // The read goes on.
    assert_eq!(
        (page.drew.as_str(), page.asked()),
        ("", names(&["title s"]))
    );
    let title = page.server.refuse("title s");
    page.answer("title s");
    assert_eq!(page.ask("debug", json!({}))["state"], "failed");
    page.server.put("title s", title);
    page.leave_and_return(false, Value::Null);
    assert_eq!(page.steps, loading);
    page.answer_all();
    assert_eq!(page.play(), "Play S01E02");
}

#[test]
fn a_return_after_a_change_reads_a_title_that_is_still_to_come_again() {
    let mut page = Driven::new(Server::series(&[2]));
    page.open("s", "series");
    page.leave_and_return(true, Value::Null);
    assert_eq!(page.asked(), names(&["title s"]));
    // The first answer may be from before the change: it counts for nothing.
    assert_eq!(page.dropped.len(), 1);
    let new = std::mem::take(&mut page.asked);
    page.asked = std::mem::take(&mut page.dropped);
    page.answer("title s");
    assert_eq!(page.ask("debug", json!({}))["state"], "loading");
    page.asked = new;
    page.answer_all();
    assert_eq!(page.play(), "Play S01E02");
}

#[test]
fn what_failed_is_read_again_on_a_return() {
    let mut server = Server::series(&[2, 2]);
    let reads = ["art", "similar", "episodes 2", "title 1.2"];
    let answers = reads.map(|read| (read, server.refuse(read)));
    let mut page = Driven::opened(server, "s", "series");
    assert_eq!(page.rail(), "S1: 1.1 [1.2]");
    for (read, answer) in answers {
        page.server.put(read, answer);
    }
    page.leave_and_return(false, Value::Null);
    // The cards stay while the settings are read again.
    assert_eq!(page.rail(), "S1: 1.1 [1.2]@1 +2");
    let again = ["art", "episodes 2", "episode 1.2", "collections", "similar"];
    assert_eq!(page.asked(), names(&again));
    page.answer_all();
    assert_eq!(page.rail(), "S1: 1.1 [1.2] 2.1 2.2");
    assert_eq!(page.cards("related"), names(&["m1", "m2"]));

    // Seasons that couldn't be read come back too.
    let mut server = Server::series(&[2]);
    let seasons = server.refuse("seasons");
    let mut page = Driven::opened(server, "s", "series");
    page.server.put("seasons", seasons);
    page.leave_and_return(false, Value::Null);
    assert_eq!(page.rail(), "loading");
    page.answer_all();
    assert_eq!(page.play(), "Play S01E02");
}

/// A series that the server gives no answer about, but for what `reads` leaves out; and those answers.
fn silent(reads: &[&'static str]) -> (Driven, Vec<(&'static str, Value)>) {
    let mut server = Server::series(&[2, 2]);
    let answers = reads.iter().map(|read| (*read, server.refuse(read)));
    let answers = answers.collect();
    let mut page = Driven::new(server);
    page.is_silent = true;
    page.open("s", "series");
    page.answer_all();
    (page, answers)
}

fn server_is_back(page: &mut Driven, answers: Vec<(&str, Value)>) {
    for (read, answer) in answers {
        page.server.put(read, answer);
    }
    page.event(json!({ "event": "server_back" }));
}

#[test]
fn a_title_without_an_answer_is_read_again_once_the_server_is_back() {
    let (mut page, answers) = silent(&["title s"]);
    assert_eq!(page.ask("debug", json!({}))["state"], "failed");
    server_is_back(&mut page, answers);
    let loading = [json!({ "step": "state", "loading": "series" })];
    assert_eq!(page.steps, loading);
    assert_eq!(page.asked(), names(&["title s"]));
    page.answer_all();
    assert_eq!(page.play(), "Play S01E02");
}

#[test]
fn parts_without_an_answer_are_read_again_once_the_server_is_back() {
    let missing = ["art", "similar", "collections", "episodes 2", "title 1.2"];
    let (mut page, answers) = silent(&missing);
    assert_eq!(page.rail(), "S1: 1.1 [1.2]");
    page.on_button("play");
    server_is_back(&mut page, answers);
    let again = ["art", "episodes 2", "episode 1.2", "collections", "similar"];
    assert_eq!(page.asked(), names(&again));
    page.answer_all();
    assert_eq!(page.rail(), "S1: 1.1 [1.2] 2.1 2.2");
    assert_eq!(page.cards("related"), names(&["m1", "m2"]));
    assert_eq!(page.focus(), "play");
    // Once for each time.
    page.event(json!({ "event": "server_back" }));
    assert_eq!((page.asked(), page.drew.as_str()), (names(&[]), ""));

    let (mut page, answers) = silent(&["seasons"]);
    server_is_back(&mut page, answers);
    assert_eq!(page.rail(), "loading");
    page.answer_all();
    assert_eq!(page.play(), "Play S01E02");
}

#[test]
fn what_the_server_refused_stays_as_it_is_when_it_is_back() {
    for reads in [&["title s"][..], &["art", "similar", "seasons"]] {
        let mut server = Server::series(&[2]);
        let answers = reads.iter().map(|read| (*read, server.refuse(read)));
        let answers: Vec<_> = answers.collect();
        let mut page = Driven::opened(server, "s", "series");
        server_is_back(&mut page, answers);
        assert_eq!((page.asked(), page.drew.as_str()), (names(&[]), ""));
        assert_eq!(page.steps, [Value::Null; 0]);
    }
}

#[test]
fn a_change_the_page_could_not_read_is_read_once_the_server_is_back() {
    let (mut page, _) = silent(&["state"]);
    page.leave_and_return(true, Value::Null);
    page.answer_all();
    assert_eq!(page.play(), "Play S01E02");
    page.server.watch(&["1.2"]);
    server_is_back(&mut page, vec![("state", Value::Null)]);
    assert_eq!(page.asked(), names(&["state"]));
    page.answer_all();
    assert_eq!(page.asked(), names(&[]));
}

#[test]
fn the_collections_stay_until_their_new_answer_and_when_it_fails() {
    let row = |title: &str| {
        let facts = json!({ "title": title, "collection": null, "library_types": {} });
        json!({ "facts": facts, "cards": [driven::movie_card("c")] })
    };
    let mut server = Server::series(&[]);
    server.put("collections", row("Before"));
    let mut page = Driven::opened(server, "s", "series");
    let title = |page: &Driven| page.section("collections").map(|row| row["title"].clone());
    page.server.put("collections", row("After"));
    page.leave_and_return(false, Value::Null);
    assert_eq!(title(&page), Some(json!("Before")));
    page.answer("collections");
    assert_eq!(
        (page.drew.as_str(), title(&page)),
        ("all", Some(json!("After")))
    );
    page.server.refuse("collections");
    page.leave_and_return(false, Value::Null);
    page.answer("collections");
    assert_eq!(
        (page.drew.as_str(), title(&page)),
        ("", Some(json!("After")))
    );
    // The title is in none any more.
    page.server.put("collections", Value::Null);
    page.leave_and_return(false, Value::Null);
    page.answer("collections");
    assert_eq!((page.drew.as_str(), title(&page)), ("all", None));
}

#[test]
fn after_playback_the_state_is_read_and_its_failure_is_silent() {
    let mut page = series(&[3]);
    page.on_button("play");
    page.server.watch(&["1.2"]);
    page.leave_and_return(true, played("1.2", "1.2"));
    assert_eq!(
        (page.watched(), page.focus().as_str()),
        (names(&["1.1"]), "play")
    );
    page.answer("state");
    assert_eq!(page.watched(), names(&["1.1", "1.2"]));

    page.server.refuse("state");
    page.leave_and_return(true, Value::Null);
    page.answer("state");
    assert_eq!((page.drew.as_str(), page.alert().as_str()), ("", ""));
    // The viewer's own write tells, also when a return asked before it.
    page.leave_and_return(true, Value::Null);
    page.toggle("watched");
    page.end_write(true);
    page.answer("state");
    assert_eq!(
        page.alert(),
        "Updated, but couldn't refresh episodes. Try again."
    );
}

#[test]
fn a_return_from_the_player_selects_the_episode_it_recorded() {
    let mut page = series(&[4, 4]);
    page.on_card("episodes", "1.4", 3);
    page.leave_and_return(true, played("1.4", "2.1"));
    // It comes with the first drawing, in the slot of the one that played.
    assert_eq!(page.rail(), "S2: 1.1 1.2 1.3 1.4 [2.1]@3 2.2 2.3 2.4");
    assert_eq!(page.synopsis(), "Episode 2.1");
    assert_eq!(page.focus(), "episodes 2.1");
    assert!(page.asked().contains(&"episode 2.1".to_owned()));
    let playing = |(_, read): &(u32, Value)| read["what"] == "state" && read["playing"] == "2.1";
    assert!(page.asked.iter().any(playing));

    // Focus on Play stays there, and Play plays the next one.
    let mut page = series(&[4]);
    page.on_button("play");
    page.leave_and_return(true, played("1.2", "1.3"));
    assert_eq!(
        (page.play().as_str(), page.focus().as_str()),
        ("Play S01E03", "play")
    );
    assert_eq!(page.rail(), "S1: 1.1 1.2 [1.3]@1 1.4");
    assert_eq!(page.synopsis(), "Episode 1.3");
}

#[test]
fn a_return_to_the_episode_that_was_started_changes_nothing() {
    let mut page = series(&[4]);
    page.on_button("play");
    page.leave_and_return(true, played("1.2", "1.2"));
    page.answer_all();
    // The hero still shows the series.
    assert_eq!(page.synopsis(), "About the show");
    assert_eq!(page.play(), "Play S01E02");

    // Also when nothing follows it, or what follows can't be read.
    for next_fails in [false, true] {
        let mut server = Server::series(&[2, 2]);
        if next_fails {
            server.refuse("episodes 2");
        }
        let mut page = Driven::opened(server, "s", "series");
        let last = if next_fails { "1.2" } else { "2.2" };
        page.on_episode(last);
        page.leave_and_return(true, finished(last, last));
        page.answer_all();
        assert_eq!(page.synopsis(), format!("Episode {last}"));
        assert_eq!(page.focus(), format!("episodes {last}"));
    }
}

#[test]
fn a_finished_episode_without_a_known_next_one_is_looked_up() {
    // In the loaded seasons, with what its file plays besides it.
    let mut server = Server::series(&[4, 2]);
    server.episode("1.2")["episode_number_end"] = json!(3);
    let mut page = Driven::opened(server, "s", "series");
    page.on_button("play");
    page.leave_and_return(true, finished("1.2", "1.2"));
    assert_eq!(page.play(), "Play S01E04");
    page.leave_and_return(true, finished("1.4", "1.4"));
    assert_eq!(page.play(), "Play S02E01");

    // By reading them: the player went on by itself to the end of a season far away, and the one after it has no episodes.
    let mut page = series(&[2, 2, 2, 2, 2, 2, 0, 2]);
    let empty_but_counted = json!(3);
    page.server.0.get_mut("seasons").unwrap()["items"][6]["episode_count"] = empty_but_counted;
    page = Driven::opened(page.server, "s", "series");
    page.on_episode("1.2");
    page.answer_all();
    page.leave_and_return(true, finished("1.2", "6.2"));
    // Until it's known the page stays as it was left.
    assert_eq!(
        (page.play().as_str(), page.focus().as_str()),
        ("Play S01E02", "episodes 1.2")
    );
    let mut read = Vec::new();
    while page.play() == "Play S01E02" {
        let mut asked = page.asked().into_iter();
        let season = asked.find(|read| read.starts_with("episodes")).unwrap();
        assert!(page.rail().starts_with("S1: 1.1 [1.2]"));
        page.answer(&season);
        read.push(season);
    }
    assert_eq!(read, ["episodes 6", "episodes 7", "episodes 8"]);
    assert_eq!(
        (page.play().as_str(), page.focus().as_str()),
        ("Play S08E01", "episodes 8.1")
    );
}

#[test]
fn after_a_finished_special_comes_the_first_season_and_specials_come_after_none() {
    let mut server = Server::series(&[2, 2]);
    let specials = json!({ "season_number": 0, "episode_count": 1, "content_id": "season-0" });
    let seasons = server.0.get_mut("seasons").unwrap();
    seasons["items"].as_array_mut().unwrap().push(specials);
    let special = json!({ "content_id": "0.1", "episode_number": 1, "title": "Episode 0.1" });
    server.put("episodes 0", json!({ "items": [special] }));
    let mut page = Driven::opened(server, "s", "series");
    page.on_episode("0.1");
    page.leave_and_return(true, finished("0.1", "0.1"));
    assert_eq!(page.play(), "Play S01E01");
    page.leave_and_return(true, finished("1.1", "2.2"));
    assert_eq!(page.play(), "Play S02E02");
}

#[test]
fn a_look_up_goes_on_when_the_viewer_leaves_and_comes_back() {
    let mut page = looking_up();
    page.answer("episodes 6");
    page.answer("state");
    assert_eq!(page.drew, "all");
    page.leave_and_return(false, Value::Null);
    // What it has read so far isn't dropped, though it's far from the shown season.
    assert!(!page.asked().contains(&"episodes 6".to_owned()));
    assert_eq!(page.play(), "Play S01E02");
    page.answer_all();
    assert_eq!(
        (page.play().as_str(), page.focus().as_str()),
        ("Play S07E01", "episodes 7.1")
    );
}

#[test]
fn a_look_up_that_ends_while_the_viewer_is_away_is_followed_on_their_return() {
    let mut page = away_after_a_look_up(false);
    page.come_back(false, Value::Null);
    assert_eq!(
        (page.play().as_str(), page.focus().as_str()),
        ("Play S02E01", "episodes 2.1")
    );
    assert_eq!(page.rail(), "S2: 1.1 1.2 [2.1]@2 2.2");
}

#[test]
fn what_the_player_recorded_last_counts_after_a_look_up_too() {
    // They have played the same episode again, and stopped in it.
    let mut page = away_after_a_look_up(true);
    page.come_back(true, played("1.2", "1.2"));
    assert_eq!(
        (page.play().as_str(), page.focus().as_str()),
        ("Play S01E02", "play")
    );
}

#[test]
fn a_look_up_that_fails_selects_the_finished_episode() {
    let mut server = Server::series(&[2, 2, 2]);
    let third = server.refuse("episodes 3");
    let mut page = Driven::opened(server, "s", "series");
    page.on_button("play");
    page.leave_and_return(true, finished("1.2", "2.2"));
    page.answer_all();
    assert_eq!(
        (page.play().as_str(), page.focus().as_str()),
        ("Play S02E02", "play")
    );
    assert_eq!(page.synopsis(), "Episode 2.2");

    // The next return can read it.
    page.server.put("episodes 3", third);
    page.leave_and_return(true, finished("2.2", "2.2"));
    page.answer_all();
    assert_eq!(page.play(), "Play S03E01");
}

#[test]
fn a_viewer_who_has_moved_on_keeps_their_episode() {
    for goes_on_to_play in [false, true] {
        let mut page = looking_up();
        page.event(json!({ "event": "key" }));
        page.on_episode("2.1");
        if goes_on_to_play {
            page.on_button("play");
        }
        let focus = page.focus();
        page.answer_all();
        assert_eq!((page.play(), page.focus()), ("Play S02E01".into(), focus));
    }

    // A key pressed in the rail counts at once: the card it leads to comes with a later event.
    let mut page = looking_up();
    page.answer("episodes 6");
    page.event(json!({ "event": "key" }));
    page.answer("episodes 7");
    assert_eq!(
        (page.play().as_str(), page.focus().as_str()),
        ("Play S01E02", "episodes 1.2")
    );

    let mut page = looking_up();
    page.rest_on_tab(3);
    page.answer_all();
    assert_eq!(page.play(), "Play S03E01");

    // On a button they still get the next episode, and focus stays.
    let mut page = looking_up();
    page.event(json!({ "event": "key" }));
    page.on_button("watchlist");
    page.answer_all();
    assert_eq!(
        (page.play().as_str(), page.focus().as_str()),
        ("Play S07E01", "watchlist")
    );
}

#[test]
fn focus_to_put_back_waits_for_its_card_until_the_viewer_presses_a_key() {
    let left_on_similar = || {
        let server = Server::series(&[2]);
        let similar = server.0["similar"].clone();
        let mut page = Driven::opened(server, "s", "series");
        page.on_card("related", "m2", 1);
        // As on a page that was left before its similar titles came.
        page.page.similar = super::super::Part::Missing;
        page.server.put("similar", similar);
        page.leave_and_return(false, Value::Null);
        // The new view starts there, and says so. That is no choice of the viewer's.
        assert_eq!(page.focus(), "play");
        page
    };
    let mut page = left_on_similar();
    page.answer("collections");
    assert_eq!((page.drew.as_str(), page.focus().as_str()), ("all", "play"));
    page.answer("similar");
    assert_eq!(page.focus(), "related m2");
    assert_eq!(placed(&page, "related"), [json!(1), json!(1)]);

    let mut page = left_on_similar();
    page.event(json!({ "event": "key" }));
    page.answer("similar");
    assert_eq!((page.drew.as_str(), page.focus().as_str()), ("all", "play"));

    // A row that never comes gives focus to the nearest one below, else above.
    let mut page = left_on_similar();
    page.server.refuse("similar");
    page.answer("similar");
    assert_eq!(
        (page.drew.as_str(), page.focus().as_str()),
        ("all", "details")
    );
}

#[test]
fn start_over_gets_focus_back_when_its_episode_is_here() {
    let mut server = Server::series(&[2]);
    let started = json!({ "position_seconds": 600, "duration_seconds": 3600 });
    server.episode("1.2")["user_data"] = started;
    let mut page = Driven::new(server);
    page.open("s", "series");
    for read in ["title s", "art", "seasons"] {
        page.answer(read);
    }
    // Focus was on a button that the page doesn't have yet.
    page.event(json!({ "event": "focus", "action": "restart" }));
    page.leave_and_return(false, Value::Null);
    page.answer("collections");
    assert_eq!(page.focus(), "play");
    page.answer("episodes 1");
    assert_eq!(
        (page.play().as_str(), page.focus().as_str()),
        ("Resume S01E02", "restart")
    );
    // Once it's there, a drawing doesn't move focus to it again.
    page.on_button("play");
    page.answer_all();
    page.draw_again();
    assert_eq!(page.focus(), "play");
}

#[test]
fn a_return_from_the_whole_collection_goes_back_to_explore_all() {
    let row = |collection: Value, cards: &[&str]| {
        let cards: Vec<Value> = cards.iter().map(|id| driven::movie_card(id)).collect();
        let facts = json!({ "title": "The set", "collection": collection, "library_types": {} });
        json!({ "facts": facts, "cards": cards })
    };
    let collection = json!({ "id": "c", "user_collection": true });
    let mut server = Server::series(&[2]);
    server.put("collections", row(collection.clone(), &["a"]));
    let mut page = Driven::opened(server, "s", "series");
    let explore = "\0collections-explore-all";
    page.on_card("collections", explore, 1);
    // It is the last card, also when there are more titles now.
    page.server
        .put("collections", row(collection, &["a", "b", "c"]));
    page.leave_and_return(false, Value::Null);
    assert_eq!(page.cards("collections"), names(&["a", explore]));
    assert_eq!(page.focus(), format!("collections {explore}"));
    page.answer("collections");
    assert_eq!(page.cards("collections"), names(&["a", "b", "c", explore]));
    assert_eq!(page.focus(), format!("collections {explore}"));
    // The title is in several collections now, which have no such card.
    page.server
        .put("collections", row(Value::Null, &["one", "other"]));
    page.leave_and_return(false, Value::Null);
    page.answer("collections");
    assert_eq!(page.focus(), "collections other");
}

#[test]
fn a_card_that_is_gone_gives_its_place_to_the_next() {
    let mut server = Server::series(&[2]);
    let facts = json!({ "title": "Also in", "collection": null, "library_types": {} });
    let row = |ids: &[&str]| {
        let cards: Vec<Value> = ids.iter().map(|id| driven::movie_card(id)).collect();
        json!({ "facts": facts, "cards": cards })
    };
    server.put("collections", row(&["a", "b", "c"]));
    let mut page = Driven::opened(server, "s", "series");
    page.on_card("collections", "b", 1);
    page.server.put("collections", row(&["a", "c"]));
    page.leave_and_return(false, Value::Null);
    assert_eq!(page.focus(), "collections b");
    page.answer("collections");
    assert_eq!(page.focus(), "collections c");
    page.on_card("collections", "c", 1);
    // One that has only another place is followed.
    page.server.put("collections", row(&["c", "a"]));
    page.leave_and_return(false, Value::Null);
    page.answer("collections");
    assert_eq!(page.focus(), "collections c");
    // The row is gone.
    page.server.put("collections", Value::Null);
    page.leave_and_return(false, Value::Null);
    page.answer("collections");
    assert_eq!(page.focus(), "related m1");
}
