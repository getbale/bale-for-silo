//! Focus: where it comes, what a screen reader hears, opening a card and coming back to it.

use bale_core::catalog::edits::{Flags, Restore};
use ui::calendar::At;
use ui::calendar_content::PickerInput;

use super::*;
use crate::page::Event as PageEvent;

fn releases() -> Vec<(&'static str, Value)> {
    vec![
        ("2026-12-26", episode("e1", " show ", 2)),
        ("2026-12-26", movie("m1")),
        ("2026-12-26", movie("m2")),
        ("2026-12-26", episode("lost", " ", 2)),
    ]
}

#[test]
fn a_release_opens_its_series_or_its_own_page() {
    let mut visit = Visit::open(&releases());
    let series = Request::Episode {
        series_id: "show".to_owned(),
        season: 2,
        episode_id: "e1".to_owned(),
    };
    assert_eq!(visit.open_card(0), Some(series));
    let title = |id: &str, kind: &str| Request::Title {
        content_id: id.to_owned(),
        kind: kind.to_owned(),
        library: None,
    };
    // Those with a time come first, then the others by their titles.
    assert_eq!(visit.screen.cards(), ["e1", "lost", "m1", "m2"]);
    assert_eq!(visit.open_card(1), Some(title("lost", "episode")));
    assert_eq!(visit.open_card(2), Some(title("m1", "movie")));
    // A press that was for a card that has gone.
    visit.asked.clear();
    visit.drawn(calendar_content::Event::Open(2, "gone".to_owned()));
    assert_eq!(visit.asked, []);
}

#[test]
fn the_cards_of_the_day_before_open_nothing_while_another_waits() {
    let mut visit = Visit::open(&releases());
    visit.turn(1);
    assert_eq!(visit.open_card(0), None);
}

/// Opens the third card, and comes back to these releases.
fn back_from_a_title(after: &[(&'static str, Value)]) -> Visit {
    let mut visit = Visit::open(&releases());
    visit.open_card(2);
    visit.leave();
    visit.library().releases = after.to_vec();
    visit.is_slow = true;
    visit.enter_as(at_home("2026-12-26"));
    visit.told(Told::RestoreFocus);
    assert_eq!((visit.state(), visit.screen.at), ("loading", At::Strip));
    visit.answer();
    visit
}

#[test]
fn back_from_a_title_focus_is_on_its_card() {
    let visit = back_from_a_title(&releases());
    assert_eq!((visit.screen.at, visit.screen.card), (At::Grid, 2));
    assert_eq!(visit.last_said(), "m1, Movie");
    // It moved.
    let mut moved = releases();
    moved.push(("2026-12-26", movie("a")));
    let visit = back_from_a_title(&moved);
    let cards = visit.screen.cards();
    assert_eq!((cards[visit.screen.card], visit.screen.card), ("m1", 3));
    // It went: the one in its place, or the last one.
    let mut fewer = releases();
    fewer.remove(1);
    assert_eq!(back_from_a_title(&fewer).last_said(), "m2, Movie");
    assert_eq!(back_from_a_title(&fewer[..2]).last_said(), "m2, Movie");
    // Nothing is left: the strip.
    let visit = back_from_a_title(&[]);
    assert_eq!((visit.state(), visit.screen.at), ("empty", At::Strip));
}

#[test]
fn another_day_forgets_the_card_to_return_to() {
    let mut visit = back_from_a_title(&releases());
    visit.open_card(2);
    visit.turn(1);
    visit.told(Told::RestoreFocus);
    assert_eq!(visit.screen.at, At::Strip);
}

#[test]
fn the_host_gives_focus_back_after_something_lay_over_the_page() {
    let mut visit = Visit::open(&releases());
    visit.go_to(At::Grid, 1);
    visit.told(Told::RestoreFocus);
    assert_eq!(visit.screen.at, At::Strip);
    // A title's page that did not open: back on the card, which is on screen.
    visit.open_card(1);
    visit.told(Told::RestoreFocus);
    assert_eq!((visit.screen.at, visit.screen.card), (At::Grid, 1));
}

#[test]
fn the_page_asks_for_the_keyboard_only_when_it_has_not_got_it() {
    let mut visit = Visit::open(&releases());
    let takes = |visit: &Visit| {
        let asked = visit.asked.iter();
        asked
            .filter(|request| **request == Request::TakeFocus)
            .count()
    };
    assert_eq!(takes(&visit), 0);
    visit.step(PageEvent::HostFocus(false));
    visit.told(Told::Entered);
    assert_eq!((takes(&visit), visit.screen.at), (1, At::Strip));
}

#[test]
fn every_focus_is_said() {
    let mut visit = Visit::open(&releases());
    visit.said.clear();
    visit.go_to(At::Month, 0);
    visit.go_to(At::Filter, 0);
    visit.go_to(At::Strip, 0);
    visit.go_to(At::Grid, 0);
    visit.go_to(At::Grid, 2);
    let said = |index, name: &str| (index, name.to_owned());
    let expected = [
        said(None, "Dec 2026"),
        said(None, "Following"),
        said(None, "Saturday, December 26"),
        said(Some(0), "e1, S02E05 · 9:00 PM"),
        said(Some(2), "m1, Movie"),
    ];
    assert_eq!(visit.said, expected);
}

#[test]
fn a_card_that_keeps_focus_has_its_title_read_ahead() {
    let mut visit = Visit::open(&releases());
    assert!(visit.waits.is_empty(), "the strip has no title");
    let ahead = |id: &str| Request::Preload {
        content_id: id.to_owned(),
        library: None,
    };
    visit.go_to(At::Grid, 0);
    assert_eq!(visit.rested(), Some(ahead("show")));
    visit.go_to(At::Grid, 2);
    assert_eq!(visit.rested(), Some(ahead("m1")));
    // Not without the keyboard; it starts again when that is back.
    visit.go_to(At::Grid, 1);
    visit.step(PageEvent::HostFocus(false));
    assert_eq!(visit.rested(), None);
    visit.step(PageEvent::HostFocus(true));
    assert_eq!(visit.rested(), Some(ahead("lost")));
    // Focus that went on reads nothing.
    visit.go_to(At::Grid, 1);
    visit.go_to(At::Strip, 0);
    assert_eq!(visit.rested(), None);
}

fn played(visit: &Visit) -> Option<(&str, bool)> {
    let card = visit.page.menu_card()?;
    Some((&card.content_id, card.played))
}

#[test]
fn the_card_menu_has_the_flags_that_were_set_on_this_day() {
    let mut watched = releases();
    watched[1].1["watched"] = json!(true);
    let mut visit = Visit::open(&watched);
    assert_eq!(played(&visit), None);
    visit.go_to(At::Grid, 2);
    let card = visit.page.menu_card().unwrap();
    assert_eq!(
        (&*card.kind, &*card.title, card.in_watchlist),
        ("movie", "m1", false)
    );
    assert_eq!(played(&visit), Some(("m1", true)));
    let set = |played, in_watchlist| {
        Told::Flags(Flags {
            content_id: "m1".to_owned(),
            in_watchlist,
            favorite: false,
            played,
            clear_progress: false,
        })
    };
    let before = visit.screen.day.clone();
    visit.told(set(false, false));
    assert_eq!(played(&visit), Some(("m1", false)));
    visit.told(set(false, true));
    assert!(visit.page.menu_card().unwrap().in_watchlist);
    // The server refused the last one only.
    let content_id = "m1".to_owned();
    visit.told(Told::Restore(Restore { content_id }));
    assert!(!visit.page.menu_card().unwrap().in_watchlist);
    assert_eq!(played(&visit), Some(("m1", false)));
    assert_eq!(visit.screen.day, before, "the cards show no flags");
    // Another day forgets them: its month has them once it is read again.
    visit.go_to(At::Strip, 0);
    for days in [1, -1] {
        visit.turn(days);
        visit.dwelt();
    }
    visit.go_to(At::Grid, 2);
    assert_eq!(played(&visit), Some(("m1", true)));
}

#[test]
fn nothing_under_the_picker_has_a_menu_or_is_said() {
    let mut visit = Visit::open(&releases());
    visit.go_to(At::Grid, 0);
    visit.drawn(calendar_content::Event::Chosen(At::Month, [0.0; 4]));
    assert_eq!(played(&visit), None);
    let said = visit.said.len();
    visit.tell_focus();
    assert_eq!(visit.said.len(), said);
    visit.pick(PickerInput::Back);
    assert_eq!(
        (visit.screen.at, visit.last_said()),
        (At::Month, "Dec 2026")
    );
}
