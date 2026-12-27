//! Saving on the way out, and the reset.

use super::*;

const NOT_SAVED: &str = "Couldn’t save your Home rows. Check the connection and try again.";
const NOT_RESET: &str = "Couldn’t reset your Home rows. Check the connection and try again.";

fn hide(visit: &mut Visit, row: &str) {
    visit.on_row(row, Action::Right);
    visit.choose("Hide row");
}

#[test]
fn an_unchanged_layout_isnt_saved() {
    for leave in [
        |visit: &mut Visit| visit.press("Done"),
        |visit: &mut Visit| {
            visit.key(Action::Back);
        },
    ] {
        let mut visit = Visit::open(Library::new());
        hide(&mut visit, "Series");
        visit.on_row("Series", Action::Select);
        visit.choose("Show row");
        leave(&mut visit);
        assert!(visit.has_left() && visit.saves().is_empty());
    }
}

#[test]
fn back_leaves_while_the_rows_are_still_read() {
    let mut visit = Visit::of(HomeSectionsPage::default(), Library::new());
    visit.is_slow = true;
    visit.enter();
    visit.key(Action::Back);
    assert!(visit.has_left());
}

#[test]
fn a_change_is_saved_once_and_then_the_page_leaves() {
    let mut visit = Visit::open(Library::new());
    hide(&mut visit, "Series");
    visit.is_slow = true;
    visit.press("Done");
    assert_eq!(
        (visit.screen.content.mode, visit.hint()),
        (Drawn::Busy, "Saving…")
    );
    visit.keys(&[Action::Back, Action::Select, Action::Back]);
    assert_eq!(visit.waiting.len(), 1);
    assert!(!visit.has_left());
    visit.answer();
    assert!(visit.has_left());
    let [save] = &visit.saves()[..] else {
        panic!("saved more than once");
    };
    let [moods, series, mine] = &save["overrides"].as_array().unwrap()[..] else {
        panic!("{save}");
    };
    assert_eq!(
        (&moods["id"], &moods["hidden"]),
        (&json!("of-moods"), &json!(true))
    );
    // Hiding a row leaves the order to the server.
    assert_eq!(
        (&mine["id"], &mine["position"]),
        (&json!("mine"), &json!(4))
    );
    assert_eq!(series["section_id"], "series");
    assert_eq!(
        (&series["hidden"], series.get("position")),
        (&json!(true), None)
    );
    assert_eq!(series["id"].as_str().unwrap().len(), 36);
}

#[test]
fn a_save_that_fails_keeps_the_page_and_its_changes() {
    let mut visit = Visit::open(Library::new());
    hide(&mut visit, "Series");
    visit.library().refuses.push("/api/v2/profile/sections");
    visit.press("Done");
    assert!(!visit.has_left());
    assert_eq!(
        (visit.hint(), visit.screen.content.hint_error),
        (NOT_SAVED, true)
    );
    assert_eq!(visit.screen.focus_name(), "Series, Server, Hidden");
    assert_eq!(visit.screen.content.heading, "HIDDEN (2)");
    // Another line takes its place only for a while.
    visit.key(Action::Right);
    assert!(!visit.screen.content.hint_error);
    visit.told(Told::MenuBack);
    assert_eq!(
        (visit.hint(), visit.screen.content.hint_error),
        (NOT_SAVED, true)
    );
    visit.library().refuses.clear();
    visit.key(Action::Back);
    assert!(visit.has_left());
    assert_eq!(visit.saves().len(), 2);
}

/// The save goes on without the page.
#[test]
fn a_save_of_an_earlier_visit_says_nothing_in_this_one() {
    let mut visit = Visit::open(Library::new());
    hide(&mut visit, "Series");
    visit.is_slow = true;
    visit.press("Done");
    visit.leave();
    assert_eq!(visit.waiting.len(), 1);
    visit.enter();
    visit.fail(ApiError::Unreadable);
    assert_eq!(visit.screen.content.mode, Drawn::Loading);
    assert!(!visit.has_left());
}

fn ask_to_reset(visit: &mut Visit) {
    visit.press("Options");
    visit.choose("Reset to server default");
}

#[test]
fn the_reset_asks_first() {
    let mut visit = Visit::open(Library::new());
    ask_to_reset(&mut visit);
    let question = Request::Question {
        title: "Reset to Server Default?".to_owned(),
        text: "This restores the server’s default rows and order for your profile.".to_owned(),
        scrolls: false,
        confirm: "Reset Layout",
        alternative: None,
        other: "Cancel",
        first: Button::Other,
    };
    assert_eq!(visit.asked.last(), Some(&question));
    assert_eq!(
        (visit.screen.content.mode, visit.hint()),
        (Drawn::Panel, REST)
    );
    visit.answer_question(Told::Dismissed);
    assert_eq!(visit.screen.focus_name(), "Options");
    assert_eq!(
        (visit.screen.content.mode, visit.resets()),
        (Drawn::Rest, 0)
    );
}

#[test]
fn after_a_reset_the_servers_rows_are_read() {
    let mut visit = Visit::open(Library::new());
    hide(&mut visit, "Series");
    ask_to_reset(&mut visit);
    visit.is_slow = true;
    visit.answer_question(Told::Confirmed);
    assert_eq!(visit.hint(), "Resetting…");
    assert_eq!(visit.screen.rows().len(), 5);
    visit.library().rows = vec![row("anime", 0), row("movies", 1)];
    visit.answer();
    assert_eq!(visit.resets(), 1);
    assert!(visit.screen.rows().is_empty());
    assert_eq!(visit.message(), Some("Loading Home rows…"));
    assert_eq!(visit.hint(), "Resetting…");
    visit.answer();
    visit.answer();
    assert_eq!(visit.screen.rows(), ["Anime", "Movies"]);
    assert_eq!(
        (visit.screen.focus_name(), visit.hint()),
        ("Anime, Server", REST)
    );
    visit.key(Action::Back);
    assert!(visit.has_left() && visit.saves().is_empty());
}

#[test]
fn a_reset_that_fails_keeps_the_rows() {
    let mut visit = Visit::open(Library::new());
    hide(&mut visit, "Series");
    ask_to_reset(&mut visit);
    visit.is_slow = true;
    visit.answer_question(Told::Confirmed);
    visit.fail(ApiError::Unreadable);
    assert_eq!(
        (visit.hint(), visit.screen.content.hint_error),
        (NOT_RESET, true)
    );
    assert_eq!(visit.screen.focus_name(), "Options");
    assert_eq!(visit.screen.content.heading, "HIDDEN (2)");
}
