//! What the shell reads, and what follows from the answers.

use super::*;

fn paths(shell: &Visit) -> Vec<String> {
    shell.requests()
}

const LIBRARIES: &str = "/api/v2/user/libraries";
const PROFILES: &str = "/api/v2/profiles";
const STATUS: &str = "/api/v2/requests/status";

fn collections(id: &str) -> String {
    format!("/api/v2/library/{id}/collections")
}

#[test]
fn it_reads_once_and_asks_about_the_libraries_one_after_another() {
    let mut shell = Visit::open(Server::default());
    let first = [STATUS, PROFILES, LIBRARIES].map(str::to_owned);
    assert_eq!(paths(&shell)[..3], first);
    let probed = ["films", "kids", "shows", "serials"].map(collections);
    assert_eq!(paths(&shell)[3..], probed);
    // Later only whether the viewer may request titles.
    shell.come_back();
    assert_eq!(paths(&shell)[7..], [STATUS]);
}

#[test]
fn a_library_in_two_tabs_is_asked_about_once() {
    let libraries = vec![
        ("all", "All", "mixed", 1),
        ("books", "Books", "audiobook", 2),
    ];
    let mut shell = Visit::new(Server {
        libraries,
        ..Server::default()
    });
    let mut attach = attach();
    attach.audiobooks = false;
    shell.enter_as(attach);
    let titles = ["Search", "Home", "Movies", "Series", "For You", "Calendar"];
    assert_eq!(shell.screen.titles(), titles);
    // Audiobooks can be turned on in Settings: it is asked about as well.
    assert_eq!(paths(&shell)[3..], ["all", "books"].map(collections));
}

#[test]
fn there_is_no_bar_before_the_libraries_and_the_fixed_tabs_without_them() {
    let mut shell = Visit::new(Server {
        fails: Some(LIBRARIES),
        ..Server::default()
    });
    shell.is_slow = true;
    shell.enter();
    assert!(shell.screen.bar.is_none());
    shell.answer_all_but("nothing");
    assert_eq!(
        shell.screen.titles(),
        ["Search", "Home", "For You", "Calendar"]
    );
    assert_eq!(shell.root_shown(), Root::Home);
}

#[test]
fn a_question_that_the_viewer_left_is_asked_again_from_the_first_library() {
    let mut shell = Visit::new(Server::default());
    shell.is_slow = true;
    shell.enter();
    shell.answer_all_but("shell.collections");
    shell.answer();
    shell.leave();
    assert!(shell.waiting.is_empty());
    shell.enter();
    let asks = Call::HasCollections {
        library: "films".into(),
    };
    assert!(shell.waiting.contains(&asks));
    shell.answer_all_but("nothing");
    assert!(shell.page.with_collections.is_some());
}

#[test]
fn requests_that_the_server_takes_no_more_leads_home() {
    let mut shell = Visit::open(Server::default());
    choose_in_profile(&mut shell, "Requests");
    shell.library().takes_requests = false;
    shell.told(Told::Foreground);
    assert_eq!(shell.root_shown(), Root::Home);
    assert_eq!(shell.focus(), "tab1 menu=none");
}

#[test]
fn a_failed_answer_about_requests_changes_nothing() {
    let mut shell = Visit::open(Server::default());
    choose_in_profile(&mut shell, "Requests");
    shell.library().fails = Some(STATUS);
    shell.told(Told::Foreground);
    assert_eq!(shell.root_shown(), Root::Requests);
    assert!(shell.page.requests);
}

#[test]
fn a_newer_question_about_requests_takes_the_place_of_the_older_one() {
    let mut shell = Visit::open(Server::default());
    shell.is_slow = true;
    shell.told(Told::Foreground);
    shell.told(Told::Foreground);
    assert_eq!(shell.waiting, [Call::Requests { viewer: VIEWER }]);
}

#[test]
fn a_profile_that_was_deleted_is_told_to_the_host() {
    let shell = Visit::open(Server {
        profiles: vec!["robin"],
        ..Server::default()
    });
    let gone = Request::ProfileGone { id: "sam".into() };
    assert!(shell.was_asked(&gone));
    let counts = |request: &Request| matches!(request, Request::ProfileCount { .. });
    assert!(!shell.asked.iter().any(counts));
}

#[test]
fn the_host_keeps_how_many_profiles_there_are() {
    let mut shell = Visit::new(Server::default());
    shell.is_slow = true;
    shell.enter();
    let counted = Request::ProfileCount { count: 2 };
    // The answer comes while a title's page is over the shell: the host hears of it as the shell is back.
    shell.leave();
    shell.answer_all_but("nothing");
    assert!(!shell.was_asked(&counted));
    shell.enter();
    assert!(shell.was_asked(&counted));
}

#[test]
fn an_unread_profile_list_leaves_the_menu_with_switch() {
    let mut shell = Visit::open(Server {
        fails: Some(PROFILES),
        profiles: vec!["sam"],
        ..Server::default()
    });
    choose_in_profile(&mut shell, "Switch profile");
    let switches = opens(Over::Profiles { adds: false });
    assert_eq!(shell.asked.last(), Some(&switches));
}
