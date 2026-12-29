//! The tabs of the seasons, the ends of the loaded episodes, and the episodes that aren't here.

use super::*;

fn ids(visit: &Visit) -> Vec<&str> {
    let cards = visit.screen.content.sections[0].cards.iter();
    cards.map(|card| &*card.id).collect()
}

fn selected(visit: &Visit) -> usize {
    visit.screen.content.sections[0].selected
}

/// Focus on the tab of the first season.
fn on_tabs() -> Visit {
    let mut visit = series();
    visit.key(Action::Down);
    assert_eq!(visit.on(), "Season 1, 2 episodes");
    visit
}

/// As every count of the app, with the separators of the viewer's region (ui-pages B.2 item 5).
#[test]
fn large_numbers_of_episodes_are_grouped() {
    let season = json!({ "content_id": "s-1", "season_number": 1, "episode_count": 2_284,
        "user_data": { "watched_count": 1_000, "unplayed_count": 1_284 } });
    let gaps = (3..=1_286).map(|number| {
        json!({ "content_id": format!("1-{number}"), "season_number": 1, "episode_number": number,
            "title": "Part", "air_date": "2024-10-04" })
    });
    let mut silo = Silo::with("catalog/series/show/seasons", json!({ "items": [season] }));
    silo.answers.insert(
        "catalog/items/s-1/unavailable-episodes".to_owned(),
        json!({ "items": gaps.collect::<Vec<_>>() }),
    );
    let mut visit = before(silo, start("show", "series"));
    let mut attach = attach();
    attach.thousands.separator = ".".to_owned();
    visit.enter_as(attach);
    visit.key(Action::Down);
    let section = &visit.screen.content.sections[0];
    assert_eq!(section.tabs[0].count, "1.284 left");
    assert_eq!(section.tabs[0].accessible_count, "1.284 episodes left");
    let run = section.cards.last().unwrap();
    assert_eq!(run.name, "1.284 missing episodes, 3 to 1286, show all");
    assert_eq!(run.gap.as_ref().unwrap().heading, "1.284 missing");
}

/// PM-Series-2, TM-10: a tab counts once focus has rested on it, and a fast pass selects nothing.
#[test]
fn a_seasons_tab_shows_it_once_focus_has_rested_on_it() {
    let mut visit = on_tabs();
    visit.key(Action::Right);
    let (_, passed) = visit.waits.pop().unwrap();
    visit.key(Action::Right);
    let timer = DWELL_TIMER;
    visit.step(Event::TimeUp {
        timer,
        ticket: passed,
    });
    assert_eq!(selected(&visit), 0);
    let reads = visit.requests().len();
    visit.time_up_of(DWELL_TIMER);
    assert_eq!(selected(&visit), 2);
    assert_eq!(visit.on(), "Season 3, 2 episodes");
    assert!(visit.requests().len() > reads);
    // Focus is still there: the season is shown just once.
    let drawings = visit.screen.drawings;
    visit.time_up_of(DWELL_TIMER);
    assert_eq!(visit.screen.drawings, drawings);
}

#[test]
fn the_dwell_is_told_with_its_time() {
    let mut visit = on_tabs();
    let event = Event::Drawn {
        event: detail_content::Event::Focus(Subject {
            first: 0,
            second: 1,
            about: About::Tab(2),
            name: "Season 2".to_owned(),
            in_row: None,
        }),
        place: 0,
    };
    let steps = page::Page::step(&mut visit.page, event);
    let waits = steps.iter().filter_map(|step| match step {
        Step::Wait { timer, after, .. } => Some((*timer, *after)),
        _ => None,
    });
    let after = Duration::from_millis(70);
    assert_eq!(waits.collect::<Vec<_>>(), [(DWELL_TIMER, after)]);
}

#[test]
fn a_tab_that_focus_has_left_selects_nothing() {
    let mut visit = on_tabs();
    visit.key(Action::Right);
    let ticket = visit.page.dwell.unwrap().0;
    visit.key(Action::Up);
    let timer = DWELL_TIMER;
    visit.step(Event::TimeUp { timer, ticket });
    assert_eq!(selected(&visit), 0);
}

#[test]
fn select_shows_a_season_at_once_and_plays_it_once_it_is_here() {
    let mut visit = on_tabs();
    for _ in 0..7 {
        visit.key(Action::Right);
    }
    visit.is_slow = true;
    visit.select();
    assert_eq!(selected(&visit), 7);
    assert_eq!(ids(&visit), [""; 0]);
    answer_all(&mut visit);
    assert_eq!(ids(&visit)[..2], ["4-1", "4-2"]);
    assert_eq!(play_label(&visit), "Resume S08E01");
}

#[test]
fn the_end_of_the_loaded_episodes_brings_the_next_season() {
    let mut visit = on_tabs();
    for _ in 0..7 {
        visit.key(Action::Right);
    }
    visit.is_slow = true;
    visit.select();
    answer(&mut visit, "a season's episodes");
    assert_eq!(ids(&visit), ["8-1", "8-2"]);
    visit
        .library()
        .refuse("catalog/series/show/seasons/7/episodes");
    answer_all(&mut visit);
    visit.library().refused.clear();
    visit.key(Action::Down);
    assert_eq!(visit.on(), "1  Part 8-1");
    let asks = |visit: &Visit| {
        let waits = waits(visit).into_iter();
        waits.filter(|name| *name == "a season's episodes").count()
    };
    assert_eq!(asks(&visit), 0);
    visit.key(Action::Left);
    assert_eq!(asks(&visit), 1);
    answer_all(&mut visit);
    assert!(ids(&visit).contains(&"7-2"));
    assert_eq!(visit.on(), "1  Part 8-1");
}

/// PM-Series-11, whose rules are tested in bale-core's `title_page/tests/episode_gaps.rs`.
#[test]
fn a_run_of_missing_episodes_unfolds_and_a_single_one_does_nothing() {
    let silo = Silo {
        has_gaps: true,
        ..Silo::default()
    };
    let mut visit = visit(silo, "show", "series");
    let cards = ["1-1", "1-2", "1-3", "2-1", "2-2", "missing:2-3"];
    assert_eq!(ids(&visit)[..6], cards);
    visit.go_to(Action::Down, "1  Part 1-1");
    visit.go_to(Action::Right, "4 missing episodes, 3 to 6, show all");
    asked(&mut visit);
    visit.select();
    let missing = ["2-3", "2-4", "2-5", "2-6"];
    assert_eq!(ids(&visit)[5..9], missing);
    assert_eq!(visit.on(), "3. Part 3, missing, aired October 4, 2024");
    asked(&mut visit);
    visit.select();
    assert_eq!(asked(&mut visit), []);
    assert_eq!(visit.offered(), None);
}

/// Before the episode is known, Play is called "Play" alone.
fn opened_slowly() -> Visit {
    let mut visit = before(Silo::default(), start("show", "series"));
    visit.is_slow = true;
    visit.enter_as(attach());
    while play_label(&visit) != "Play" {
        visit.answer();
    }
    visit
}

fn names(visit: &Visit) -> Vec<&str> {
    let mut names: Vec<_> = visit.said.iter().map(|(_, name)| name.as_str()).collect();
    names.dedup();
    names
}

/// SR-4: a screen reader says the button once, by its whole name.
#[test]
fn play_is_heard_once_it_has_its_episode() {
    let mut visit = opened_slowly();
    assert_eq!(visit.on(), "Play");
    assert!(names(&visit).is_empty(), "{:?}", visit.said);
    answer_all(&mut visit);
    assert_eq!(visit.on(), "Resume S01E01");
    assert_eq!(names(&visit), ["Resume S01E01"]);
}

#[test]
fn play_is_heard_without_its_episode_when_that_takes_long() {
    let mut visit = opened_slowly();
    visit.time_up_of(NAME_TIMER);
    assert_eq!(names(&visit), ["Play"]);
    answer_all(&mut visit);
    assert_eq!(names(&visit), ["Play", "Resume S01E01"]);
}

#[test]
fn a_move_away_from_play_is_heard_at_once() {
    let mut visit = opened_slowly();
    visit.key(Action::Up);
    let on = visit.on().to_owned();
    assert_ne!(on, "Play");
    assert_eq!(names(&visit), [on.as_str()]);
    // The time of the button is over: it hasn't the focus any more.
    visit.time_up_of(NAME_TIMER);
    assert_eq!(names(&visit), [on.as_str()]);
}
