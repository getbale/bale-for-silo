//! The first visit.

use ui::detail_content::State;
use ui::detail_loading::LoadingShape;

use super::*;
use crate::card_menu::CardAction;

const TITLE: &str = "catalog/items/show";

#[test]
fn a_title_that_has_to_be_read_shows_its_shape_first_and_then_part_after_part() {
    let mut visit = before(Silo::default(), start("show", "series"));
    visit.is_slow = true;
    visit.enter_as(attach());
    assert_eq!(visit.screen.state, State::Loading(LoadingShape::Series));
    assert_eq!(
        visit.asked,
        [Request::Page {
            title: "Detail".to_owned()
        }]
    );
    assert_eq!(waits(&visit), ["a title", "the settings of the tracks"]);

    visit.answer();
    assert_eq!(visit.screen.state, State::Content);
    assert_eq!(visit.screen.content.hero.title, "SHOW");
    let shows = |request: &&Request| matches!(request, Request::Shows { .. });
    let shown: Vec<_> = visit.asked.iter().filter(shows).collect();
    let content_id = "show".to_owned();
    assert_eq!(shown, [&Request::Shows { content_id }]);
    let title = "Show".to_owned();
    assert!(visit.asked.contains(&Request::Page { title }));
    answer_all(&mut visit);
    let rows = visit.screen.content.sections.iter();
    let rows: Vec<_> = rows.filter_map(|row| row.kind.as_deref()).collect();
    assert_eq!(rows, ["episodes", "related"]);
    assert_eq!(play_label(&visit), "Resume S01E01");
    // It was told just once.
    assert_eq!(visit.asked.iter().filter(shows).count(), 1);
}

#[test]
fn a_title_that_was_read_ahead_is_there_without_a_loading_shape() {
    let mut visit = before(Silo::default(), start("film", "movie"));
    visit.is_slow = true;
    visit.enter_as(attach());
    answer_all(&mut visit);
    // The same title from another page.
    visit.page = TitlePage::new(start("film", "movie"));
    visit.enter_as(attach());
    assert_eq!(visit.screen.state, State::Content);
    assert_eq!(visit.screen.content.hero.title, "HARBOR");
    assert_eq!(visit.on(), "Resume");
    assert!(!waits(&visit).contains(&"a title"));
    assert_eq!(reads(&visit, "catalog/items/film"), 1);
}

#[test]
fn a_title_that_cannot_be_read_says_why_and_retry_reads_it_again() {
    for (status, message, state) in [
        (404, "This title isn't available anymore.", "not-found"),
        (500, "Down for repairs", "failed"),
    ] {
        let mut silo = Silo::default();
        silo.refused.insert(TITLE.to_owned(), status);
        let mut visit = visit(silo, "show", "series");
        let button = "Retry".to_owned();
        let message = message.to_owned();
        assert_eq!(visit.screen.state, State::Error { message, button });
        assert_eq!(visit.on(), "Retry");
        let described = visit.page.describe();
        assert!(
            described.contains(&format!("state={state} ")),
            "{described}"
        );

        visit.library().refused.clear();
        visit.is_slow = true;
        visit.select();
        assert_eq!(visit.screen.state, State::Loading(LoadingShape::Series));
        answer_all(&mut visit);
        assert_eq!(visit.screen.state, State::Content);
        assert_eq!(visit.on(), "Resume S01E01");
    }
}

#[test]
fn a_title_that_failed_is_read_once_more_when_the_server_is_back() {
    for (status, comes) in [(404, false), (500, true)] {
        let mut silo = Silo::default();
        silo.refused.insert(TITLE.to_owned(), status);
        let mut visit = visit(silo, "show", "series");
        visit.library().refused.clear();
        visit.told(Told::ServerBack);
        assert_eq!(visit.screen.state == State::Content, comes, "{status}");
    }
}

/// A release in the Calendar opens its series there, also when that is only read the second time.
#[test]
fn a_series_opens_on_the_episode_it_was_opened_with() {
    let start = Start {
        season: Some(4),
        episode: Some("4-2".to_owned()),
        ..start("show", "series")
    };
    let mut visit = before(Silo::refusing(TITLE), start);
    visit.enter_as(attach());
    visit.library().refused.clear();
    visit.select();
    assert_eq!(play_label(&visit), "Resume S04E02");
    let episodes = &visit.screen.content.sections[0];
    let ids: Vec<_> = episodes.cards.iter().map(|card| &*card.id).collect();
    assert_eq!(ids[..2], ["2-1", "2-2"]);
    assert_eq!((ids.len(), episodes.selected), (10, 3));
}

/// Server docs/catalog-api.md "Library-scoped version lists". Titles like it come from every library.
#[test]
fn a_page_opened_from_a_library_reads_everything_in_it() {
    let start = Start {
        library: Some("7".to_owned()),
        ..start("show", "series")
    };
    let mut visit = before(Silo::default(), start);
    visit.enter_as(attach());
    visit.go_to(Action::Down, "1  Part 1-1");
    visit.change_card(CardAction::Watched);
    visit.go_to(Action::Right, "2  Part 1-2");
    visit.select();
    for request in visit.requests() {
        let is_of_library = request.contains("library_id=7");
        let is_catalog = request.contains("/catalog/items/") && !request.contains("/collections")
            || request.contains("/catalog/series/");
        assert_eq!(is_of_library, is_catalog, "{request}");
    }
    let Some(Request::OpenPlayer(play)) = visit.asked.last() else {
        panic!("{:?}", visit.asked);
    };
    assert_eq!(play.library.as_deref(), Some("7"));
}

#[test]
fn a_page_whose_login_has_ended_asks_nothing() {
    let mut visit = before(Silo::default(), start("show", "series"));
    visit.enter_as(Attach {
        current: false,
        ..attach()
    });
    assert_eq!(visit.requests(), [""; 0]);
    assert_eq!(visit.screen.state, State::Loading(LoadingShape::default()));
}

#[test]
fn a_late_answer_draws_nothing_on_a_page_that_was_left() {
    let mut visit = before(Silo::default(), start("show", "series"));
    visit.is_slow = true;
    visit.enter_as(attach());
    visit.leave();
    asked(&mut visit);
    let drawings = visit.screen.drawings;
    // What the page reads goes on: it is there when the viewer comes back.
    assert_eq!(waits(&visit), ["a title"]);
    visit.answer();
    assert_eq!(visit.screen.drawings, drawings);
    assert_eq!(asked(&mut visit), []);
    visit.enter_as(attach());
    assert_eq!(visit.screen.content.hero.title, "SHOW");
}

/// An episode without a still has its series' art, unless the viewer turned that off.
#[test]
fn the_settings_of_the_art_are_kept_for_the_other_pages() {
    let contract = "settings/contract/capabilities";
    let silo = Silo::refusing(contract);
    let mut visit = before(silo, start("show", "series"));
    visit.library().refused.insert(contract.to_owned(), 404);
    visit.enter_as(attach());
    let artwork = ArtworkSettings {
        title_art: Some(true),
        episode_images: EpisodeImages::Unsupported,
    };
    assert!(visit.asked.contains(&Request::KeepArtwork { artwork }));
}

/// What can't be read leaves what was known.
#[test]
fn settings_of_the_art_that_cannot_be_read_stay_what_they_were() {
    let silo = Silo::refusing("settings/contract/capabilities");
    let mut visit = before(silo, start("show", "series"));
    let artwork = ArtworkSettings {
        title_art: Some(false),
        episode_images: EpisodeImages::HideUnwatched,
    };
    visit.enter_as(Attach {
        artwork: Some(artwork),
        ..attach()
    });
    assert!(visit.asked.contains(&Request::KeepArtwork { artwork }));
}

/// The page may stay open past midnight, and what comes "Tomorrow" then comes today.
#[test]
fn the_date_is_that_of_the_drawing() {
    let mut visit = before(Silo::default(), start("show", "series"));
    visit.enter_as(Attach {
        tomorrow: Some(1_000),
        ..attach()
    });
    const DAY: i64 = 24 * 60 * 60;
    for (now, date) in [
        (999, (2026, 12, 26)),
        (1_000, (2026, 12, 27)),
        (999 + DAY, (2026, 12, 27)),
        (1_000 + 5 * DAY, (2027, 1, 1)),
    ] {
        page::Page::clock(&mut visit.page, now);
        let (year, month, day) = date;
        assert_eq!(visit.page.date(), Some(Date { year, month, day }), "{now}");
    }
}
