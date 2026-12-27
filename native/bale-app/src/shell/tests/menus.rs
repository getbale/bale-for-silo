//! The menus: when they open, where focus enters and leaves them, and what their rows are.

use super::*;

const DWELL_TIMER: u8 = super::super::DWELL;
const FOLLOW_TIMER: u8 = super::super::FOLLOW;

#[test]
fn a_menu_opens_once_focus_has_rested_on_its_tab() {
    let mut shell = on_tab("Movies");
    assert_eq!(shell.focus(), "tab2 menu=none");
    assert_eq!(shell.last_wait, Duration::from_millis(120));
    shell.dwell();
    assert_eq!(shell.focus(), "tab2 menu=library");
    assert!(shell.screen.menu.is_some());
}

#[test]
fn a_dwell_that_focus_did_not_wait_for_opens_nothing() {
    let mut shell = on_tab("Movies");
    let old = shell.waits.clone();
    shell.press(Press::Left);
    for (timer, ticket) in old {
        shell.step(page::Event::TimeUp { timer, ticket });
    }
    assert_eq!(shell.focus(), "tab1 menu=none");
}

#[test]
fn another_menu_opens_at_once_while_one_is_open() {
    let mut shell = with_menu("Movies");
    shell.press(Press::Right);
    assert_eq!(shell.focus(), "tab3 menu=library");
    assert_eq!(shell.screen.menu.as_ref().unwrap().tab, 3);
    shell.press(Press::Right);
    assert_eq!(shell.focus(), "tab4 menu=for-you");
    // A tab without a menu closes it.
    shell.press(Press::Right);
    assert_eq!(shell.focus(), "tab5 menu=none");
    assert!(shell.screen.menu.is_none());
}

#[test]
fn a_menu_that_was_closed_onto_its_tab_does_not_open_again() {
    let mut shell = with_menu("Movies");
    shell.press(Press::Down);
    shell.waits.clear();
    assert!(shell.press_beside(Press::Back));
    assert_eq!(shell.focus(), "tab2 menu=none");
    assert!(shell.waits.is_empty());
    // Elsewhere and back again it does.
    shell.press(Press::Left);
    shell.press(Press::Right);
    shell.dwell();
    assert_eq!(shell.focus(), "tab2 menu=library");
}

#[test]
fn focus_enters_on_the_library_that_the_tab_shows() {
    let mut shell = with_menu("Movies");
    shell.press(Press::Down);
    assert_eq!(shell.focus(), "row column0 row0 \"Films\" menu=library");
    shell.press(Press::Down);
    shell.press(Press::Select);
    assert_eq!(shell.root_shown(), recommended("kids", "Kids", "movie"));
    shell.go_up();
    shell.dwell();
    shell.press(Press::Down);
    assert_eq!(shell.focus(), "row column0 row1 \"Kids\" menu=library");
}

#[test]
fn one_library_has_only_its_sections() {
    let mut shell = with_menu("Series");
    shell.press(Press::Down);
    assert_eq!(
        shell.focus(),
        "row column0 row0 \"Recommended\" menu=library"
    );
    shell.press(Press::Right);
    assert_eq!(
        shell.focus(),
        "row column0 row0 \"Recommended\" menu=library"
    );
}

#[test]
fn the_sections_follow_the_library_with_focus_after_a_while() {
    let mut shell = with_menu("Movies");
    shell.press(Press::Down);
    assert_eq!(shell.screen.anchor(), (0, "FILMS"));
    shell.press(Press::Down);
    assert_eq!(shell.last_wait, Duration::from_millis(150));
    assert_eq!(shell.screen.anchor(), (0, "FILMS"));
    shell.time_up_of(FOLLOW_TIMER);
    assert_eq!(shell.screen.anchor(), (1, "KIDS"));
}

#[test]
fn right_does_not_wait_for_the_sections() {
    let mut shell = with_menu("Movies");
    shell.press(Press::Down);
    shell.press(Press::Down);
    shell.press(Press::Right);
    assert_eq!(shell.screen.anchor(), (1, "KIDS"));
    assert_eq!(
        shell.focus(),
        "row column1 row0 \"Recommended\" menu=library"
    );
    shell.press(Press::Left);
    assert_eq!(shell.focus(), "row column0 row1 \"Kids\" menu=library");
}

#[test]
fn collections_are_there_before_the_answer_and_with_it_only_where_there_are_some() {
    let mut shell = Visit::new(Server::default());
    shell.is_slow = true;
    shell.enter();
    shell.answer_all_but("shell.collections");
    shell.focus_tab("Movies");
    shell.dwell();
    assert_eq!(shell.screen.sections(), 3);
    while !shell.waiting.is_empty() {
        shell.answer();
    }
    // "Films" has some, "Kids" has none.
    assert_eq!(shell.screen.sections(), 3);
    shell.press(Press::Down);
    shell.press(Press::Down);
    shell.time_up_of(FOLLOW_TIMER);
    assert_eq!(shell.screen.sections(), 2);
}

#[test]
fn a_library_that_cannot_be_asked_has_no_collections_and_the_others_are_asked() {
    let mut shell = Visit::new(Server {
        fails: Some("/library/films/"),
        kids_have_collections: true,
        ..Server::default()
    });
    shell.enter();
    shell.focus_tab("Movies");
    shell.dwell();
    assert_eq!(shell.screen.sections(), 2);
    shell.press(Press::Down);
    shell.press(Press::Down);
    shell.time_up_of(FOLLOW_TIMER);
    assert_eq!(shell.screen.sections(), 3);
}

#[test]
fn up_from_the_first_row_leaves_the_menu_open_and_down_past_the_last_goes_to_the_page() {
    let mut shell = with_menu("For You");
    shell.press(Press::Down);
    assert_eq!(shell.focus(), "row column0 row0 \"Watchlist\" menu=for-you");
    shell.press(Press::Up);
    assert_eq!(shell.focus(), "tab4 menu=for-you");
    for _ in 0..4 {
        shell.press(Press::Down);
    }
    assert_eq!(shell.focus(), "page menu=none");
    assert_eq!(shell.asked.last(), Some(&enters(Entry::Down)));
}

#[test]
fn the_menu_key_closes_a_tabs_menu_and_not_the_profile_menu() {
    let mut shell = with_menu("For You");
    shell.press(Press::Down);
    shell.press_menu();
    assert_eq!(shell.focus(), "tab4 menu=none");
    let mut shell = with_profile_menu();
    shell.press_menu();
    assert_eq!(shell.focus(), "row column0 row0 \"History\" menu=profile");
}

#[test]
fn a_menu_closes_when_focus_leaves_the_bar() {
    let mut shell = with_menu("Movies");
    shell.press(Press::Down);
    shell.step(page::Event::HostFocus(false));
    assert_eq!(shell.focus(), "page menu=none");
    assert!(shell.screen.menu.is_none());
}

#[test]
fn a_menu_that_cannot_be_drawn_closes_onto_its_tab() {
    let mut shell = with_menu("Movies");
    shell.press(Press::Down);
    shell.drawn(Drawn::MenuFailed);
    assert_eq!(shell.focus(), "tab2 menu=none");
}

#[test]
fn the_avatars_menu_opens_after_a_rest_without_focus_and_with_select_at_once() {
    let mut shell = on_avatar();
    shell.dwell();
    assert_eq!(shell.focus(), "avatar menu=profile");
    assert!(shell.press_beside(Press::Back));
    assert_eq!(shell.focus(), "avatar menu=none");
    shell.press(Press::Select);
    assert_eq!(shell.focus(), "row column0 row0 \"History\" menu=profile");
    // It holds focus: sideways and past its ends nothing happens.
    for key in [Press::Left, Press::Right, Press::Up] {
        shell.press(key);
    }
    assert_eq!(shell.focus(), "row column0 row0 \"History\" menu=profile");
    for _ in 0..9 {
        shell.press(Press::Down);
    }
    assert_eq!(shell.focus(), "row column0 row5 \"Sign out\" menu=profile");
}

#[test]
fn the_profile_menu_asks_about_requests_again_and_its_rows_change_while_it_is_open() {
    let mut shell = on_avatar();
    shell.library().takes_requests = false;
    shell.press(Press::Select);
    let rows = |shell: &Visit| -> Vec<_> {
        let profile = shell.screen.profile.as_ref().unwrap();
        profile.rows.iter().map(|row| row.label()).collect()
    };
    let fixed = [
        "History",
        "Settings",
        "Switch profile",
        "Change account",
        "Sign out",
    ];
    assert_eq!(rows(&shell), fixed);
    for _ in 0..4 {
        shell.press(Press::Down);
    }
    assert_eq!(shell.focus(), "row column0 row4 \"Sign out\" menu=profile");
    shell.library().takes_requests = true;
    shell.told(Told::Foreground);
    assert_eq!(rows(&shell).len(), 6);
    // Focus stays on its place in the list, as the rows move under it.
    assert_eq!(
        shell.focus(),
        "row column0 row4 \"Change account\" menu=profile"
    );
}

#[test]
fn the_dwell_and_the_sections_have_timers_of_their_own() {
    assert_ne!(DWELL_TIMER, FOLLOW_TIMER);
}

#[test]
fn a_menu_hangs_centred_under_its_tab_within_the_safe_area() {
    let for_you = cascade::Menu::ForYou {
        header: String::new(),
        rows: Vec::new(),
    };
    let place = |menu, center| {
        let place = MenuPlace::of(menu, center, 960.0);
        (place.left, place.center_x)
    };
    assert_eq!(place(&for_you, 480.0), (365.0, 115.0));
    assert_eq!(place(&for_you, 100.0), (48.0, 52.0));
    assert_eq!(place(&for_you, 900.0), (682.0, 218.0));
    let library = |libraries| cascade::Menu::Library {
        header: String::new(),
        libraries,
        anchor: 0,
        current: 0,
        section_header: String::new(),
        sections: Vec::new(),
    };
    // Room for both columns, also when there is only one.
    let one = library(Vec::new());
    assert_eq!(place(&one, 900.0), (523.0, 218.0));
    let two = library(vec![cascade::Library::default(); 2]);
    assert_eq!(place(&two, 900.0), (523.0, 230.0));
}
