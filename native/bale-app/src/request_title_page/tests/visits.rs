//! Opening, leaving and coming back.

use super::*;

fn failure(message: &str) -> State {
    State::Error {
        message: message.to_owned(),
        button: "Retry".to_owned(),
    }
}

/// What a screen reader heard last.
fn said_last(visit: &Visit) -> Option<&str> {
    visit.said.last().map(|(_, name)| name.as_str())
}

fn loading() -> State {
    State::Loading(LoadingShape::Movie)
}

#[test]
fn a_visit_reads_the_title_and_the_viewers_requests_and_starts_on_the_first_button() {
    let mut visit = before(library());
    visit.is_slow = true;
    visit.enter();
    assert_eq!(visit.screen.state, loading());
    let title = Request::Page {
        title: "Request detail".to_owned(),
    };
    assert_eq!(asked(&mut visit), [title]);
    visit.answer();
    let requests = visit.server.requests().into_iter().skip(1);
    let lines = requests.map(|request| format!("{} {}", request.method, request.target));
    assert_eq!(lines.collect::<Vec<_>>(), [TITLE, OWN]);

    assert_eq!(visit.on(), "Request");
    assert_eq!(said_last(&visit), Some("Request"));
    let title = "Harbor".to_owned();
    assert_eq!(asked(&mut visit)[..1], [Request::Page { title }]);
    let content = &visit.screen.content;
    assert_eq!(content.hero.title, "HARBOR");
    assert_eq!(content.hero.synopsis, "A harbor.");
    assert_eq!(content.hero.metadata[0], "2024 · 1h 58m · Drama");
    let [rail] = &content.sections[..] else {
        panic!("one section");
    };
    assert_eq!(rail.title, "More like this");
    let names = rail.cards.iter().map(|card| card.name.as_str());
    let names: Vec<_> = names.collect();
    assert_eq!(names, ["Lantern, In your library", "Mill"]);
    assert_eq!(visit.screen.drawings, 1);
}

#[test]
fn a_title_without_others_like_it_has_no_heading_for_them() {
    let mut library = library();
    library.title.as_mut().unwrap()["recommendations"] = json!([]);
    assert_eq!(visit(library).screen.content.sections, []);
}

#[test]
fn a_series_is_asked_for_as_one() {
    let mut library = library();
    let title = library.title.as_mut().unwrap();
    (title["media_type"], title["runtime"]) = (json!("series"), Value::Null);
    let mut visit = before(library);
    visit.page = RequestTitlePage::new(Start {
        media_type: "series".to_owned(),
        ..start()
    });
    visit.enter();
    let requests = visit.server.requests();
    assert_eq!(requests[1].target, "/api/v2/requests/detail/series/7");
    assert_eq!(visit.buttons(), ["Request"]);
}

#[test]
fn a_long_text_and_a_long_title_come_whole() {
    let mut library = library();
    let (name, text) = ("Harbor ".repeat(30), "A harbor in the night. ".repeat(100));
    let title = library.title.as_mut().unwrap();
    (title["title"], title["overview"]) = (json!(name.trim()), json!(text.trim()));
    let mut visit = visit(library);
    let hero = &visit.screen.content.hero;
    assert_eq!(hero.title, name.trim().to_uppercase());
    assert_eq!(hero.synopsis, text.trim());
    visit.go_to(Action::Up, text.trim());
    asked(&mut visit);
    visit.select();
    let asked = asked(&mut visit);
    assert!(matches!(&asked[..], [Request::Reader { text: whole, .. }] if whole == text.trim()));
}

#[test]
fn a_title_that_cant_be_read_is_read_again_with_retry() {
    let mut library = library();
    let title = library.title.take();
    let mut visit = visit(library);
    assert_eq!(visit.screen.state, failure("Failed to load requests"));
    assert_eq!(said_last(&visit), Some("Retry"));
    visit.library().title = title;
    visit.is_slow = true;
    visit.select();
    assert_eq!(visit.screen.state, loading());
    visit.answer();
    assert_eq!(visit.on(), "Request");
}

#[test]
fn a_title_that_failed_is_read_once_more_when_the_server_is_back() {
    let mut broken = library();
    let title = broken.title.take();
    let mut visit = visit(broken);
    visit.library().title = title;
    visit.is_slow = true;
    visit.told(Told::ServerBack);
    assert_eq!(visit.screen.state, loading());
    visit.answer();
    assert_eq!(visit.on(), "Request");
    visit.told(Told::ServerBack);
    assert!(visit.waiting.is_empty());

    let mut visit = before(library());
    visit.is_slow = true;
    visit.enter();
    visit.fail(crate::failure_text::refused(403, None, Some("Not for you")));
    visit.told(Told::ServerBack);
    assert_eq!(visit.screen.state, failure("Not for you"));
    assert!(visit.waiting.is_empty());
}

#[test]
fn a_failure_says_why() {
    let read = |error| {
        let mut visit = before(library());
        visit.is_slow = true;
        visit.enter();
        visit.fail(error);
        visit.screen.state
    };
    let network = "Network error. Check your connection.";
    let error = ApiError::NoAnswer(Failure::Refused);
    assert_eq!(read(error), failure(network));
    let refused = crate::failure_text::refused(403, Some("Title"), Some("Not for you"));
    assert_eq!(read(refused), failure("Not for you"));
}

#[test]
fn another_title_than_the_one_asked_for_is_a_failure() {
    let mut library = library();
    library.title.as_mut().unwrap()["tmdb_id"] = json!(8);
    let visit = visit(library);
    assert_eq!(visit.screen.state, failure("Failed to load requests"));
}

// ---- Coming back

#[test]
fn a_return_reads_again_and_forgets_what_was_shown() {
    let mut visit = visit(library());
    visit.is_slow = true;
    visit.come_back();
    assert_eq!(visit.screen.state, loading());
    visit.answer();
    assert_eq!(reads(&visit), 2);
    let own = visit
        .server
        .count(|request| request.path() == "/api/v2/requests/mine");
    assert_eq!(own, 2);
}

#[test]
fn a_return_puts_focus_on_the_card_wherever_it_is_by_then() {
    let mut visit = visit(library());
    visit.go_to(Action::Down, "Lantern, In your library");
    visit.go_to(Action::Right, "Mill");
    visit.leave();
    let swap = |library: &mut Library| {
        let title = library.title.as_mut().unwrap();
        title["recommendations"].as_array_mut().unwrap().swap(0, 1);
    };
    swap(&mut visit.library());
    visit.enter();
    assert_eq!(visit.on(), "Mill");
    assert_eq!(said_last(&visit), Some("Mill"));
    assert!(visit.page.describe().contains(" focus=card 0 "));
}

#[test]
fn a_card_that_is_gone_leaves_focus_to_the_pages_entry() {
    let mut visit = visit(library());
    visit.go_to(Action::Down, "Lantern, In your library");
    visit.leave();
    let mut title = harbor();
    title["recommendations"].as_array_mut().unwrap().remove(0);
    visit.library().title = Some(title);
    visit.enter();
    assert_eq!(visit.on(), "Request");
}

#[test]
fn a_return_puts_focus_on_the_button_it_was_on() {
    let mut mine = visit(requested("pending"));
    assert_eq!(mine.on(), "Cancel request");
    mine.come_back();
    give_day(&mut mine);
    assert_eq!(mine.on(), "Cancel request");

    let mut theirs = visit(theirs(false));
    assert_eq!(theirs.on(), "Notify me when available");
    theirs.come_back();
    assert_eq!(theirs.on(), "Notify me when available");
}

#[test]
fn a_return_from_the_synopsis_goes_back_to_it() {
    let mut visit = visit(library());
    visit.go_to(Action::Up, "A harbor.");
    assert_eq!(said_last(&visit), Some("A harbor."));
    // The reader is over the page, and closes onto it.
    visit.select();
    visit.step(Event::HostFocus(false));
    visit.step(Event::HostFocus(true));
    assert_eq!(visit.on(), "A harbor.");
    visit.come_back();
    assert_eq!(visit.on(), "A harbor.");
    assert_eq!(said_last(&visit), Some("A harbor."));
    // Down returns to the button.
    visit.go_to(Action::Down, "Request");
}

#[test]
fn a_synopsis_that_is_gone_leaves_focus_to_the_pages_entry() {
    let mut visit = visit(library());
    visit.go_to(Action::Up, "A harbor.");
    visit.leave();
    visit.library().title.as_mut().unwrap()["overview"] = Value::Null;
    visit.enter();
    assert_eq!(visit.on(), "Request");
}

#[test]
fn a_return_that_failed_puts_focus_back_after_retry() {
    let mut visit = visit(library());
    visit.go_to(Action::Down, "Lantern, In your library");
    visit.leave();
    visit.library().title = None;
    visit.enter();
    assert_eq!(visit.on(), "Retry");
    visit.library().title = Some(harbor());
    visit.select();
    assert_eq!(visit.on(), "Lantern, In your library");
}

#[test]
fn a_page_left_before_its_title_came_keeps_the_place() {
    let mut visit = visit(library());
    visit.go_to(Action::Down, "Lantern, In your library");
    visit.leave();
    visit.is_slow = true;
    visit.enter();
    visit.leave();
    visit.enter();
    visit.answer();
    assert_eq!(visit.on(), "Lantern, In your library");
}

#[test]
fn only_the_first_drawing_moves_focus() {
    let mut library = theirs(false);
    library.change = Box::new(|| ok(json!({ "state": "pending", "following": true })));
    let mut visit = visit(library);
    visit.is_slow = true;
    visit.select();
    visit.go_to(Action::Down, "Lantern, In your library");
    visit.answer();
    assert_eq!(visit.on(), "Lantern, In your library");
}

// ---- Whose page it is

#[test]
fn an_earlier_viewers_page_reads_and_shows_nothing() {
    let mut visit = before(library());
    let mut attach = attach();
    attach.current = false;
    visit.enter_as(attach);
    assert_eq!(visit.screen.state, loading());
    assert_eq!(visit.server.requests().len(), 1);
    assert!(visit.page.describe().contains("state=loading"));
}

#[test]
fn a_viewer_who_changes_during_the_read_sees_nothing_of_it() {
    let mut visit = before(library());
    visit.is_slow = true;
    visit.enter();
    asked(&mut visit);
    learn(&visit, VIEWER + 1);
    visit.answer();
    assert_eq!(visit.screen.state, loading());
    assert_eq!(asked(&mut visit), []);
}

// ---- The day of the viewer's request

#[test]
fn the_details_say_the_day_of_the_viewers_request() {
    let mut visit = before(requested("pending"));
    visit.enter();
    let time = "2026-01-02T03:04:05Z".to_owned();
    let day = Request::Day { time };
    assert_eq!(visit.asked[1..], [day]);
    assert_eq!(visit.screen.state, loading());
    give_day(&mut visit);
    let details = "Directed by D. Rector · Requested Jan 2";
    assert_eq!(visit.screen.content.hero.details, details);
    assert_eq!(visit.screen.drawings, 1);
    // It is asked for once.
    visit.library().change = Box::new(|| Reply::status(500));
    asked(&mut visit);
    visit.select();
    assert_eq!(asked(&mut visit), []);
    assert_eq!(visit.screen.content.hero.details, details);
}

#[test]
fn a_time_without_a_day_leaves_requested_alone() {
    let mut visit = before(requested("pending"));
    visit.enter();
    let time = "2026-01-02T03:04:05Z".to_owned();
    visit.told(Told::Day {
        time: "another".to_owned(),
        day: Some("Feb 3".to_owned()),
    });
    assert_eq!(visit.screen.drawings, 0);
    visit.told(Told::Day { time, day: None });
    let details = "Directed by D. Rector · Requested";
    assert_eq!(visit.screen.content.hero.details, details);
}

// ---- For the debug server

#[test]
fn the_debug_server_hears_how_the_page_stands() {
    let mut read = before(library());
    read.is_slow = true;
    read.enter();
    let nothing = "submitting=false cancelling=false following=false rail=0 alert=none";
    let line = |state: &str, focus: &str| {
        format!("Request detail: state={state} primary=none second=none focus={focus} {nothing}")
    };
    assert_eq!(read.page.describe(), line("loading", "none"));
    read.fail(ApiError::Unreadable);
    assert_eq!(read.page.describe(), line("error", "retry"));

    let mut mine = visit(requested("pending"));
    mine.library().change = Box::new(|| problem(409, "Too late"));
    mine.select();
    let shown = "Request detail: state=content primary=status \"Requested · Pending\" clock \
        second=cancel \"Cancel request\" focus=action 1 cancel submitting=false cancelling=false \
        following=false rail=2 alert=\"Too late\"";
    assert_eq!(mine.page.describe(), shown);
    mine.is_slow = true;
    mine.select();
    assert!(mine.page.describe().contains(" cancelling=true "));
}
