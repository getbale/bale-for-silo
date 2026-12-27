//! The pill over the page while the server doesn't answer, and focus where there is no bar.

use super::*;

fn offline(is_offline: bool) -> Told {
    Told::Reachability { is_offline }
}

#[test]
fn the_pill_comes_and_goes_with_the_server() {
    let mut shell = Visit::open(Server::default());
    assert!(!shell.screen.is_offline);
    shell.told(offline(true));
    assert!(shell.screen.is_offline);
    // Said twice, it isn't drawn twice (the screen checks).
    shell.told(offline(true));
    shell.told(offline(false));
    assert!(!shell.screen.is_offline);
}

#[test]
fn the_pill_takes_no_focus_and_gives_none_back() {
    let mut shell = with_menu("Movies");
    let asked = shell.asked.len();
    shell.told(offline(true));
    assert_eq!(shell.focus(), "tab2 menu=library");
    // Down goes into the menu, and past the bar to the page: the pill between them is passed by.
    shell.press(Press::Down);
    assert_eq!(shell.focus(), "row column0 row0 \"Films\" menu=library");
    shell.told(offline(false));
    assert_eq!(shell.focus(), "row column0 row0 \"Films\" menu=library");
    let is_focus = |request: &Request| matches!(request, Request::BarItems { .. });
    assert!(shell.asked[asked..].iter().all(is_focus));
    let mut shell = on_tab("Calendar");
    shell.told(offline(true));
    shell.press(Press::Down);
    assert_eq!(shell.asked.last(), Some(&enters(Entry::Down)));
}

#[test]
fn a_shell_that_opens_or_comes_back_offline_says_so() {
    let mut shell = Visit::new(Server {
        fails: Some("/"),
        ..Server::default()
    });
    let mut attach = attach();
    attach.is_offline = true;
    shell.enter_as(attach);
    assert!(shell.screen.is_offline);
    // The server is back while a title's page covers the shell.
    shell.come_back();
    assert!(!shell.screen.is_offline);
}

#[test]
fn the_pill_shows_without_a_bar_too() {
    let mut shell = Visit::open(Server::default());
    shell.drawn(Drawn::BarFailed);
    shell.told(offline(true));
    assert!(shell.screen.is_offline);
    shell.told(offline(false));
    assert!(!shell.screen.is_offline);
}

#[test]
fn focus_that_the_system_moved_here_goes_to_the_page_without_a_bar() {
    let mut shell = Visit::open(Server::default());
    shell.drawn(Drawn::BarFailed);
    shell.asked.clear();
    shell.step(page::Event::HostFocus(true));
    assert_eq!(shell.asked, [enters(Entry::Down)]);
}
