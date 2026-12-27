//! What a card's title adds to its hero.

use bale_core::title_calls::TitleArguments;

use super::*;
use crate::landing_cards::HeroUpdate;

fn with_titles(titles: Vec<(&'static str, Value)>) -> Library {
    Library {
        titles,
        ..library()
    }
}

fn directed(by: &str) -> Value {
    json!({ "type": "movie", "title": "Title", "crew": [{ "name": by, "job": "Director" }],
        "rating_imdb": 8.1 })
}

fn ids_read_ahead(visit: &mut Visit) -> Vec<TitleArguments> {
    std::mem::take(&mut visit.read_ahead)
}

fn title(id: &str) -> TitleArguments {
    TitleArguments::for_page(id.to_owned(), Some("7".to_owned()))
}

#[test]
fn the_hero_gets_its_titles_scores_and_credit() {
    let mut visit = visit(
        recommended(None),
        with_titles(vec![("b", directed("Someone"))]),
    );
    visit.focus_card(1, 1, 1);
    visit.show_hero();
    let [hero] = &visit.screen.heroes[..] else {
        panic!("{:?}", visit.screen.heroes);
    };
    assert_eq!(hero.id, "b");
    assert_eq!(hero.ratings[0].text, "8.1");
    assert_eq!(hero.metadata, ["2024"]);
    assert!(hero.credit.contains("Someone"), "{}", hero.credit);
    // It keeps the logo that the card said.
    assert_eq!(hero.logo, None);
}

#[test]
fn the_titles_around_a_card_are_read_ahead_in_its_library() {
    let mut visit = visit(recommended(None), library());
    visit.focus_card(1, 0, 0);
    visit.show_hero();
    let around = ids_read_ahead(&mut visit);
    assert_eq!(around, ["a", "b", "c"].map(title));
    // An episode's series too, whose page it opens.
    visit.focus_card(0, 0, 0);
    visit.show_hero();
    let around = ids_read_ahead(&mut visit);
    assert!(around.contains(&title("s")) && around.contains(&title("e")));
}

#[test]
fn an_episodes_hero_ends_with_its_series_credit() {
    let episode = json!({ "type": "episode", "title": "Episode", "series_id": "s", "season_number": 1,
        "episode_number": 2, "rating_imdb": 7.0 });
    let series = json!({ "type": "series", "title": "Series", "content_rating": "tv-ma",
        "cast": [{ "name": "Someone" }], "rating_imdb": 9.0 });
    let titles = vec![("e", episode), ("s", series)];
    let mut visit = visit(recommended(None), with_titles(titles));
    visit.is_slow = true;
    visit.show_hero();
    visit.answer();
    assert_eq!(visit.screen.heroes.len(), 1);
    visit.answer();
    let [alone, whole] = &visit.screen.heroes[..] else {
        panic!("{:?}", visit.screen.heroes);
    };
    assert_eq!((&*alone.credit, &*alone.id), ("", "e"));
    assert_eq!(whole.credit, "Starring Someone");
    assert!(whole.metadata[0].contains("TV-MA"), "{:?}", whole.metadata);
    // The scores stay the episode's.
    assert_eq!(whole.ratings, alone.ratings);
    assert_eq!(whole.ratings[0].text, "7.0");
}

#[test]
fn a_late_answer_does_not_come_to_a_card_that_lost_focus() {
    let titles = vec![("a", directed("First")), ("b", directed("Second"))];
    let mut visit = visit(recommended(None), with_titles(titles));
    visit.is_slow = true;
    visit.focus_card(1, 0, 0);
    visit.show_hero();
    visit.focus_card(1, 1, 1);
    visit.show_hero();
    visit.answer();
    assert!(visit.screen.heroes.is_empty());
    visit.answer();
    let ids = |heroes: &[HeroUpdate]| {
        heroes
            .iter()
            .map(|hero| hero.id.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&visit.screen.heroes), ["b"]);
}

#[test]
fn a_title_that_cannot_be_read_leaves_the_card_as_it_is() {
    let mut visit = visit(recommended(None), library());
    visit.focus_card(1, 0, 0);
    visit.show_hero();
    assert!(visit.screen.heroes.is_empty());
    assert_eq!(visit.screen.state, State::Content);
}

#[test]
fn the_hero_of_rows_that_were_replaced_is_not_read() {
    let mut visit = visit(recommended(None), library());
    visit.is_slow = true;
    visit.drawn(landing_content::Event::Hero {
        row: 1,
        column: 0,
        id: "gone".into(),
    });
    assert!(visit.waiting.is_empty() && visit.read_ahead.is_empty());
}
