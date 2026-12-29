//! The button row, and what each button does.

use ui::detail::Move;
use ui::detail_page::ActionKind;
use ui::icon::Icon;

use super::*;

const CREATE: &str = "POST /api/v2/requests";
const CANCEL: &str = "POST /api/v2/requests/r1/cancel";
const FOLLOW: &str = "PUT /api/v2/requests/follows/movie/7";
const UNFOLLOW: &str = "DELETE /api/v2/requests/follows/movie/7";

fn kinds(visit: &Visit) -> Vec<ActionKind> {
    let actions = visit.screen.content.actions.iter();
    actions.map(|action| action.kind).collect()
}

/// The page once the server waits with its answers.
fn slow(library: Library) -> Visit {
    let mut visit = visit(library);
    visit.is_slow = true;
    asked(&mut visit);
    visit
}

fn said(visit: &mut Visit) -> Vec<Request> {
    let mut asked = asked(visit);
    asked.retain(|request| !matches!(request, Request::Day { .. }));
    asked
}

// ---- The row

#[test]
fn the_row_follows_the_viewers_request() {
    use ActionKind::{Cancel, Request, RequestAgain, Status};
    let status = |icon| Status { icon };
    for (state, buttons, focus) in [
        (
            "pending",
            vec![status(Icon::Clock), Cancel],
            "Cancel request",
        ),
        ("processing", vec![status(Icon::Download)], ""),
        ("declined", vec![RequestAgain], "Request Again"),
        ("failed", vec![RequestAgain], "Request Again"),
    ] {
        let visit = visit(requested(state));
        assert_eq!(kinds(&visit), buttons, "{state}");
        if !focus.is_empty() {
            assert_eq!(visit.on(), focus);
        }
    }
    assert_eq!(kinds(&visit(library())), [Request]);
    let there = visit(stands(json!({ "state": "available" })));
    assert_eq!(kinds(&there), [status(Icon::Info)]);
}

#[test]
fn the_row_offers_to_follow_someone_elses_request() {
    for on in [false, true] {
        let visit = visit(theirs(on));
        let status = ActionKind::Status { icon: Icon::Clock };
        assert_eq!(kinds(&visit), [status, ActionKind::Follow { on }]);
        let label = ["Notify me when available", "Stop notifying me"][usize::from(on)];
        assert_eq!(visit.on(), label);
    }
}

#[test]
fn a_page_where_nothing_takes_focus_leaves_it_to_the_back_bar() {
    let mut library = requested("processing");
    let title = library.title.as_mut().unwrap();
    (title["overview"], title["recommendations"]) = (Value::Null, json!([]));
    let mut visit = visit(library);
    assert_eq!(visit.asked.last(), Some(&Request::FocusAbove));
    assert_eq!(visit.said.last().cloned(), None);
    assert!(visit.page.describe().contains(" focus=backbar "));
    assert_eq!(visit.key(Action::Up), Move::LeaveUp);
}

#[test]
fn a_status_alone_leaves_focus_to_the_rest_of_the_page() {
    let mut with_cards = visit(requested("processing"));
    assert_eq!(with_cards.on(), "Lantern, In your library");
    with_cards.go_to(Action::Up, "A harbor.");
    let mut library = requested("processing");
    library.title.as_mut().unwrap()["recommendations"] = json!([]);
    assert_eq!(visit(library).on(), "A harbor.");
}

// ---- Request

#[test]
fn a_request_is_sent_once_and_the_title_read_again() {
    let mut library = library();
    library.change = Box::new(|| ok(own("pending")));
    let mut visit = slow(library);
    visit.select();
    assert_eq!(visit.buttons(), ["Requesting…"]);
    assert_eq!(visit.on(), "Requesting…");
    // It takes no press while the server has not answered.
    visit.select();
    assert_eq!(visit.waiting.len(), 1);
    visit.library().own = vec![own("pending")];
    visit.answer();
    give_day(&mut visit);
    // What the server answered shows before the title is read again.
    assert_eq!(visit.buttons(), ["Requested · Pending", "Cancel request"]);
    assert_eq!(visit.on(), "Cancel request");
    visit.answer();
    assert_eq!(visit.on(), "Cancel request");
    assert_eq!(changes(&visit), [CREATE]);
    assert_eq!(reads(&visit), 2);
    assert_eq!(asked(&mut visit), []);
    assert_eq!(alert(&visit), "");
}

#[test]
fn an_ended_request_is_made_again() {
    let mut library = requested("declined");
    library.change = Box::new(|| ok(own("pending")));
    let mut visit = visit(library);
    visit.library().own = vec![own("pending")];
    visit.select();
    assert_eq!(changes(&visit), [CREATE]);
}

#[test]
fn a_refused_request_says_why_until_the_next_try() {
    let mut library = library();
    library.change = Box::new(|| problem(409, "Request limit reached"));
    let mut visit = slow(library);
    visit.select();
    visit.answer();
    assert_eq!(alert(&visit), "Request limit reached");
    assert_eq!(
        (visit.buttons(), visit.on()),
        (vec!["Request"], "Request".to_owned())
    );
    // It is an alert, not a toast, and nothing is read.
    assert_eq!(asked(&mut visit), []);
    assert_eq!(visit.waiting.len(), 0);
    visit.select();
    assert_eq!(alert(&visit), "");
    visit.library().change = Box::new(|| Reply::status(500));
    visit.answer();
    assert_eq!(alert(&visit), "Failed to submit request");
}

#[test]
fn a_request_nobody_confirmed_is_looked_up() {
    let mut library = library();
    library.change = Box::new(garbled);
    let mut visit = slow(library);
    visit.select();
    visit.answer();
    let text = "We couldn't confirm the request. Check My Requests before trying again.";
    assert_eq!(alert(&visit), text);
    assert_eq!(visit.waiting.len(), 1);
    visit.answer();
    // The title is read, and the alert stays.
    assert_eq!(alert(&visit), text);
    assert_eq!((reads(&visit), changes(&visit).len()), (2, 1));
    assert_eq!(asked(&mut visit), []);
}

#[test]
fn a_failed_read_after_a_request_is_a_toast_over_the_title() {
    let mut library = library();
    library.change = Box::new(|| ok(own("pending")));
    let mut visit = slow(library);
    visit.select();
    visit.answer();
    give_day(&mut visit);
    visit.library().title = None;
    visit.answer();
    let text = "Failed to load requests";
    assert_eq!(said(&mut visit), [toast(text, ToastKind::Info)]);
    assert_eq!(visit.screen.state, State::Content);
    assert_eq!(visit.on(), "Cancel request");
}

#[test]
fn requests_turned_off_ends_the_press() {
    let mut visit = slow(library());
    visit.library().enabled = false;
    learn(&visit, VIEWER);
    let drawings = visit.screen.drawings;
    visit.select();
    assert_eq!((visit.waiting.len(), visit.screen.drawings), (0, drawings));
    assert_eq!(asked(&mut visit), []);
}

#[test]
fn a_title_requested_meanwhile_shows_that_instead() {
    let mut library = library();
    library.change = Box::new(|| problem(409, "Full"));
    let mut visit = slow(library);
    visit.select();
    visit.answer();
    // Another page of the same viewer requested it.
    visit.library().change = Box::new(|| ok(own("pending")));
    let stop = Stop::default();
    let api = Api {
        server: &visit.server.base,
        headers: &[],
        stop: &stop,
    };
    let title = visit.page.title.as_ref().unwrap().new_request().unwrap();
    let viewer = VIEWER;
    let arguments = request_calls::CreateArguments { viewer, title };
    request_calls::create(api, &visit.memory.requests, &arguments).unwrap();
    visit.select();
    give_day(&mut visit);
    assert_eq!(visit.buttons(), ["Requested · Pending", "Cancel request"]);
    assert_eq!((alert(&visit), visit.waiting.len()), ("", 0));
}

// ---- Cancel

#[test]
fn a_cancellation_needs_no_question() {
    let mut library = requested("pending");
    library.change = Box::new(|| ok(own("cancelled")));
    let mut visit = slow(library);
    visit.select();
    assert_eq!(visit.buttons(), ["Requested · Pending", "Cancel request"]);
    assert_eq!(visit.on(), "Cancel request");
    visit.select();
    assert_eq!(visit.waiting.len(), 1);
    visit.library().own = Vec::new();
    visit.answer();
    visit.answer();
    assert_eq!(changes(&visit), [CANCEL]);
    assert_eq!(reads(&visit), 2);
    assert_eq!(visit.on(), "Request");
    // Nothing was asked, and nothing is said of it.
    assert_eq!(said(&mut visit), []);
    assert_eq!(alert(&visit), "");
}

#[test]
fn a_cancellation_that_failed_says_so_and_can_be_tried_again() {
    let mut library = requested("pending");
    library.change = Box::new(|| Reply::status(500));
    let mut visit = slow(library);
    visit.select();
    visit.answer();
    assert_eq!(alert(&visit), "Couldn't cancel the request");
    assert_eq!(
        (visit.waiting.len(), visit.on()),
        (0, "Cancel request".to_owned())
    );
    visit.select();
    assert_eq!((alert(&visit), visit.waiting.len()), ("", 1));
}

#[test]
fn a_cancellation_nobody_confirmed_is_looked_up() {
    let mut library = requested("pending");
    library.change = Box::new(garbled);
    let mut visit = slow(library);
    visit.select();
    visit.answer();
    let text = "We couldn't confirm the cancellation. Refresh your requests to check it.";
    assert_eq!(alert(&visit), text);
    // It isn't offered twice.
    assert_eq!(visit.buttons(), ["Requested · Pending"]);
    visit.answer();
    assert_eq!((alert(&visit), reads(&visit)), (text, 2));
}

// ---- Follow

#[test]
fn a_follow_changes_its_button_and_says_so() {
    let mut visit = slow(theirs(false));
    for (method, answer, label, text) in [
        (
            FOLLOW,
            (|| ok(json!({ "state": "pending", "reason": "already_requested", "following": true })))
                as fn() -> Reply,
            "Stop notifying me",
            "We'll let you know when it's available",
        ),
        (
            UNFOLLOW,
            || ok(json!({ "state": "pending", "reason": "already_requested", "following": false })),
            "Notify me when available",
            "Notification turned off",
        ),
    ] {
        visit.library().change = Box::new(answer);
        visit.select();
        // The button changes with the answer; a second press asks for nothing.
        assert_ne!(visit.on(), label);
        visit.select();
        assert_eq!(visit.waiting.len(), 1);
        visit.answer();
        assert_eq!(visit.on(), label);
        assert_eq!(asked(&mut visit), [toast(text, ToastKind::Done)]);
        assert_eq!(changes(&visit).last().map(String::as_str), Some(method));
    }
    // The title isn't read again.
    assert_eq!((reads(&visit), visit.waiting.len()), (1, 0));
}

#[test]
fn a_follow_that_failed_says_so_and_changes_nothing() {
    for answer in [|| Reply::status(500), garbled] {
        let mut library = theirs(false);
        library.change = Box::new(answer);
        let mut visit = slow(library);
        visit.select();
        visit.answer();
        assert_eq!(alert(&visit), "Failed to update notification");
        assert_eq!(visit.on(), "Notify me when available");
        assert_eq!((asked(&mut visit), visit.waiting.len()), (Vec::new(), 0));
        // The next press ends the alert.
        visit.select();
        assert_eq!(alert(&visit), "");
    }
}

#[test]
fn a_follow_that_wasnt_sent_says_nothing() {
    let mut visit = slow(theirs(false));
    visit.select();
    visit.library().enabled = false;
    learn(&visit, VIEWER);
    visit.answer();
    assert_eq!((alert(&visit), changes(&visit).len()), ("", 0));
    assert_eq!(asked(&mut visit), []);
}

// ---- Two at once, and answers that come late

#[test]
fn a_change_ends_while_the_title_is_read() {
    let mut library = library();
    library.change = Box::new(|| ok(own("pending")));
    let mut visit = slow(library);
    visit.select();
    visit.library().own = vec![own("pending")];
    visit.answer();
    give_day(&mut visit);
    // The read is on its way when the viewer takes the request back.
    visit.library().change = Box::new(|| problem(409, "Too late"));
    visit.select();
    assert_eq!(visit.waiting.len(), 2);
    visit.answer();
    visit.answer();
    assert_eq!(alert(&visit), "Too late");
}

#[test]
fn an_answer_after_the_page_was_left_shows_nothing() {
    let mut library = library();
    library.change = Box::new(|| problem(409, "Request limit reached"));
    let mut visit = slow(library);
    visit.select();
    visit.leave();
    // It was sent: it isn't stopped with the page.
    assert_eq!(visit.waiting.len(), 1);
    visit.enter();
    visit.answer();
    visit.answer();
    assert_eq!(changes(&visit), [CREATE]);
    assert_eq!((alert(&visit), visit.buttons()), ("", vec!["Request"]));
    // A new press counts, and its answer too.
    asked(&mut visit);
    visit.select();
    visit.answer();
    assert_eq!(alert(&visit), "Request limit reached");
}

#[test]
fn what_a_late_answer_changed_shows_with_the_next_read() {
    let mut library = library();
    library.change = Box::new(|| ok(own("pending")));
    let mut visit = slow(library);
    visit.select();
    visit.library().own = vec![own("pending")];
    visit.leave();
    visit.answer();
    assert_eq!(asked(&mut visit), []);
    visit.enter();
    visit.answer();
    give_day(&mut visit);
    assert_eq!(visit.buttons(), ["Requested · Pending", "Cancel request"]);
}

#[test]
fn another_viewer_hears_nothing_of_a_change() {
    let mut library = theirs(false);
    library.change = Box::new(|| ok(json!({ "state": "pending", "following": true })));
    let mut visit = slow(library);
    visit.select();
    learn(&visit, VIEWER + 1);
    visit.answer();
    assert_eq!((asked(&mut visit), visit.waiting.len()), (Vec::new(), 0));
    assert_eq!(alert(&visit), "");
}

// ---- An answer moves focus only within the row (PM-Req-3)

/// The three buttons that change something, each with an answer that rebuilds the row.
fn pressed() -> Vec<Visit> {
    let mut asks = library();
    asks.change = Box::new(|| ok(own("pending")));
    let mut cancels = requested("pending");
    cancels.change = Box::new(|| ok(own("cancelled")));
    let mut follows = theirs(false);
    follows.change = Box::new(|| {
        ok(json!({ "state": "pending", "reason": "already_requested", "following": true }))
    });
    let mut visits = Vec::new();
    for (library, own_after) in [
        (asks, vec![own("pending")]),
        (cancels, Vec::new()),
        (follows, Vec::new()),
    ] {
        let mut visit = slow(library);
        visit.library().own = own_after;
        visit.select();
        visits.push(visit);
    }
    visits
}

/// The change is answered, and the title that is read after it.
fn answer_all(visit: &mut Visit) {
    while !visit.waiting.is_empty() {
        visit.answer();
        give_day(visit);
    }
}

#[test]
fn an_answer_leaves_focus_where_the_viewer_went() {
    for (direction, place) in [
        (Action::Up, "A harbor."),
        (Action::Down, "Lantern, In your library"),
    ] {
        for mut visit in pressed() {
            visit.go_to(direction, place);
            answer_all(&mut visit);
            assert_eq!(visit.on(), place);
        }
    }
}

/// The back bar has the host's focus: the page hears that it is gone, and Down brings it back to where it was.
#[test]
fn an_answer_while_the_back_bar_has_focus_asks_for_none() {
    for mut visit in pressed() {
        visit.go_to(Action::Up, "A harbor.");
        assert_eq!(visit.key(Action::Up), Move::LeaveUp);
        visit.step(Event::HostFocus(false));
        asked(&mut visit);
        answer_all(&mut visit);
        assert!(!asked(&mut visit).contains(&Request::FocusAbove));
        assert_eq!(visit.on(), "A harbor.");
    }
}
