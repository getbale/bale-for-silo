//! The cards, their hero and their pictures.

use bale_core::api::ApiError;

use super::*;
use crate::landing_cards::HeroUpdate;

fn heroes(visit: &mut Visit) -> Vec<HeroUpdate> {
    std::mem::take(&mut visit.screen.heroes)
}

fn logo(content_id: &str, url: Option<&str>) -> Told {
    Told::Logo {
        content_id: content_id.to_owned(),
        url: url.map(str::to_owned),
    }
}

#[test]
fn a_card_shows_its_poster_and_what_the_list_says_of_it() {
    let visit = visit(library());
    let card = &visit.screen.rows[1].cards[2];
    assert_eq!(card.name, "Movie 3, In your library");
    assert!(card.face.watched && !card.explore);
    assert_eq!(
        card.art,
        ui::card_art::CardArt::Cover("image.tmdb.org/t/p/w500/3.jpg".to_owned())
    );
    assert_eq!(card.hero.title, "MOVIE 3");
    assert_eq!(card.hero.details, "In your library");
    assert_eq!(card.hero.ratings[0].text, "5.0");
}

#[test]
fn the_screen_reader_gets_the_cards_place_among_all() {
    let mut visit = visit(library());
    visit.focus_card(2, 1, 1);
    assert_eq!(visit.focused, Some((Some(6), "Movie 5".to_owned())));
}

#[test]
fn the_hero_gets_what_the_titles_page_says() {
    let mut visit = visit(library());
    let mut seen = 0;
    sent(&visit, &mut seen);
    visit.focus_card(1, 1, 1);
    visit.show_hero();
    assert_eq!(
        sent(&visit, &mut seen),
        ["GET /api/v2/requests/detail/movie/2"]
    );
    let [hero] = &heroes(&mut visit)[..] else {
        panic!("one hero");
    };
    assert_eq!(
        (hero.id.as_str(), hero.logo.as_deref()),
        ("tmdb:movie:2", None)
    );
    assert_eq!(hero.ratings[0].text, "8.0");
}

#[test]
fn a_title_of_the_library_brings_its_logo() {
    let mut visit = visit(library());
    visit.focus_card(1, 2, 2);
    asked(&mut visit);
    visit.show_hero();
    let content_id = "lib".to_owned();
    assert_eq!(asked(&mut visit), [Request::Logo { content_id }]);
    assert_eq!(heroes(&mut visit), []);
    // Another title's.
    visit.told(logo("other", Some("https://art.example/other.png")));
    assert_eq!(heroes(&mut visit), []);

    visit.told(logo("lib", Some("https://art.example/logo.png?exp=1")));
    let [hero] = &heroes(&mut visit)[..] else {
        panic!("one hero");
    };
    assert_eq!(hero.logo.as_deref(), Some("art.example/logo.png"));
    let steps = visit.page.step(page::Event::Drawn {
        event: landing_content::Event::WantPictures(vec!["art.example/logo.png".to_owned()]),
        place: 0,
    });
    let [Step::Pictures(pictures)] = &steps[..] else {
        panic!("pictures");
    };
    let url = pictures[0].1.as_ref().map(|address| address.url());
    assert_eq!(url, Some("https://art.example/logo.png?exp=1"));
}

#[test]
fn a_title_without_a_logo_has_its_scores_all_the_same() {
    let mut visit = visit(library());
    visit.focus_card(1, 2, 2);
    visit.show_hero();
    visit.told(logo("lib", None));
    let heroes = heroes(&mut visit);
    assert_eq!((heroes.len(), &heroes[0].logo), (1, &None));
    assert_eq!(heroes[0].ratings[0].text, "8.0");
}

#[test]
fn a_title_that_comes_too_late_is_left_out() {
    let mut visit = visit(library());
    visit.is_slow = true;
    visit.focus_card(1, 0, 0);
    visit.show_hero();
    visit.focus_card(1, 1, 1);
    visit.show_hero();
    visit.answer();
    assert_eq!(heroes(&mut visit), []);
    // New rows came meanwhile: their hero is asked for anew.
    visit.told(Told::Reenter { fallback: false });
    let list = visit.waiting.remove(1);
    let title = std::mem::replace(&mut visit.waiting, vec![list]);
    visit.answer();
    visit.waiting = title;
    visit.answer();
    assert_eq!(heroes(&mut visit), []);
}

#[test]
fn a_logo_that_comes_too_late_is_left_out() {
    let mut visit = visit(library());
    visit.focus_card(1, 2, 2);
    visit.show_hero();
    visit.focus_card(1, 1, 1);
    visit.show_hero();
    assert_eq!(heroes(&mut visit).len(), 1);
    visit.told(logo("lib", Some("https://art.example/logo.png")));
    assert_eq!(heroes(&mut visit), []);
}

#[test]
fn a_title_that_cant_be_read_leaves_the_hero_as_it_was() {
    let mut visit = visit(library());
    visit.library().title = None;
    visit.focus_card(1, 2, 2);
    asked(&mut visit);
    visit.show_hero();
    assert_eq!(asked(&mut visit), []);
    assert_eq!(heroes(&mut visit), []);
}

#[test]
fn a_hero_for_a_card_that_isnt_there_any_more_is_not_read() {
    let mut visit = visit(library());
    let before = visit.server.requests().len();
    visit.drawn(landing_content::Event::Hero {
        row: 1,
        column: 0,
        id: "tmdb:movie:9".to_owned(),
    });
    assert_eq!(visit.server.requests().len(), before);
}

#[test]
fn what_was_read_for_the_hero_is_forgotten_when_the_page_leaves() {
    let mut visit = visit(library());
    visit.focus_card(1, 1, 1);
    visit.show_hero();
    let score = |visit: &Visit| visit.screen.rows[1].cards[1].hero.ratings[0].text.clone();
    visit.leave();
    visit.enter();
    assert_eq!(score(&visit), "5.0");
}

#[test]
fn a_picture_the_list_doesnt_have_is_answered_with_none() {
    let mut visit = visit(library());
    let keys = ["image.tmdb.org/t/p/w500/1.jpg", "unknown"];
    let steps = visit.page.step(page::Event::Drawn {
        event: landing_content::Event::WantPictures(keys.map(str::to_owned).to_vec()),
        place: 0,
    });
    let [Step::Pictures(pictures)] = &steps[..] else {
        panic!("pictures");
    };
    let found = pictures
        .iter()
        .map(|(key, address)| (key.as_str(), address.is_some()));
    assert_eq!(
        found.collect::<Vec<_>>(),
        [(keys[0], true), (keys[1], false)]
    );
}

#[test]
fn a_viewer_who_changed_gets_no_hero() {
    let mut visit = visit(library());
    visit.is_slow = true;
    visit.focus_card(1, 1, 1);
    visit.show_hero();
    visit.fail(ApiError::Stopped);
    assert_eq!(heroes(&mut visit), []);
}
