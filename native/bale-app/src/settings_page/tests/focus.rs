//! Where focus is after a row went, after a panel, a question or another page, and what of it is told.

use super::*;

/// The viewer opens a page from this row and comes back.
fn leave_from(visit: &mut Visit, category: &str, row: &str) {
    visit.select(category, row);
    visit.leave();
    visit.said.clear();
    enter(visit, xbox());
}

#[test]
fn a_return_goes_to_the_row_that_opened_the_other_page() {
    let mut visit = open(Library::new());
    leave_from(&mut visit, "Appearance", "Home sections");
    assert_eq!(visit.on(), "Home sections");
    assert_eq!(visit.said.len(), 1);
    assert_eq!(visit.screen.place(), (4, Some(1)));
    leave_from(&mut visit, "Account", "Accounts");
    assert_eq!(visit.on(), "Accounts");
}

#[test]
fn what_a_new_drawn_page_says_first_does_not_count_for_a_return() {
    let mut visit = open(Library::new());
    leave_from(&mut visit, "Appearance", "Home sections");
    visit.leave();
    let mut attach = attach();
    attach.on_this_xbox = Some(xbox());
    let attach = Box::new(attach);
    visit.screen = test_visit::Screen::new();
    visit.page.step(Event::Open { attach, scale: 2.0 });
    visit.said.clear();
    let first = settings_content::Event::CategoryFocus {
        index: 0,
        name: "Account".to_owned(),
    };
    visit.drawn(first);
    assert!(visit.said.is_empty());
    let row = settings_content::Event::RowFocus {
        category: 4,
        row: 1,
        name: "Home sections".to_owned(),
    };
    visit.drawn(row);
    assert_eq!(visit.on(), "Home sections");
    assert!(visit.page.describe().contains("focus=Home sections"));
}

/// The host shows the page again only to its viewer. The session forgets the settings all the same when the viewer goes to
/// choose another profile.
#[test]
fn a_return_from_a_cancelled_switch_of_profiles_reads_the_settings_again() {
    let mut visit = open(Library::new().with(DEVICE, "audio_language", "de"));
    visit.select("Account", "Profile");
    visit.leave();
    visit.page.settings.forget();
    enter(&mut visit, xbox());
    assert_eq!(visit.on(), "Profile, Test");
    assert_eq!(visit.screen.row("Audio", "Audio language").value, "German");
}

#[test]
fn a_new_visit_starts_on_the_first_category() {
    let mut visit = open(Library::new());
    visit.go_to("Appearance", "Home sections");
    let visit = open(Library::new());
    assert_eq!(visit.on(), "Account");
    assert_eq!(visit.screen.place(), (0, None));
}

#[test]
fn back_goes_from_the_rows_to_the_categories_and_out() {
    let mut visit = open(Library::new());
    visit.go_to("Audio", "Audio language");
    assert_eq!(visit.key(Action::Back), ui::settings::Move::Moved);
    assert_eq!(visit.on(), "Audio");
    assert_eq!(visit.key(Action::Back), ui::settings::Move::Back);
}

#[test]
fn a_closed_panel_leaves_focus_on_its_row() {
    let mut visit = open(Library::new());
    visit.select("Playback", "Skip intros");
    assert_eq!(visit.on(), "Use profile setting");
    visit.key(Action::Down);
    assert_eq!(visit.on(), "Never");
    visit.key(Action::Back);
    assert_eq!(visit.on(), "Skip intros, Profile setting · Ask to skip");
    assert!(changes(&visit).is_empty());
    assert_eq!(visit.screen.moves, 0);
}

/// The opacity is a setting that only the read shows not to be there.
fn on_opacity() -> Visit {
    let mut library = Library::new();
    library.revision = 13;
    let mut visit = page_of(library);
    visit.is_slow = true;
    enter(&mut visit, xbox());
    visit.answer();
    visit.go_to("Subtitles", "Opacity");
    visit
}

#[test]
fn focus_on_a_row_that_goes_comes_to_the_first_of_its_category() {
    let mut visit = on_opacity();
    visit.answer();
    assert_eq!(visit.on(), "When to show subtitles, Auto");
    assert_eq!(visit.asked.last(), Some(&Request::FocusPage));
}

#[test]
fn a_choice_for_a_row_that_went_leaves_focus_on_its_category() {
    let mut visit = on_opacity();
    visit.key(Action::Select);
    visit.answer();
    visit.choose_option("50%");
    assert_eq!(visit.on(), "Subtitles");
}

#[test]
fn focus_stays_on_its_row_when_one_above_it_goes() {
    let mut library = Library::new();
    library.revision = 13;
    let mut visit = page_of(library);
    visit.is_slow = true;
    enter(&mut visit, xbox());
    visit.answer();
    visit.go_to("Subtitles", "Position");
    visit.said.clear();
    visit.answer();
    assert_eq!(visit.on(), "Position, Bottom");
    assert_eq!(visit.screen.moves, 1);
    assert!(!visit.asked.contains(&Request::FocusPage));
}
