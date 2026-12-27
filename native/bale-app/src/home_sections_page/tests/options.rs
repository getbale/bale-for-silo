//! The options of a row and of the page.

use super::*;

const PANEL: &str = "Select to choose · Back to close";

#[test]
fn a_rows_options_are_what_can_be_done_with_it() {
    let mut visit = Visit::open(Library::new());
    let all = ["Hide row", "Move to top", "Move to bottom"];
    for (row, options) in [
        ("Movies", &["Hide row", "Move to bottom"][..]),
        ("Series", &all),
        ("Mine", &["Hide row", "Move to top", "Delete row"]),
        ("Moods", &["Show row", "Move to top"]),
    ] {
        visit.on_row(row, Action::Right);
        assert_eq!(visit.offered(), options, "{row}");
        visit.told(Told::MenuBack);
    }
}

#[test]
fn the_options_open_beside_the_row_and_left_closes_them() {
    let mut visit = Visit::open(Library::new());
    visit.on_row("Mine", Action::Right);
    let menu = visit.menu().unwrap();
    assert_eq!(menu.beside_rows, Some(300.0));
    assert!(menu.title.is_none() && menu.closes_on_left && menu.focus == 0);
    let destructive = menu.rows.iter().map(|row| row.destructive);
    assert_eq!(destructive.collect::<Vec<_>>(), [false, false, true]);
    assert_eq!(visit.screen.content.mode, Drawn::Panel);
    assert_eq!(visit.hint(), PANEL);
    visit.told(Told::MenuLeft);
    assert_eq!(visit.menu(), None);
    assert_eq!(visit.screen.focus_name(), "Mine, Yours");
    assert_eq!(
        (visit.screen.content.mode, visit.hint()),
        (Drawn::Rest, REST)
    );
}

#[test]
fn a_row_is_hidden_and_shown_with_focus_on_it() {
    let mut visit = Visit::open(Library::new());
    visit.on_row("Series", Action::Right);
    visit.choose("Hide row");
    let rows = ["Movies", "Anime", "Mine", "Moods", "Series"];
    assert_eq!(visit.screen.rows(), rows);
    assert_eq!(visit.screen.content.heading, "HIDDEN (2)");
    assert_eq!(visit.screen.focus_name(), "Series, Server, Hidden");
    assert_eq!(visit.menu(), None);
    visit.key(Action::Select);
    visit.choose("Show row");
    let rows = ["Movies", "Series", "Anime", "Mine", "Moods"];
    assert_eq!(visit.screen.rows(), rows);
    assert_eq!(visit.screen.focus_name(), "Series, Server");
}

#[test]
fn a_row_goes_to_either_end() {
    let mut visit = Visit::open(Library::new());
    visit.on_row("Series", Action::Right);
    visit.choose("Move to bottom");
    let rows = ["Movies", "Anime", "Mine", "Series", "Moods"];
    assert_eq!(visit.screen.rows(), rows);
    assert_eq!(visit.screen.focus_name(), "Series, Server");
    visit.on_row("Moods", Action::Right);
    visit.choose("Move to top");
    let rows = ["Moods", "Movies", "Anime", "Mine", "Series"];
    assert_eq!(visit.screen.rows(), rows);
    assert_eq!(visit.screen.content.heading, "");
    assert_eq!(visit.screen.focus_name(), "Moods, Server");
}

#[test]
fn a_deleted_row_leaves_focus_on_the_first() {
    let mut visit = Visit::open(Library::new());
    visit.on_row("Mine", Action::Right);
    visit.choose("Delete row");
    assert_eq!(visit.screen.rows(), ["Movies", "Series", "Anime", "Moods"]);
    assert_eq!(visit.screen.focus_name(), "Movies, Server");
    let mut visit = Visit::open(Library::of(vec![own(row("mine", 0))]));
    visit.key(Action::Right);
    assert_eq!(visit.offered(), ["Hide row", "Delete row"]);
    visit.choose("Delete row");
    assert!(
        visit
            .message()
            .unwrap()
            .starts_with("No rows on this page yet.")
    );
    assert_eq!(visit.screen.focus_name(), "Add row");
}

#[test]
fn the_pages_options_hang_from_the_first_card() {
    let mut visit = Visit::open(Library::new());
    visit.press("Options");
    let menu = visit.menu().unwrap();
    assert_eq!(menu.beside_rows, Some(162.5));
    let reset = MenuRow {
        title: "Reset to server default".to_owned(),
        destructive: true,
        ..MenuRow::default()
    };
    assert_eq!(menu.rows, [reset]);
    visit.told(Told::MenuLeft);
    assert_eq!(visit.screen.focus_name(), "Options");
}

#[test]
fn a_menu_that_cant_be_shown_leaves_the_page_as_it_was() {
    let mut visit = Visit::open(Library::new());
    visit.on_row("Anime", Action::Right);
    visit.told(Told::MenuFailed);
    assert_eq!(
        (visit.screen.content.mode, visit.hint()),
        (Drawn::Rest, REST)
    );
    assert_eq!(visit.screen.focus_name(), "Anime, Server");
    visit.asked.clear();
    visit.key(Action::Right);
    assert!(visit.menu().is_some());
}
