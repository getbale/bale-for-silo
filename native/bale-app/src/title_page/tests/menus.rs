//! "…", its selectors, and the reader of the synopsis.

use bale_core::formatting::options::SelectorOption;

use super::*;
use crate::host::Menu;

fn rows(menu: &Menu) -> Vec<(&str, Option<&str>)> {
    let rows = menu.rows.iter();
    rows.map(|row| (&*row.title, row.value.as_deref()))
        .collect()
}

/// The page of the movie with "…" open.
fn more() -> Visit {
    let mut visit = film();
    open_more(&mut visit);
    visit
}

fn open_more(visit: &mut Visit) {
    visit.go_to(Action::Right, "More");
    asked(visit);
    visit.select();
}

#[test]
fn more_lists_the_selectors_and_below_a_line_what_the_page_does() {
    let visit = more();
    let menu = visit.menu().unwrap();
    assert_eq!(menu.title.as_deref(), Some("More"));
    let expected = [
        ("Audio", Some("Auto · English 5.1")),
        ("Subtitles", Some("Auto · English")),
        ("Version", Some("Auto · 4K")),
        ("Add to Favorites", None),
        ("Mark Movie Unwatched", None),
    ];
    let labels = |rows: &[(&str, Option<&str>)]| {
        let labels = rows.iter().map(|(label, _)| (*label).to_owned());
        labels.collect::<Vec<_>>()
    };
    let shown = rows(&menu);
    assert_eq!(labels(&shown)[..4], labels(&expected)[..4]);
    assert_eq!(shown[4].0, "Mark Movie Watched");
    assert_eq!((menu.divider_before, menu.focus), (3, 0));
    let opens: Vec<bool> = menu.rows.iter().map(|row| row.drill_in).collect();
    assert_eq!(opens, [true, true, true, false, false]);
    // It opens beside its button.
    let button = menu.button.unwrap();
    assert_eq!(visit.buttons()[button], "More");
    assert_eq!((menu.anchor, menu.drill_in), (None, false));
}

#[test]
fn a_selector_opens_on_its_chosen_row_and_back_leads_to_its_row_of_more() {
    let mut visit = more();
    for (label, focus) in [("Audio", 0), ("Subtitles", 1), ("Version", 2)] {
        visit.choose(label);
        let menu = visit.menu().unwrap();
        assert_eq!(menu.title.as_deref(), Some(label));
        assert!(menu.drill_in);
        assert!(menu.rows[menu.focus].selected, "{menu:?}");
        assert_eq!(
            (menu.rows[0].title.as_str(), menu.divider_before),
            ("Auto", 0)
        );
        visit.told(Told::MenuBack);
        let menu = visit.menu().unwrap();
        assert_eq!((menu.title.as_deref(), menu.focus), (Some("More"), focus));
    }
    visit.told(Told::MenuBack);
    assert_eq!(visit.menu(), None);
    assert_eq!(visit.on(), "More");
}

/// Left goes back one level like Back; on the first level it does nothing (OV-4).
#[test]
fn left_leads_from_a_selector_to_its_row_of_more_and_no_further() {
    let mut visit = more();
    for (label, focus) in [("Audio", 0), ("Subtitles", 1), ("Version", 2)] {
        visit.choose(label);
        visit.told(Told::MenuLeft);
        let menu = visit.menu().unwrap();
        assert_eq!((menu.title.as_deref(), menu.focus), (Some("More"), focus));
        let requests = visit.asked.len();
        visit.told(Told::MenuLeft);
        assert_eq!(visit.asked.len(), requests, "{:?}", visit.asked);
    }
}

#[test]
fn a_pick_applies_at_once_and_the_player_gets_it() {
    let mut visit = more();
    visit.choose("Audio");
    visit.choose("Japanese");
    assert_eq!(visit.menu(), None);
    let details = &visit.screen.content.hero.details;
    assert!(details.starts_with("Japanese Stereo"), "{details}");
    assert_eq!(reads(&visit, "audio-prefs/film"), 1);
    visit.go_to(Action::Left, "Resume");
    visit.select();
    let Some(Request::OpenPlayer(play)) = visit.asked.last() else {
        panic!("{:?}", visit.asked);
    };
    assert_eq!(play.tracks.audio_index, Some(1));
}

/// A file is for this visit alone: nothing is saved.
#[test]
fn a_version_is_picked_for_this_play_alone() {
    let mut visit = more();
    let requests = visit.requests().len();
    visit.choose("Version");
    let row = visit.menu().unwrap().rows.len() - 1;
    visit.told(Told::MenuChosen { row });
    assert_eq!(visit.screen.content.hero.details, "Subtitles off · HD");
    visit.go_to(Action::Left, "Resume");
    visit.select();
    let tracks = Launch {
        file_id: Some("g".to_owned()),
        subtitle_index: Some(-1),
        ..auto()
    };
    let expected = Play {
        tracks,
        ..play("film")
    };
    assert_eq!(visit.asked.last(), Some(&Request::OpenPlayer(expected)));
    assert_eq!(visit.requests().len(), requests);
}

/// A row that can't be chosen is shown, and focus passes it by.
#[test]
fn focus_starts_on_the_chosen_row_or_the_first_that_can_be_chosen() {
    let option = |is_selected, is_enabled| SelectorOption {
        is_selected,
        is_enabled,
        ..SelectorOption::default()
    };
    for (options, focus) in [
        (vec![option(false, true), option(true, true)], 1),
        (vec![option(true, false), option(false, true)], 1),
        (vec![option(true, false)], 0),
        (Vec::new(), 0),
    ] {
        assert_eq!(more::first_focus(&options), focus);
    }
}

#[test]
fn the_flags_of_more_change_the_title() {
    let mut visit = more();
    visit.choose("Add to Favorites");
    assert_eq!(visit.menu(), None);
    assert_eq!(reads(&visit, "favorites/film"), 1);
    visit.select();
    visit.choose("Remove from Favorites");
    visit.library().watch("film");
    visit.select();
    visit.choose("Mark Movie Watched");
    assert_eq!(reads(&visit, "watched/film"), 1);
    // It has nothing to resume any more.
    assert_eq!(play_label(&visit), "Play");
}

#[test]
fn a_series_has_rows_of_its_own() {
    let mut visit = on_episodes();
    visit.go_to(Action::Right, "2  Part 1-2");
    visit.go_to(Action::Up, "Season 1, 2 episodes");
    visit.go_to(Action::Up, "Resume S01E02");
    open_more(&mut visit);
    let menu = visit.menu().unwrap();
    let own = &rows(&menu)[menu.divider_before..];
    let own: Vec<_> = own.iter().map(|(label, _)| *label).collect();
    let expected = [
        "Show Series Info",
        "Add to Favorites",
        "Mark Series Watched",
        "Mark Season 1 Watched",
    ];
    assert_eq!(own, expected);
    visit.library().watch("1-1");
    visit.library().watch("1-2");
    visit.choose("Mark Season 1 Watched");
    assert_eq!(reads(&visit, "watched/s-1"), 1);

    assert_eq!(visit.screen.content.hero.synopsis, "Part 1-2");
    visit.select();
    visit.choose("Show Series Info");
    assert_eq!(visit.screen.content.hero.synopsis, "All about it");
}

/// An episode whose series can't be read has its own page, which leads there.
#[test]
fn an_episode_alone_leads_to_its_season_and_its_series() {
    let start = Start {
        library: Some("7".to_owned()),
        ..start("2-1", "episode")
    };
    let silo = Silo::refusing("catalog/items/show");
    let mut visit = before(silo, start);
    visit.enter_as(attach());
    let (series_id, library) = ("show".to_owned(), Some("7".to_owned()));
    open_more(&mut visit);
    visit.choose("Go to Season 2");
    let season = Request::Episode {
        series_id: series_id.clone(),
        season: 2,
        episode_id: None,
        library: library.clone(),
    };
    assert_eq!(visit.asked.last(), Some(&season));
    visit.select();
    visit.choose("Go to Series");
    let series = Request::Title {
        content_id: series_id,
        kind: Some("series".to_owned()),
        library,
    };
    assert_eq!(visit.asked.last(), Some(&series));
}

#[test]
fn a_menu_that_did_not_open_gives_focus_back() {
    let mut visit = more();
    asked(&mut visit);
    visit.told(Told::MenuFailed);
    assert_eq!(asked(&mut visit), [Request::CloseMenu]);
    visit.told(Told::MenuChosen { row: 0 });
    visit.told(Told::MenuBack);
    assert_eq!(asked(&mut visit), []);
    visit.select();
    assert!(visit.menu().is_some());
}

#[test]
fn a_row_that_is_not_there_leaves_the_menu_open() {
    let mut visit = more();
    asked(&mut visit);
    visit.told(Told::MenuChosen { row: 99 });
    assert_eq!(asked(&mut visit), []);
    visit.told(Told::MenuChosen { row: 0 });
    assert_eq!(visit.menu().unwrap().title.as_deref(), Some("Audio"));
}

// ---- The synopsis

#[test]
fn the_synopsis_opens_the_whole_text_of_the_title() {
    let mut visit = film();
    visit.go_to(Action::Up, "A harbor.");
    asked(&mut visit);
    visit.select();
    let Some(Request::Reader {
        title,
        tagline,
        text,
        ..
    }) = visit.asked.last()
    else {
        panic!("{:?}", visit.asked);
    };
    assert_eq!(
        (title.as_str(), tagline.as_deref(), text.as_str()),
        ("Harbor", Some("Ships."), "A harbor.")
    );
}

#[test]
fn the_synopsis_of_an_episode_is_the_episodes() {
    let path = "catalog/series/show/seasons/1/episodes";
    let episodes = json!({ "items": [{ "content_id": "1-1", "episode_number": 1, "title": "Part 1-1" },
        { "content_id": "1-2", "episode_number": 2, "title": "Part 1-2", "overview": "It goes on." }] });
    let mut visit = visit(Silo::with(path, episodes), "show", "series");
    visit.go_to(Action::Down, "1  Part 1-1");
    visit.go_to(Action::Right, "2  Part 1-2");
    for _ in 0..3 {
        visit.key(Action::Up);
    }
    assert_eq!(visit.on(), "Part 1-2 · It goes on.");
    visit.select();
    let is_reader = |request: &&Request| matches!(request, Request::Reader { .. });
    let reader = visit.asked.iter().rfind(is_reader);
    let Some(Request::Reader { title, text, .. }) = reader else {
        panic!("{:?}", visit.asked);
    };
    assert_eq!((title.as_str(), text.as_str()), ("Part 1-2", "It goes on."));
}
