//! The seasons over the episodes: which one opens, what a pick does, and which ones are loaded.

use serde_json::json;

use super::*;

fn series(counts: &[usize]) -> Driven {
    Driven::opened(Server::series(counts), "s", "series")
}

/// Up to where the seasons are listed.
fn listed(server: Server) -> Driven {
    let mut page = Driven::new(server);
    page.open("s", "series");
    for read in ["title s", "art", "seasons"] {
        page.answer(read);
    }
    page
}

#[test]
fn a_page_opens_on_the_season_of_its_play_target_and_never_on_specials_by_itself() {
    let shown = |seasons: &[i64], play_season: i64| {
        let mut server = Server::series(&[4]);
        let seasons = seasons.iter();
        let seasons = seasons.map(|number| json!({ "season_number": number, "episode_count": 2 }));
        server.put("seasons", json!({ "items": seasons.collect::<Vec<_>>() }));
        server.set("title s", "play_season_number", json!(play_season));
        listed(server).rail()
    };
    assert_eq!(shown(&[0, 1, 2], 2), "S2: +2");
    assert_eq!(shown(&[0, 1, 2], 0), "S1: +2");
    assert_eq!(shown(&[0, 3], 7), "S3: +2");
    assert_eq!(shown(&[0], 0), "S0: +2");
}

#[test]
fn the_rail_rests_on_the_suggested_episode_in_the_middle_slot_of_one_drawing() {
    let mut page = listed(Server::series(&[4, 4]));
    assert_eq!(
        (page.rail().as_str(), page.play().as_str()),
        ("S1: +4", "Play")
    );
    page.answer("episodes 1");
    // The first one is watched.
    assert_eq!(page.rail(), "S1: 1.1 [1.2]@1 1.3 1.4 +3");
    assert_eq!(page.play(), "Play S01E02");
    // The hero stays the series' until an episode is chosen.
    assert_eq!(page.synopsis(), "About the show");
    page.answer("episodes 2");
    assert_eq!(page.rail(), "S1: 1.1 [1.2] 1.3 1.4 2.1 2.2 2.3 2.4");
}

#[test]
fn a_picked_season_is_shown_at_once_and_takes_over_when_its_episodes_are_here() {
    let mut page = listed(Server::series(&[4, 2, 9]));
    page.answer("episodes 1");
    page.rest_on_tab(3);
    assert_eq!(
        (page.drew.as_str(), page.rail().as_str()),
        ("all", "S3: +4")
    );
    assert_eq!(page.synopsis(), "About the show");
    assert_eq!(page.play(), "Play S01E02");
    page.answer("episodes 3");
    assert!(page.rail().starts_with("S3: +2 [3.1]@0 3.2"));
    assert_eq!(page.synopsis(), "Episode 3.1");
    assert_eq!(page.play(), "Play S03E01");
    assert!(!page.sends_focus());

    // One whose episodes are here takes over at once.
    page.answer_all();
    page.choose(2);
    assert_eq!(page.asked(), names(&["episode 2.1"]));
    assert_eq!(page.play(), "Play S02E01");
    assert!(page.rail().contains("[2.1]@0"));
}

#[test]
fn a_rested_tab_counts_only_while_focus_is_on_it() {
    let mut page = series(&[4, 4]);
    page.on_tab(2);
    page.on_button("play");
    page.event(json!({ "event": "rested", "tab": 2 }));
    assert_eq!(
        (page.drew.as_str(), page.play().as_str()),
        ("", "Play S01E02")
    );
    // Select needs no rest, and there may be no season with that number any more.
    page.choose(9);
    assert_eq!(page.drew, "");
    page.choose(2);
    assert_eq!(page.play(), "Play S02E01");
}

#[test]
fn a_pick_joins_the_read_that_is_under_way() {
    let mut page = listed(Server::series(&[4, 4]));
    page.answer("episodes 1");
    assert!(page.asked().contains(&"episodes 2".to_owned()));
    // Asking for it twice would fail the test.
    page.rest_on_tab(2);
    assert_eq!(page.rail(), "S2: +4");
    page.answer("episodes 2");
    assert_eq!(page.play(), "Play S02E01");
}

#[test]
fn the_page_goes_back_from_a_season_that_cannot_be_read() {
    let mut server = Server::series(&[4, 4, 4, 4]);
    server.refuse("episodes 3");
    server.refuse("episodes 4");
    let mut page = listed(server);
    page.answer("episodes 1");
    // Two picks one after the other: the first one's answer is no longer waited for.
    page.rest_on_tab(3);
    page.rest_on_tab(4);
    assert_eq!(page.rail(), "S4: +4");
    page.answer("episodes 4");
    assert_eq!(page.rail(), "S3: +4");
    page.answer("episodes 3");
    assert_eq!(page.rail(), "S1: 1.1 [1.2] 1.3 1.4 +3");
    assert_eq!(page.synopsis(), "About the show");
    assert_eq!(page.play(), "Play S01E02");
}

#[test]
fn select_on_a_tab_reads_a_failed_or_empty_season_again() {
    let mut server = Server::series(&[4, 4, 0]);
    let second = server.0["episodes 2"].clone();
    server.refuse("episodes 2");
    let mut page = Driven::opened(server, "s", "series");
    assert_eq!(page.rail(), "S1: 1.1 [1.2] 1.3 1.4");
    // Focus alone reads it again too: it isn't on screen.
    page.rest_on_tab(2);
    assert_eq!(page.asked(), names(&["episodes 2"]));
    page.server.put("episodes 2", second);
    page.answer_all();
    assert_eq!(page.play(), "Play S02E01");

    page.rest_on_tab(3);
    assert_eq!(page.rail(), "S3: empty");
    page.event(json!({ "event": "rested", "tab": 3 }));
    assert_eq!((page.drew.as_str(), page.asked()), ("", names(&[])));
    page.choose(3);
    assert_eq!(page.asked(), names(&["episodes 3"]));
    assert_eq!(page.rail(), "S3: +1");
    let row = json!([{ "content_id": "3.1", "episode_number": 1 }]);
    page.server.set("episodes 3", "items", row);
    page.answer("episodes 3");
    assert_eq!(page.play(), "Play S03E01");
    // On the shown season with episodes it does nothing.
    page.answer_all();
    page.on_episode("2.2");
    page.choose(2);
    assert_eq!(
        (page.drew.as_str(), page.play().as_str()),
        ("", "Play S02E02")
    );
}

#[test]
fn an_empty_season_says_so_and_play_keeps_its_episode() {
    let mut page = series(&[4, 0]);
    page.rest_on_tab(2);
    assert_eq!(page.rail(), "S2: empty");
    assert_eq!(page.play(), "Play S01E02");
    assert_eq!(page.ask("play", json!({}))["id"], "1.2");

    // The season picked before it may still be on its way: Play gets that one's first episode then.
    let mut page = listed(Server::series(&[4, 4, 0]));
    page.answer("episodes 1");
    page.rest_on_tab(2);
    page.rest_on_tab(3);
    page.answer("episodes 3");
    assert_eq!(
        (page.rail().as_str(), page.play().as_str()),
        ("S3: empty", "Play S01E02")
    );
    page.answer("episodes 2");
    assert_eq!(
        (page.rail().as_str(), page.play().as_str()),
        ("S3: empty", "Play S02E01")
    );

    // Also when the season a page opens with can't be read: there is none to go back to.
    let mut server = Server::series(&[4]);
    server.refuse("episodes 1");
    let page = Driven::opened(server, "s", "series");
    assert_eq!(
        (page.rail().as_str(), page.play().as_str()),
        ("S1: empty", "Play")
    );
}

#[test]
fn the_seasons_around_the_shown_one_are_read_one_at_a_time_left_first() {
    let mut server = Server::series(&[2; 9]);
    server.set("title s", "play_season_number", json!(5));
    let mut page = listed(server);
    let mut read = Vec::new();
    loop {
        let asked = page.asked().into_iter();
        let seasons: Vec<String> = asked.filter(|name| name.starts_with("episodes")).collect();
        assert!(seasons.len() < 2, "{seasons:?} are read at once");
        let Some(season) = seasons.into_iter().next() else {
            break;
        };
        page.answer(&season);
        read.push(season.replace("episodes ", ""));
        if read.len() == 3 {
            // The one on the left is further away than its placeholders say.
            assert_eq!(page.rail(), "S5: 3.1 3.2 4.1 4.2 [5.1] 5.2 +2");
        }
    }
    assert_eq!(read, ["5", "4", "3", "6", "7"]);
    assert!(!page.rail().contains('+'));

    // One the viewer has gone away from is still waited for before the next.
    let mut page = listed(Server::series(&[2; 9]));
    page.answer("episodes 1");
    page.rest_on_tab(8);
    page.answer("episodes 8");
    let neighbours = |page: &Driven| {
        let asked = page.asked().into_iter();
        let seasons = asked.filter(|name| name.starts_with("episodes"));
        seasons.collect::<Vec<_>>()
    };
    assert_eq!(neighbours(&page), ["episodes 2"]);
    page.answer("episodes 2");
    assert_eq!(neighbours(&page), ["episodes 7"]);
}

#[test]
fn a_neighbour_that_failed_is_passed_over_until_a_press_at_that_end() {
    let mut server = Server::series(&[2, 9, 2]);
    server.set("title s", "play_season_number", json!(2));
    let first = server.0["episodes 1"].clone();
    server.refuse("episodes 1");
    let mut page = listed(server);
    page.answer("episodes 2");
    assert!(page.rail().starts_with("S2: +2 [2.1]@1 2.2"));
    page.answer("episodes 1");
    // It has no placeholders any more, and the other side goes on.
    assert!(page.rail().starts_with("S2: [2.1] 2.2"));
    assert!(page.asked().contains(&"episodes 3".to_owned()));
    page.answer_all();
    assert_eq!(page.asked(), names(&[]));

    page.event(json!({ "event": "edge", "side": "right" }));
    assert_eq!((page.drew.as_str(), page.asked()), ("", names(&[])));
    page.server.put("episodes 1", first);
    page.event(json!({ "event": "edge", "side": "left" }));
    assert_eq!(page.asked(), names(&["episodes 1"]));
    assert!(page.rail().starts_with("S2: +2 [2.1] 2.2"));
    page.answer_all();
    assert!(page.rail().starts_with("S2: 1.1 1.2 [2.1]"));
}

#[test]
fn a_season_far_from_the_shown_one_is_dropped_unless_play_plays_from_it() {
    let loaded = |page: &Driven| {
        let rows = page.page.seasons.rows().iter();
        let loaded = rows.filter(|row| row.episodes.get().is_some());
        let numbers = loaded.map(|row| row.season.number);
        numbers.collect::<Vec<_>>()
    };
    let mut page = series(&[2, 2, 2, 2, 2, 2, 2, 2, 0]);
    assert_eq!(loaded(&page), [1, 2, 3, 4, 5]);
    // The empty one leaves Play its episode, whose season isn't read again.
    page.choose(9);
    let mut read = Vec::new();
    while let Some(next) = page.asked().into_iter().next() {
        page.answer(&next);
        read.push(next);
    }
    let seasons = ["episodes 9", "episodes 8", "episodes 7", "episodes 6"];
    assert_eq!(read, seasons);
    assert_eq!(page.rail(), "S9: empty");
    assert_eq!(loaded(&page), [1, 5, 6, 7, 8, 9]);
    assert_eq!(page.play(), "Play S01E02");
    page.choose(8);
    page.answer_all();
    assert_eq!(loaded(&page), [5, 6, 7, 8, 9]);

    // Nothing that is still on screen is dropped: focus is on its way along the rail.
    page.on_episode("5.1");
    assert_eq!(page.drew, "top");
    assert_eq!(loaded(&page), [5, 6, 7, 8, 9]);
    assert_eq!(page.asked(), names(&["episodes 4", "episode 5.1"]));
    page.answer_all();
    assert_eq!(loaded(&page), [3, 4, 5, 6, 7]);
}
