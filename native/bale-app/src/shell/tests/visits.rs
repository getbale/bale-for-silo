//! Focus between the bar and the page, the shell covered and back, a bar that can't be drawn, and what is read out.

use super::*;

#[test]
fn the_tabs_and_home_come_with_the_libraries() {
    let shell = Visit::open(Server::default());
    let titles = ["Search", "Home", "Movies", "Series", "For You", "Calendar"];
    assert_eq!(shell.screen.titles(), titles);
    assert_eq!(shell.root_shown(), Root::Home);
    let bar = shell.screen.bar.as_ref().unwrap();
    assert_eq!(bar.initial, "S");
    assert!(!bar.is_active && !bar.avatar_has_focus);
    assert!(
        bar.tabs
            .iter()
            .all(|tab| !tab.is_expanded && !tab.has_focus)
    );
}

#[test]
fn a_tab_with_focus_or_an_open_menu_shows_its_title() {
    let mut shell = with_menu("Movies");
    let state = |shell: &Visit, place: usize| {
        let tab = shell.screen.bar.as_ref().unwrap().tabs[place];
        (tab.is_expanded, tab.has_focus)
    };
    assert!(shell.screen.bar.as_ref().unwrap().is_active);
    assert_eq!(state(&shell, 2), (true, true));
    shell.press(Press::Down);
    assert_eq!(state(&shell, 2), (true, false));
    shell.step(page::Event::HostFocus(false));
    assert_eq!(state(&shell, 2), (false, false));
    assert!(!shell.screen.bar.as_ref().unwrap().is_active);
}

#[test]
fn up_from_the_page_leads_to_the_current_tab() {
    let mut shell = on_tab("Movies");
    shell.press(Press::Select);
    let asked = shell.asked.len();
    shell.go_up();
    assert_eq!(shell.focus(), "tab2 menu=none");
    assert!(shell.asked[asked..].contains(&Request::FocusPage));
    shell.press(Press::Down);
    assert_eq!(shell.asked.last(), Some(&enters(Entry::Down)));
}

#[test]
fn focus_that_the_system_moved_here_goes_to_the_current_tab() {
    let mut shell = Visit::open(Server::default());
    shell.step(page::Event::HostFocus(false));
    shell.step(page::Event::HostFocus(true));
    assert_eq!(shell.focus(), "tab1 menu=none");
    let mut shell = Visit::open(Server::default());
    choose_in_profile(&mut shell, "Requests");
    shell.step(page::Event::HostFocus(false));
    shell.step(page::Event::HostFocus(true));
    assert_eq!(shell.focus(), "avatar menu=none");
}

#[test]
fn a_page_from_the_avatar_comes_back_to_it() {
    for label in ["History", "Change account"] {
        let mut shell = Visit::open(Server::default());
        choose_in_profile(&mut shell, label);
        shell.come_back();
        shell.told(Told::RestoreFocus);
        assert_eq!(shell.focus(), "avatar menu=none", "{label}");
        // The next page that covers the shell comes back to its own place.
        shell.come_back();
        shell.told(Told::RestoreFocus);
        assert_eq!(shell.asked.last(), Some(&enters(Entry::Restore)));
    }
}

#[test]
fn settings_comes_back_to_home() {
    let mut shell = on_tab("Movies");
    shell.press(Press::Select);
    choose_in_profile(&mut shell, "Settings");
    shell.come_back();
    assert_eq!(shell.root_shown(), Root::Home);
    assert_eq!(shell.screen.current(), Some("Home"));
    // Home is there already: it stays as it is.
    let times = shell.times_shown();
    choose_in_profile(&mut shell, "Settings");
    shell.come_back();
    assert_eq!(shell.times_shown(), times);
}

#[test]
fn audiobooks_comes_and_goes_with_its_switch_in_settings() {
    let mut server = Server::default();
    server.libraries.push(("books", "Books", "audiobooks", 5));
    let mut shell = Visit::open(server);
    assert!(shell.screen.titles().contains(&"Audiobooks"));
    shell.focus_tab("Audiobooks");
    shell.press(Press::Select);
    choose_in_profile(&mut shell, "Settings");
    let mut without = attach();
    without.audiobooks = false;
    shell.leave();
    shell.enter_as(without);
    assert!(!shell.screen.titles().contains(&"Audiobooks"));
    assert_eq!(shell.screen.current(), Some("Home"));
}

#[test]
fn a_tab_stays_the_current_one_when_the_shell_was_covered() {
    let mut shell = on_tab("Calendar");
    shell.press(Press::Select);
    let times = shell.times_shown();
    shell.come_back();
    assert_eq!(shell.screen.current(), Some("Calendar"));
    assert_eq!(shell.times_shown(), times);
}

#[test]
fn libraries_that_come_while_the_shell_is_covered_show_home_on_return() {
    let mut shell = Visit::new(Server::default());
    shell.is_slow = true;
    shell.enter();
    shell.leave();
    shell.answer_all_but("nothing");
    assert_eq!(shell.times_shown(), 0);
    shell.enter();
    assert_eq!(shell.root_shown(), Root::Home);
    assert_eq!(shell.screen.titles().len(), 6);
}

#[test]
fn a_covered_shell_has_no_menu_and_no_focus() {
    let mut shell = with_menu("Movies");
    shell.leave();
    assert_eq!(shell.focus(), "page menu=none");
    shell.enter();
    assert!(shell.screen.menu.is_none());
}

#[test]
fn a_bar_that_cannot_be_drawn_gives_its_focus_to_the_page() {
    let mut shell = with_menu("Movies");
    shell.drawn(Drawn::BarFailed);
    assert_eq!(shell.asked.last(), Some(&enters(Entry::Down)));
    assert_eq!(shell.focus(), "none menu=none");
    // Up from the page stays on the page.
    shell.asked.clear();
    shell.told(Told::LeftUp);
    assert!(shell.asked.is_empty());
}

#[test]
fn a_bar_without_focus_goes_without_a_word() {
    let mut shell = Visit::open(Server::default());
    let asked = shell.asked.len();
    shell.drawn(Drawn::BarFailed);
    assert_eq!(shell.asked.len(), asked);
}

#[test]
fn the_next_page_the_foreground_or_a_return_tries_the_bar_again() {
    for tries in [
        |shell: &mut Visit| shell.told(Told::PageShown),
        |shell: &mut Visit| shell.told(Told::Foreground),
        |shell: &mut Visit| shell.come_back(),
    ] {
        let mut shell = Visit::open(Server::default());
        shell.drawn(Drawn::BarFailed);
        shell.screen.bar = None;
        tries(&mut shell);
        assert!(shell.screen.bar.is_some());
        shell.drawn(Drawn::BarOpened);
        shell.focus_tab("Movies");
        assert_eq!(shell.focus(), "tab2 menu=none");
    }
}

/// What a screen reader was told last: the names, and the one with focus.
fn read_out(shell: &Visit) -> (Vec<(BarItemKind, &str, bool)>, Option<&str>) {
    let mut asked = shell.asked.iter().rev();
    let last = asked.find_map(|request| match request {
        Request::BarItems { items, focused } => Some((items, *focused)),
        _ => None,
    });
    let (items, focused) = last.expect("something was read out");
    let names = items
        .iter()
        .map(|item| (item.kind, item.name.as_str(), item.selected));
    (
        names.collect(),
        focused.map(|place| items[place].name.as_str()),
    )
}

#[test]
fn a_screen_reader_hears_the_tabs_the_avatar_and_the_rows() {
    let mut shell = on_tab("Movies");
    let (items, focused) = read_out(&shell);
    let tab = |name, selected| (BarItemKind::Tab, name, selected);
    let bar = [
        tab("Search", false),
        tab("Home", true),
        tab("Movies", false),
        tab("Series", false),
        tab("For You", false),
        tab("Calendar", false),
        (BarItemKind::Avatar, "Profile", false),
    ];
    assert_eq!(items, bar);
    assert_eq!(focused, Some("Movies"));
    shell.dwell();
    shell.press(Press::Down);
    let (items, focused) = read_out(&shell);
    let row = |name| (BarItemKind::Row, name, false);
    assert_eq!(items[7..], [row("Films"), row("Kids")]);
    assert_eq!(focused, Some("Films"));
    shell.press(Press::Right);
    let (items, focused) = read_out(&shell);
    let sections = [row("Recommended"), row("Browse"), row("Collections")];
    assert_eq!(items[7..], sections);
    assert_eq!(focused, Some("Recommended"));
    let shell = on_avatar();
    assert_eq!(read_out(&shell).1, Some("Profile"));
}

#[test]
fn the_debug_server_gets_the_words_that_scripts_read() {
    let shell = with_menu("Movies");
    assert_eq!(shell.page.focus_text(), "rust shell tab2 menu=library");
    assert_eq!(
        shell.page.describe(),
        "rust shell tab2 menu=library\ntab=Home tabs=6 root=home"
    );
}
