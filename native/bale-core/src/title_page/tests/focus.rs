//! Focus on an episode, the hero that follows it, and where a drawing sends focus.

use serde_json::{Value, json};

use super::*;

fn series(counts: &[usize]) -> Driven {
    Driven::opened(Server::series(counts), "s", "series")
}

#[test]
fn an_episode_with_focus_is_the_one_play_plays_and_the_hero_shows() {
    let mut page = series(&[4, 4]);
    page.on_episode("2.3");
    // The row is sliding: a full drawing would end that.
    assert_eq!(page.drew, "top");
    assert_eq!(page.synopsis(), "Episode 2.3");
    assert_eq!(page.play(), "Play S02E03");
    assert_eq!(page.ask("play", json!({}))["id"], "2.3");
    // The rail rests on it from now on, and its season is the shown one.
    page.draw_again();
    assert_eq!(page.rail(), "S2: 1.1 1.2 1.3 1.4 2.1 2.2 [2.3] 2.4");
    // Focus elsewhere leaves it so.
    page.on_button("play");
    assert_eq!(page.drew, "");
    page.on_card("related", "m1", 0);
    assert_eq!(
        (page.drew.as_str(), page.play().as_str()),
        ("", "Play S02E03")
    );
}

#[test]
fn show_series_info_goes_back_to_how_the_page_would_open() {
    // Not to the season of the episode it was opened with.
    let mut page = Driven::opened(Server::series(&[4, 4, 4]), "3.2", "episode");
    page.on_episode("2.3");
    page.on_button("more");
    page.event(json!({ "event": "info" }));
    assert_eq!(page.synopsis(), "About the show");
    assert_eq!(page.scores(), "series");
    assert_eq!(page.play(), "Play S01E02");
    assert!(page.rail().starts_with("S1: 1.1 [1.2]@1 1.3"));
    assert!(!page.sends_focus());

    // Before the seasons are here too.
    let mut page = Driven::new(Server::series(&[4, 4]));
    page.open("2.2", "episode");
    page.answer("title 2.2");
    page.answer("title s");
    page.event(json!({ "event": "info" }));
    assert_eq!(
        (page.synopsis().as_str(), page.play().as_str()),
        ("About the show", "Play")
    );
    page.answer_all();
    assert_eq!(page.play(), "Play S01E02");
}

#[test]
fn the_heros_scores_are_the_episodes_own_and_the_credit_is_the_series() {
    let mut page = series(&[4]);
    let credit = page.screen["hero"]["credit"].clone();
    assert_eq!(credit, "Starring Someone");
    assert_eq!(page.scores(), "series");
    page.on_episode("1.4");
    assert_eq!(page.scores(), "");
    page.answer("episode 1.4");
    assert_eq!((page.drew.as_str(), page.scores().as_str()), ("top", "1.4"));
    assert_eq!(page.screen["hero"]["credit"], credit);
    assert_eq!(
        page.steps,
        [json!({ "step": "keep", "titles": ["s", "1.4"] })]
    );
}

#[test]
fn the_own_title_of_the_episode_play_plays_is_read_when_that_changes() {
    let mut page = series(&[4]);
    let transitioning = |page: &mut Driven| page.ask("line", json!({}))["transitioning"] == true;
    assert!(!transitioning(&mut page));
    page.on_episode("1.3");
    assert_eq!(page.asked(), names(&["episode 1.3"]));
    assert!(transitioning(&mut page));
    page.on_episode("1.4");
    assert_eq!(page.asked(), names(&["episode 1.3", "episode 1.4"]));
    // An answer for the one before says nothing about this one.
    page.answer("episode 1.3");
    assert_eq!((page.drew.as_str(), page.steps.len()), ("", 0));
    page.answer("episode 1.4");
    assert!(!transitioning(&mut page));

    // The details line doesn't wait for one that can't be read.
    page.server.refuse("title 1.1");
    page.on_episode("1.1");
    page.answer("episode 1.1");
    assert_eq!(page.drew, "top");
    assert!(!transitioning(&mut page));
}

#[test]
fn a_folded_episode_is_known_by_the_row_that_plays_it() {
    let mut server = Server::series(&[4]);
    server.set(
        "episodes 1",
        "items",
        json!([
            { "content_id": "1.1", "episode_number": 1 },
            { "content_id": "1.2", "episode_number": 2, "episode_number_end": 3,
                "spanned_episodes": [{ "content_id": "1.3", "episode_number": 3 }] },
            { "content_id": "1.4", "episode_number": 4 },
        ]),
    );
    let mut page = Driven::new(server);
    page.open("1.3", "episode");
    for read in ["title 1.3", "title s", "seasons", "art"] {
        page.answer(read);
    }
    assert_eq!(page.play(), "Play S01E03");
    page.answer("episodes 1");
    assert_eq!(page.rail(), "S1: 1.1 [1.2]@1 1.4");
    assert_eq!(page.play(), "Play S01E02–E03");
    assert!(page.asked().contains(&"episode 1.2".to_owned()));
    page.answer_all();
    assert_eq!(page.scores(), "1.2");
    let plays = json!({ "id": "1.2", "episode_number_end": 3 });
    assert_eq!(page.ask("play", json!({})), plays);
}

/// `bale_ui` keeps focus on its card. The page says nothing about it: it may not know yet that focus has moved on.
#[test]
fn no_answer_takes_focus_from_its_card() {
    let mut server = Server::series(&[4, 4]);
    server.set("title s", "play_season_number", json!(2));
    let facts = json!({ "title": "Also in", "collection": null, "library_types": {} });
    let cards = json!([driven::movie_card("c1")]);
    server.put("collections", json!({ "facts": facts, "cards": cards }));
    let mut page = Driven::new(server);
    page.open("s", "series");
    for read in ["title s", "art", "seasons", "similar", "episodes 2"] {
        page.answer(read);
    }
    // A row arrives above.
    page.on_card("related", "m2", 1);
    page.answer("collections");
    assert_eq!(
        page.sections(),
        names(&["episodes", "cast", "collections", "related", "details"])
    );
    assert!(!page.sends_focus());
    // A season arrives before the rail's cards.
    page.on_episode("2.1");
    page.answer("episodes 1");
    assert_eq!(page.rail(), "S2: 1.1 1.2 1.3 1.4 [2.1] 2.2 2.3 2.4");
    assert!(!page.sends_focus());
}

#[test]
fn a_button_that_is_gone_gives_focus_to_play() {
    let mut server = Server::series(&[]);
    let started = json!({ "position_seconds": 600, "duration_seconds": 3600 });
    server.put(
        "title m",
        json!({ "content_id": "m", "type": "movie", "user_data": started }),
    );
    let mut page = Driven::opened(server, "m", "movie");
    let mut options = driven::options();
    for question in ["draw", "top"] {
        page.on_button("restart");
        let mut focus = |same_clock: bool| {
            options["same_clock"] = json!(same_clock);
            page.ask(question, options.clone())["focus"].take()
        };
        assert_eq!(focus(true), Value::Null);
        assert_eq!(focus(false), json!({ "action": 0 }));
        // Play has it now, though the view hasn't told so yet; also when the button is there again.
        assert_eq!(focus(false), Value::Null);
        assert_eq!(focus(true), Value::Null);
    }
}
