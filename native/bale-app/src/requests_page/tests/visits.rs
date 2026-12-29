//! Loading, coming back, and where focus is.

use bale_core::http_request::Failure;

use bale_core::request_calls::RequestArguments;

use super::*;

const CONTENT: State = State::Content;

fn empty() -> State {
    State::Empty {
        heading: "Nothing here yet".to_owned(),
        hint: "Use Search to find a movie or series to request".to_owned(),
        button: None,
    }
}

fn failure(message: &str) -> State {
    State::Error {
        message: message.to_owned(),
        button: "Retry".to_owned(),
    }
}

/// The card with focus as the page told it to the screen reader.
fn focused(visit: &Visit) -> (Option<usize>, &str) {
    let (index, name) = visit.said.last().expect("the page told what has focus");
    (*index, name)
}

#[test]
fn the_first_visit_reads_the_list_and_starts_on_the_first_card() {
    let mut visit = Visit::of(RequestsPage::new(start()), library());
    visit.is_slow = true;
    visit.enter();
    assert_eq!(visit.screen.state, State::Loading);
    assert_eq!(visit.on(), Focus::Nothing);
    let title = Request::Page {
        title: "Requests".to_owned(),
    };
    assert_eq!(asked(&mut visit), [title]);

    visit.answer();
    assert_eq!(visit.screen.state, CONTENT);
    assert_eq!(
        visit.rows(),
        [
            ("Your requests", vec!["request:a", "request:b"]),
            (
                "Shelf new",
                vec!["tmdb:movie:1", "tmdb:movie:2", "tmdb:movie:3"]
            ),
            ("Shelf top", vec!["tmdb:movie:4", "tmdb:movie:5"]),
        ]
    );
    assert_eq!(visit.on(), Focus::Card(0, 0));
    assert_eq!(focused(&visit), (Some(0), "Own a"));
    assert_eq!(asked(&mut visit), [Request::FocusPage]);
    assert_eq!(sent(&visit, &mut 0), READS);
}

#[test]
fn a_server_without_requests_and_titles_says_so() {
    let mut library = library();
    library.own = Some(Vec::new());
    library.shelves = vec![("new", Vec::new())];
    let visit = visit(library);
    assert_eq!(visit.screen.state, empty());
    assert_eq!(visit.on(), Focus::Nothing);
    assert_eq!(
        visit.page.describe(),
        "requests state=empty rows=0 cards=0 focus=none question=none"
    );
}

#[test]
fn a_list_that_cant_be_read_is_read_again_with_retry() {
    let mut library = library();
    library.own = None;
    let mut visit = visit(library);
    assert_eq!(visit.screen.state, failure("Failed to load requests"));
    assert_eq!(visit.on(), Focus::Button);
    assert_eq!(focused(&visit), (None, "Retry"));

    visit.library().own = Some(Vec::new());
    visit.is_slow = true;
    asked(&mut visit);
    visit.button();
    assert_eq!(visit.screen.state, State::Loading);
    assert_reads(&visit, 1);
    visit.answer();
    assert_eq!(visit.screen.state, CONTENT);
    assert_eq!(visit.card(), "Movie 1");
    assert_eq!(asked(&mut visit), [Request::FocusPage]);
    assert_reads(&visit, 2);
}

#[test]
fn a_list_that_failed_is_read_once_more_when_the_server_is_back() {
    // On Retry, and in the top bar: focus isn't taken from there.
    for is_on_page in [true, false] {
        let mut library = library();
        library.own = None;
        let mut visit = visit(library);
        visit.step(Event::HostFocus(is_on_page));
        visit.told(Told::ServerBack);
        assert_reads(&visit, 2);
        assert_eq!(visit.screen.state, failure("Failed to load requests"));
        visit.library().own = Some(Vec::new());
        asked(&mut visit);
        visit.told(Told::ServerBack);
        assert_eq!(visit.screen.state, CONTENT);
        let wants_focus = asked(&mut visit) == [Request::FocusPage];
        assert_eq!(wants_focus, is_on_page);
        visit.told(Told::ServerBack);
        assert_reads(&visit, 3);
    }
}

#[test]
fn a_failure_says_why() {
    let mut visit = Visit::of(RequestsPage::new(start()), library());
    visit.is_slow = true;
    visit.enter();
    visit.fail(ApiError::NoAnswer(Failure::Timeout));
    let timeout = "The server took too long to respond. Try again.";
    assert_eq!(visit.screen.state, failure(timeout));
    visit.button();
    visit.fail(ApiError::NoAnswer(Failure::Other));
    let network = "Network error. Check your connection.";
    assert_eq!(visit.screen.state, failure(network));
}

#[test]
fn a_return_shows_the_same_card_and_reads_again() {
    let mut visit = visit(library());
    visit.focus_card(1, 1, 1);
    visit.focus_card(2, 1, 1);
    visit.leave();

    visit.is_slow = true;
    asked(&mut visit);
    visit.enter();
    // At once, before the server has answered.
    assert_eq!(visit.screen.state, CONTENT);
    assert_eq!(visit.on(), Focus::Card(2, 1));
    let places = visit.screen.rows.iter().map(|row| (row.column, row.slot));
    assert_eq!(places.collect::<Vec<_>>(), [(0, 0), (1, 1), (1, 1)]);
    assert_eq!(asked(&mut visit).len(), 1);
    assert_reads(&visit, 1);

    visit.answer();
    assert_reads(&visit, 2);
    assert_eq!(visit.on(), Focus::Card(2, 1));
    assert_eq!(visit.screen.drawings, 2);
    assert_eq!(asked(&mut visit), [Request::FocusPage]);
}

#[test]
fn focus_follows_its_card_to_another_place() {
    let mut visit = visit(library());
    visit.focus_card(1, 0, 0);
    let shelf = vec![movie(9), movie(8), movie(1)];
    visit.library().shelves = vec![("other", vec![movie(6)]), ("new", shelf)];
    visit.come_back();
    assert_eq!(visit.on(), Focus::Card(2, 2));
    assert_eq!(visit.card(), "Movie 1");
}

#[test]
fn a_card_that_is_gone_leaves_focus_to_the_one_in_its_place() {
    let mut visit = visit(library());
    visit.focus_card(1, 1, 1);
    visit.library().shelves[0].1.remove(1);
    visit.come_back();
    assert_eq!(visit.on(), Focus::Card(1, 1));
    assert_eq!(visit.card(), "Movie 3, In your library");
    // The last one of its row.
    visit.library().shelves[0].1.truncate(1);
    visit.come_back();
    assert_eq!(visit.on(), Focus::Card(1, 0));
}

#[test]
fn a_row_that_is_gone_leaves_focus_to_the_first() {
    let mut visit = visit(library());
    visit.focus_card(2, 1, 1);
    visit.library().shelves.pop();
    visit.come_back();
    assert_eq!(visit.on(), Focus::Card(0, 0));
}

#[test]
fn a_return_without_an_answer_keeps_the_rows() {
    let mut visit = visit(library());
    visit.focus_card(1, 1, 1);
    visit.leave();
    asked(&mut visit);
    visit.library().own = None;
    visit.enter();
    assert_eq!(visit.screen.state, CONTENT);
    assert_eq!(visit.on(), Focus::Card(1, 1));
    assert_eq!(
        asked(&mut visit)[1..],
        [
            toast("Failed to load requests", ToastKind::Info),
            Request::FocusPage
        ]
    );
}

#[test]
fn requests_picked_in_the_menu_starts_again() {
    let mut visit = visit(library());
    visit.focus_card(1, 1, 1);
    visit.step(page::Event::HostFocus(false));
    visit.is_slow = true;
    asked(&mut visit);
    visit.told(Told::Reenter { fallback: false });
    assert_eq!(visit.on(), Focus::Card(0, 0));
    assert_eq!(visit.screen.state, CONTENT);
    visit.library().own.as_mut().unwrap().push(newer("c"));
    visit.answer();
    assert_reads(&visit, 2);
    // Focus is on the first card by then, and stays with it.
    assert_eq!(visit.card(), "Own a");
    assert_eq!(visit.on(), Focus::Card(0, 1));
    assert_eq!(asked(&mut visit), [Request::FocusPage]);
    // The other rows start at their first cards, too.
    assert_eq!(visit.screen.rows[1].column, 0);
}

#[test]
fn requests_picked_in_the_menu_reads_after_a_failure() {
    let mut library = library();
    library.own = None;
    let mut visit = visit(library);
    visit.is_slow = true;
    visit.library().own = Some(Vec::new());
    visit.told(Told::Reenter { fallback: false });
    assert_eq!(visit.screen.state, State::Loading);
    visit.answer();
    assert_eq!(visit.card(), "Movie 1");
}

#[test]
fn a_viewer_who_went_to_the_top_bar_stays_there() {
    let mut visit = Visit::of(RequestsPage::new(start()), library());
    visit.is_slow = true;
    visit.enter();
    visit.step(page::Event::HostFocus(false));
    asked(&mut visit);
    visit.answer();
    assert_eq!(visit.screen.state, CONTENT);
    assert_eq!(asked(&mut visit), []);
    // The rows' first focus wasn't the viewer's: a new row before them has it.
    visit.library().shelves = vec![("before", vec![movie(6)]), ("new", vec![movie(1)])];
    visit.library().own = Some(Vec::new());
    visit.told(Told::Dismissed);
    visit.come_back();
    visit.answer();
    assert_eq!(visit.card(), "Movie 6");
}

#[test]
fn a_viewer_who_came_back_before_the_list_gets_focus_with_it() {
    let mut visit = Visit::of(RequestsPage::new(start()), library());
    visit.is_slow = true;
    visit.enter();
    visit.step(page::Event::HostFocus(false));
    visit.step(page::Event::HostFocus(true));
    asked(&mut visit);
    visit.answer();
    assert_eq!(asked(&mut visit), [Request::FocusPage]);
}

#[test]
fn a_read_that_was_replaced_is_ignored() {
    let mut visit = visit(library());
    visit.is_slow = true;
    visit.told(Told::Reenter { fallback: false });
    visit.told(Told::Reenter { fallback: false });
    assert_eq!(visit.waiting.len(), 2);
    let drawings = visit.screen.drawings;
    visit.answer();
    assert_eq!(visit.screen.drawings, drawings);
    visit.answer();
    assert_eq!(visit.screen.drawings, drawings + 1);
}

#[test]
fn an_earlier_viewers_page_reads_and_shows_nothing() {
    let mut visit = Visit::of(RequestsPage::new(start()), library());
    let mut attach = attach();
    attach.current = false;
    visit.enter_as(attach);
    assert_eq!(visit.screen.state, State::Loading);
    assert_eq!(visit.server.requests().len(), 0);
}

#[test]
fn a_viewer_who_changes_during_the_read_sees_nothing_of_it() {
    let mut visit = Visit::of(RequestsPage::new(start()), library());
    visit.is_slow = true;
    visit.enter();
    asked(&mut visit);
    learn(&visit, VIEWER + 1);
    visit.answer();
    assert_eq!(visit.screen.state, State::Loading);
    assert_eq!(asked(&mut visit), []);
}

#[test]
fn the_debug_servers_empty_answer_is_a_list_without_rows() {
    use crate::page::Call as _;

    let mut visit = Visit::of(RequestsPage::new(start()), library());
    visit.is_slow = true;
    visit.enter();
    let call = visit.waiting.remove(0);
    let answer = call.empty_answer().expect("the list has one");
    visit.step(page::Event::Answered {
        call,
        answer: Ok(answer),
    });
    assert_eq!(visit.screen.state, empty());
    let request = RequestArguments {
        viewer: VIEWER,
        id: "a".to_owned(),
    };
    assert!(Call::Cancel(request).empty_answer().is_none());
}
