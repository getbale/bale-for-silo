//! Upcoming and missing episodes in the rail (behavior-spec.md PM-Series-11).

use serde_json::{Value, json};

use super::*;

/// Season 1 has episodes 1 to 3, then 4 airs in a week and 5 in two. Season 2 misses its first two and has 3 and 4, then
/// misses 5 to 8 and has 9.
fn server() -> Server {
    let mut server = Server::series(&[3, 9]);
    let gap = |season: usize, number: usize, air_date: &str| {
        json!({ "content_id": format!("{season}.{number}"), "episode_number": number,
            "title": format!("Gap {number}"), "overview": "It happens.", "air_date": air_date })
    };
    server.put(
        "gaps 1",
        json!({ "items": [gap(1, 4, "2027-01-01"), gap(1, 5, "2027-01-08")] }),
    );
    let missing = [1, 2, 5, 6, 7, 8];
    let aired = missing.map(|number| gap(2, number, "2024-10-04"));
    server.put("gaps 2", json!({ "items": aired }));
    let rows = server.0.get_mut("episodes 2").unwrap()["items"]
        .as_array_mut()
        .unwrap();
    rows.retain(|row| {
        !missing
            .map(|number| json!(number))
            .contains(&row["episode_number"])
    });
    server
}

fn page() -> Driven {
    Driven::opened(server(), "s", "series")
}

const RUN: &str = "missing:2.5";

fn facts(page: &Driven) -> &Value {
    &page.screen["hero"]["metadata"][0]
}

#[test]
fn they_stand_among_the_episodes_and_change_nothing_else() {
    let page = page();
    assert_eq!(
        page.rail(),
        "S1: 1.1 [1.2] 1.3 1.4 1.5 2.1 2.2 2.3 2.4 missing:2.5 2.9"
    );
    assert_eq!(page.play(), "Play S01E02");
    let tabs = &page.section("episodes").unwrap()["tabs"];
    assert_eq!(tabs[0]["count"], "3 episodes");
}

#[test]
fn the_hero_shows_one_while_it_has_focus_and_play_keeps_its_episode() {
    let mut page = page();
    page.on_episode("1.3");
    page.answer_all();
    let line = facts(&page).clone();
    page.on_episode("1.4");
    assert_eq!(page.drew, "top");
    assert_eq!(page.synopsis(), "Gap 4 · It happens.");
    assert_eq!(facts(&page), "Airs Jan 1, 2027 · In 7 days");
    assert_eq!(page.scores(), "");
    assert_eq!(page.play(), "Play S01E03");
    assert!(page.asked().is_empty());

    page.on_episode("1.5");
    assert_eq!(facts(&page), "Airs Jan 8, 2027 · In 14 days");
    page.on_button("play");
    assert_eq!(page.drew, "top");
    assert_eq!(page.synopsis(), "Episode 1.3");
    assert_eq!(*facts(&page), line);

    // Down again leads to the card the rail was left on.
    page.draw_again();
    assert!(page.rail().contains("[1.5]"));
}

#[test]
fn its_season_is_the_shown_one() {
    let mut page = page();
    page.on_episode("2.2");
    // The view has selected the tab by itself; the next drawing says so too.
    page.draw_again();
    assert!(page.rail().starts_with("S2: "));
    assert_eq!(page.play(), "Play S01E02");
    // A run has no text of its own.
    page.on_episode(RUN);
    assert_eq!(page.synopsis(), "Episode 1.2");
    page.on_episode("2.9");
    assert_eq!(page.play(), "Play S02E09");
}

#[test]
fn a_picked_season_starts_with_its_missing_episodes_on_screen() {
    let mut page = page();
    page.choose(2);
    assert_eq!(
        page.rail(),
        "S2: 1.1 1.2 1.3 1.4 1.5 2.1 2.2 [2.3]@2 2.4 missing:2.5 2.9"
    );
    assert_eq!(page.play(), "Play S02E03");
}

#[test]
fn select_opens_a_run_and_nothing_else() {
    let mut page = page();
    let card = |page: &mut Driven, item: &str| {
        page.ask("card", json!({ "row": "episodes", "item": item }))
    };
    assert_eq!(card(&mut page, "1.4"), Value::Null);
    assert_eq!(card(&mut page, "2.1"), Value::Null);
    assert_eq!(card(&mut page, "2.5"), Value::Null);
    assert_eq!(card(&mut page, RUN), json!({ "missing_run": RUN }));

    page.on_card("episodes", RUN, 3);
    page.event(json!({ "event": "unfold", "item": RUN }));
    assert_eq!(
        page.rail(),
        "S2: 1.1 1.2 1.3 1.4 1.5 2.1 2.2 2.3 2.4 [2.5]@3 2.6 2.7 2.8 2.9"
    );
    assert_eq!(page.focus(), "episodes 2.5");
    assert_eq!(page.synopsis(), "Gap 5 · It happens.");
    assert_eq!(page.play(), "Play S01E02");
    assert_eq!(card(&mut page, "2.5"), Value::Null);

    // It is no run any more.
    page.event(json!({ "event": "unfold", "item": RUN }));
    assert_eq!(page.drew, "");
    page.leave_and_return(false, Value::Null);
    assert!(page.rail().ends_with("[2.5]@3 2.6 2.7 2.8 2.9"));
    assert_eq!(page.focus(), "episodes 2.5");
}

#[test]
fn a_season_without_an_episode_of_its_own_says_so() {
    let mut server = server();
    server.put("episodes 1", json!({ "items": [] }));
    server.put("episodes 2", json!({ "items": [] }));
    let page = Driven::opened(server, "s", "series");
    assert_eq!(page.rail(), "S1: empty");
}

#[test]
fn one_that_has_come_meanwhile_keeps_focus_and_becomes_plays() {
    let mut page = page();
    page.on_episode("1.4");
    let mut here = page.server.episode("1.3").clone();
    here["content_id"] = json!("1.4");
    here["episode_number"] = json!(4);
    let rows = page.server.0.get_mut("episodes 1").unwrap();
    rows["items"].as_array_mut().unwrap().push(here);
    let mut own = page.server.0["title 1.3"].clone();
    own["content_id"] = json!("1.4");
    own["episode_number"] = json!(4);
    page.server.put("title 1.4", own);
    page.leave_and_return(true, Value::Null);
    page.answer_all();
    assert!(
        page.rail().starts_with("S1: 1.1 1.2 1.3 [1.4] 1.5"),
        "{}",
        page.rail()
    );
    assert_eq!(page.focus(), "episodes 1.4");
}

#[test]
fn a_hidden_still_gives_way_to_the_series_art() {
    let art = |images: &str| {
        let mut server = server();
        server.set("title s", "backdrop_url", json!("/wide.webp"));
        server.set("title s", "poster_url", json!("/poster.webp"));
        server.set("art", "episode_images", json!(images));
        server.0.get_mut("gaps 1").unwrap()["items"][0]["still_url"] = json!("/still.webp");
        let mut page = Driven::opened(server, "s", "series");
        let cards = page.section("episodes").unwrap()["cards"].clone();
        let of = |at: usize| {
            let gap = &cards[at]["gap"];
            assert_eq!(cards[at].get("image").unwrap_or(&Value::Null), &Value::Null);
            [gap["still"].clone(), gap["background"].clone()]
        };
        let (first, second) = (of(3), of(4));
        let known = |keys: &[Value; 2]| keys.iter().filter(|key| !key.is_null()).count();
        assert_eq!((known(&first), known(&second)), (1, 1));
        let key = first.iter().find(|key| !key.is_null()).unwrap().clone();
        let address = page.ask("pictures", json!({ "keys": [key] }))[0].clone();
        assert_eq!(second[0], Value::Null);
        (address.as_str().unwrap().to_owned(), first[1] == second[1])
    };
    assert_eq!(art("show"), ("https://s/still.webp".to_owned(), false));
    let (address, is_series_art) = art("hide_unwatched");
    assert_ne!(address, "https://s/still.webp");
    assert!(is_series_art);
}

#[test]
fn a_card_carries_its_words() {
    let page = page();
    let cards = &page.section("episodes").unwrap()["cards"];
    let upcoming = &cards[3];
    assert_eq!(upcoming["title"], "4  Gap 4");
    assert_eq!(upcoming["season"], 0);
    assert_eq!(
        upcoming["gap"],
        json!({ "heading": "In 7 days", "date": "Fri, Jan 1", "spoken": "4. Gap 4, airs January 1, 2027" })
    );
    let run = &cards[9];
    assert_eq!(
        (&run["title"], &run["season"]),
        (&json!("5–8  Show all"), &json!(1))
    );
    assert_eq!(
        run["gap"],
        json!({ "heading": "4 missing", "date": "Oct 4, 2024", "missing": true, "opens": true,
            "spoken": "4 missing episodes, 5 to 8, show all" })
    );
}
