//! What the shell reads, and what follows from the answers.

use super::*;

/// What the shell read for itself, and not for the cards of every page.
fn paths(shell: &Visit) -> Vec<String> {
    let mut paths = shell.requests();
    paths.retain(|path| !is_look(path) && path != BRANDING);
    paths
}

fn is_look(path: &str) -> bool {
    path == RATINGS || path == BADGES || path.starts_with(OWN_BADGES)
}

fn times_asked(shell: &Visit, start: &str) -> usize {
    let requests = shell.requests();
    requests
        .iter()
        .filter(|path| path.starts_with(start))
        .count()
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

/// A switch of the profile that was called off opens the same one again, and the host counts that.
#[test]
fn the_same_viewer_can_come_back_under_another_number() {
    let mut shell = Visit::open(Server::default());
    assert!(shell.page.requests);
    shell.leave();
    shell.memory.requests.viewer(2).unwrap();
    shell.library().takes_requests = false;
    let mut attach = attach();
    attach.viewer = 2;
    shell.enter_as(attach);
    assert!(!shell.page.requests);
}

#[test]
fn a_newer_question_about_requests_takes_the_place_of_the_older_one() {
    let mut shell = Visit::open(Server::default());
    shell.is_slow = true;
    shell.told(Told::Foreground);
    shell.told(Told::Foreground);
    let about_requests = |call: &&Call| call.group() == Some(calls::REQUESTS);
    assert_eq!(shell.waiting.iter().filter(about_requests).count(), 1);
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

#[test]
fn whether_requests_are_taken_is_said_to_every_page() {
    let told = |shell: &Visit| {
        let is_read = |request: &&Request| **request == Request::RequestsRead;
        shell.asked.iter().filter(is_read).count()
    };
    let mut shell = Visit::open(Server::default());
    assert_eq!(told(&shell), 1);
    // Also when the answer is the shell's own from before: another page may have asked in between.
    shell.told(Told::Foreground);
    assert_eq!(told(&shell), 2);
    // Without an answer nothing is known better.
    let shell = Visit::open(Server {
        fails: Some("requests"),
        ..Server::default()
    });
    assert_eq!(told(&shell), 0);
}

#[test]
fn the_badges_and_ratings_are_read_for_every_page() {
    let mut shell = Visit::open(Server::default());
    let (_, look) = shell.memory.look.known();
    assert_eq!(look.ratings, ["imdb"]);
    assert_eq!(look.badges.unwrap().source, "built-in");
    let told = |shell: &Visit| {
        let is_read = |request: &&Request| **request == Request::LookRead;
        shell.asked.iter().filter(is_read).count()
    };
    assert_eq!(told(&shell), 2);
    // With the badges that the profile chose itself.
    assert_eq!(times_asked(&shell, OWN_BADGES), 1);
    // The ratings again as the shell is back, and the badges once in a minute at most.
    shell.come_back();
    shell.told(Told::Foreground);
    assert_eq!(times_asked(&shell, RATINGS), 2);
    assert_eq!(times_asked(&shell, BADGES), 1);
    choose_in_profile(&mut shell, "Settings");
    assert_eq!(times_asked(&shell, BADGES), 1);
}

#[test]
fn badges_that_cannot_be_read_are_bales_own() {
    let shell = Visit::open(Server {
        fails: Some("settings"),
        ..Server::default()
    });
    let (_, look) = shell.memory.look.known();
    assert_eq!(look.badges.unwrap().source, "built-in");
    assert!(shell.was_asked(&Request::LookRead));
}

#[test]
fn a_page_over_the_shell_gets_the_badges_that_came_after_it() {
    let mut shell = Visit::new(Server::default());
    shell.is_slow = true;
    shell.enter();
    shell.leave();
    assert!(!shell.was_asked(&Request::LookRead));
    shell.answer_all_but("nothing");
    assert!(shell.was_asked(&Request::LookRead));
}
