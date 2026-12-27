//! Back in every state (behavior-spec BK-1 to BK-6).

use super::*;

#[test]
fn an_open_menu_takes_back_before_the_page() {
    let mut shell = with_menu("Movies");
    assert!(shell.page.takes_back());
    shell.press_back();
    assert_eq!(shell.focus(), "tab2 menu=none");
    assert!(!shell.page.takes_back());
    let mut shell = with_profile_menu();
    shell.press_back();
    assert_eq!(shell.focus(), "avatar menu=none");
}

#[test]
fn from_a_landing_back_goes_home_and_from_home_out_of_bale() {
    let mut shell = on_tab("Movies");
    shell.press(Press::Select);
    shell.step(page::Event::HostFocus(false));
    assert!(shell.back(true));
    assert_eq!(shell.root_shown(), Root::Home);
    assert_eq!(shell.focus(), "tab1 menu=none");
    shell.step(page::Event::HostFocus(false));
    assert!(!shell.back(true));
}

#[test]
fn from_another_page_back_goes_to_its_tab_first() {
    let mut shell = on_tab("Calendar");
    shell.press(Press::Select);
    shell.step(page::Event::HostFocus(false));
    assert!(shell.back(true));
    assert_eq!(shell.focus(), "tab5 menu=none");
    assert_eq!(shell.root_shown(), Root::Calendar);
    assert!(shell.back(false));
    assert_eq!(shell.root_shown(), Root::Home);
    assert_eq!(shell.focus(), "tab1 menu=none");
    assert!(!shell.back(false));
}

#[test]
fn back_to_a_tab_does_not_open_its_menu() {
    let mut shell = Visit::open(one_series_library());
    shell.focus_tab("Series");
    shell.dwell();
    shell.press(Press::Down);
    shell.press(Press::Down);
    shell.press(Press::Select);
    shell.step(page::Event::HostFocus(false));
    shell.waits.clear();
    assert!(shell.back(true));
    assert_eq!(shell.focus(), "tab3 menu=none");
    assert!(shell.waits.is_empty());
}

#[test]
fn search_and_requests_go_home_at_once() {
    let mut shell = on_tab("Search");
    shell.press(Press::Select);
    shell.step(page::Event::HostFocus(false));
    assert!(shell.back(true));
    assert_eq!(shell.root_shown(), Root::Home);
    let mut shell = Visit::open(Server::default());
    choose_in_profile(&mut shell, "Requests");
    shell.step(page::Event::HostFocus(false));
    // Home's tab is the current one, and Requests is on screen all the same.
    assert_eq!(shell.screen.current(), Some("Home"));
    assert!(shell.back(true));
    assert_eq!(shell.root_shown(), Root::Home);
    assert_eq!(shell.focus(), "tab1 menu=none");
}

#[test]
fn without_a_bar_back_goes_home_and_out() {
    let mut shell = on_tab("Calendar");
    shell.press(Press::Select);
    shell.drawn(Drawn::BarFailed);
    shell.step(page::Event::HostFocus(false));
    assert!(shell.back(true));
    assert_eq!(shell.root_shown(), Root::Home);
    assert_eq!(shell.asked.last(), Some(&enters(Entry::Down)));
    assert!(!shell.back(true));
}

#[test]
fn who_stays_in_bale_is_where_back_was_pressed() {
    let mut shell = on_tab("Movies");
    shell.press(Press::Left);
    assert!(!shell.back(false));
    shell.step(page::Event::HostFocus(false));
    shell.told(Told::Stays);
    assert_eq!(shell.focus(), "tab1 menu=none");
    let mut shell = on_avatar();
    assert!(!shell.back(false));
    shell.step(page::Event::HostFocus(false));
    shell.waits.clear();
    shell.told(Told::Stays);
    assert_eq!(shell.focus(), "avatar menu=none");
    // Its menu doesn't open by itself.
    assert!(shell.waits.is_empty());
}
