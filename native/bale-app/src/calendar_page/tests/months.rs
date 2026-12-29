//! Which months are read, kept and let go.

use bale_core::artwork_settings::{ArtworkSettings, EpisodeImages};
use ui::calendar::At;

use super::*;

fn months(names: &[&str]) -> Vec<String> {
    names
        .iter()
        .map(|name| format!("{name} following"))
        .collect()
}

#[test]
fn a_strip_over_two_months_reads_both_and_marks_their_days() {
    let mut visit = Visit::new(&[("2026-12-29", movie("a")), ("2027-01-01", movie("n"))]);
    visit.is_slow = true;
    visit.enter_on("2026-12-29");
    // The second month waits for the first one's settings.
    assert_eq!(visit.awaited(), ["2026-12"]);
    visit.answer();
    assert_eq!(
        (visit.screen.cards(), visit.screen.marked()),
        (vec!["a"], vec!["29"])
    );
    assert_eq!(visit.awaited(), ["2027-01"]);
    visit.answer();
    assert_eq!(visit.screen.marked(), ["29", "1"]);
    assert_eq!(visit.months(), months(&["2026-12", "2027-01"]));
}

#[test]
fn a_neighbour_that_fails_only_lacks_its_marks_and_is_read_when_it_is_wanted_again() {
    let mut visit = Visit::new(&[("2026-12-29", movie("a")), ("2027-01-01", movie("n"))]);
    visit.library().broken.insert("2027-01");
    visit.enter_on("2026-12-29");
    assert_eq!(
        (visit.screen.cards(), visit.screen.marked()),
        (vec!["a"], vec!["29"])
    );
    visit.library().broken.clear();
    visit.turn(1);
    visit.dwelt();
    assert_eq!(
        (visit.state(), visit.screen.marked()),
        ("empty", vec!["29", "1"])
    );
    assert_eq!(visit.months(), months(&["2026-12", "2027-01", "2027-01"]));
}

#[test]
fn a_neighbour_that_failed_gets_its_marks_when_the_server_is_back() {
    let mut visit = Visit::new(&[("2026-12-29", movie("a")), ("2027-01-01", movie("n"))]);
    visit.library().broken.insert("2027-01");
    visit.enter_on("2026-12-29");
    visit.drawn(calendar_content::Event::Enter);
    visit.library().broken.clear();
    visit.told(Told::ServerBack);
    assert_eq!(visit.screen.marked(), ["29", "1"]);
    // The day stays, and focus on its card.
    assert_eq!(
        (visit.screen.cards(), visit.screen.at),
        (vec!["a"], At::Grid)
    );
    assert_eq!(visit.months(), months(&["2026-12", "2027-01", "2027-01"]));
}

#[test]
fn the_selected_days_month_and_its_neighbours_are_kept() {
    let mut visit = Visit::new(&[]);
    visit.enter_on("2026-11-28");
    for _ in 0..5 {
        visit.turn(7);
        visit.dwelt();
    }
    assert_eq!(visit.screen.selected(), "Saturday, January 2");
    let read = months(&["2026-11", "2026-12", "2027-01"]);
    assert_eq!(visit.months(), read);
    // November is too far now, December isn't.
    for _ in 0..5 {
        visit.turn(-7);
        visit.dwelt();
    }
    assert_eq!(visit.months(), [&read[..], &months(&["2026-11"])].concat());
}

#[test]
fn a_month_that_is_let_go_on_its_way_is_not_kept() {
    let mut visit = Visit::new(&[("2026-12-26", movie("a"))]);
    visit.enter_on("2026-12-26");
    visit.is_slow = true;
    visit.turn(7);
    visit.dwelt();
    assert_eq!(visit.awaited(), ["2027-01"]);
    // Far away: only the picker goes there at once.
    visit.press_button(At::Month);
    use ui::calendar_content::PickerInput::{Choose, Page};
    for _ in 0..3 {
        visit.pick(Page(1));
    }
    visit.pick(Choose);
    assert_eq!(visit.screen.header.month, "Apr 2027");
    let january = visit.awaited().iter().position(|month| month == "2027-01");
    visit.answer_at(january.unwrap());
    let read = visit.months().len();
    visit.press_button(At::Month);
    for _ in 0..3 {
        visit.pick(Page(-1));
    }
    assert!(visit.awaited().contains(&"2027-01".to_owned()));
    assert_eq!(visit.months().len(), read);
}

#[test]
fn leaving_the_page_ends_the_reads_and_the_next_visit_reads_again() {
    let mut visit = Visit::open(&[("2026-12-26", movie("a"))]);
    visit.come_back();
    assert_eq!(visit.months(), months(&["2026-12", "2026-12"]));
    assert_eq!(visit.screen.cards(), ["a"]);
}

fn kept(visit: &Visit) -> Vec<ArtworkSettings> {
    let asked = visit.asked.iter().filter_map(|request| match request {
        Request::KeepArtwork { artwork } => Some(*artwork),
        _ => None,
    });
    asked.collect()
}

fn settings_reads(visit: &Visit) -> usize {
    let requests = visit.requests().into_iter();
    requests
        .filter(|target| target.contains("/effective"))
        .count()
}

#[test]
fn the_first_month_of_a_visit_reads_the_settings_for_the_others() {
    let mut visit = Visit::new(&[]);
    visit.library().settings = Some((false, true));
    visit.enter_on("2026-12-29");
    assert_eq!((visit.months().len(), settings_reads(&visit)), (2, 1));
    let read = ArtworkSettings {
        title_art: Some(false),
        episode_images: EpisodeImages::HideUnwatched,
    };
    assert_eq!(kept(&visit), [read]);
    visit.come_back();
    assert_eq!(settings_reads(&visit), 2);
}

#[test]
fn a_first_month_that_fails_leaves_the_settings_to_the_next_ones() {
    let mut visit = Visit::new(&[]);
    visit.library().settings = Some((false, true));
    visit.library().broken.insert("2026-12");
    visit.is_slow = true;
    visit.enter_on("2026-12-29");
    visit.answer();
    assert_eq!((visit.state(), kept(&visit).len()), ("error", 0));
    // January waited, and reads them itself.
    assert_eq!(visit.awaited(), ["2027-01"]);
    visit.answer();
    assert_eq!((settings_reads(&visit), kept(&visit).len()), (2, 1));
    // The next month that is asked for is the first one now.
    visit.library().broken.clear();
    visit.drawn(calendar_content::Event::Retry);
    visit.answer();
    assert_eq!((visit.state(), settings_reads(&visit)), ("empty", 3));
}

#[test]
fn settings_that_cannot_be_read_stay_as_the_app_knows_them() {
    let known = ArtworkSettings {
        title_art: Some(false),
        episode_images: EpisodeImages::HideUnwatched,
    };
    let unknown = ArtworkSettings {
        title_art: None,
        episode_images: EpisodeImages::Unknown,
    };
    for (artwork, expected) in [
        (Some(known), known),
        // Never read: titles have their logos.
        (
            None,
            ArtworkSettings {
                title_art: Some(true),
                ..unknown
            },
        ),
    ] {
        let mut months = Months::new();
        let mut terms = Terms {
            filter: "all",
            time: crate::host::LocalTime::default(),
            widths: places::widths(2.0),
            known: artwork.unwrap_or(unknown),
        };
        let (id, call) = months.load(day("2026-12-01"), &terms);
        assert!(call.is_some());
        let mut visit = Visit::open(&[("2026-12-26", movie("a"))]);
        visit.is_slow = true;
        visit.turn(7);
        visit.dwelt();
        let Some(Call::Month { arguments, .. }) = visit.waiting.first() else {
            panic!("no month");
        };
        let server = &visit.server;
        let stop = bale_core::api::Stop::default();
        let api = bale_core::api::Api {
            server: &server.base,
            headers: &[],
            stop: &stop,
        };
        let memory = &visit.memory;
        let answer = calendar_calls::month(
            api,
            &memory.settings_contract,
            &memory.calendar_art,
            arguments,
        );
        let (mut facts, month) = answer.unwrap();
        facts.settings = unknown;
        let arrival = months.answered(id, None, Some((facts, month)), &mut terms);
        assert_eq!(arrival.read, Some(unknown));
        assert_eq!(months.loaded(id).unwrap().settings, expected);
        assert_eq!(terms.known, expected);
    }
}
