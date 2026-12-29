//! Select, the questions and the changes.

use bale_core::http_request::Failure;
use ui::card_press::CardPress;

use super::*;
use crate::host::Button;

const CANCEL: &str = "Cancel Request";
const REMOVE: &str = "Remove request";

/// What is asked first about the card with focus: its text and the button that does it.
fn question(visit: &mut Visit) -> Option<(String, &'static str)> {
    let asked = asked(visit).pop()?;
    let Request::Question {
        text,
        confirm,
        other: "Close",
        first: Button::Other,
        ..
    } = &asked
    else {
        panic!("{asked:?}");
    };
    let question = (text.clone(), *confirm);
    visit.asked.push(asked);
    Some(question)
}

/// Asks about the card by a long press.
fn hold(visit: &mut Visit) {
    asked(visit);
    visit.hold_card();
}

/// Confirms the cancellation of the first request.
fn cancel(visit: &mut Visit) {
    visit.focus_card(0, 0, 0);
    hold(visit);
    visit.answer_question(Told::Confirmed);
    visit.asked.remove(0);
}

/// Confirms the removal of the second request, twice.
fn remove(visit: &mut Visit) {
    visit.focus_card(0, 1, 1);
    hold(visit);
    visit.answer_question(Told::Confirmed);
    visit.answer_question(Told::Confirmed);
    visit.asked.drain(..2);
}

// ---- Select

#[test]
fn a_short_press_opens_the_title_of_the_library() {
    let mut visit = visit(library());
    visit.focus_card(1, 2, 2);
    asked(&mut visit);
    visit.select();
    let title = Request::Title {
        content_id: "lib".to_owned(),
        kind: None,
        library: None,
    };
    assert_eq!(asked(&mut visit), [title]);
    // The page is on its way: a second press opens nothing, and the place stays.
    visit.select();
    assert_eq!(asked(&mut visit), []);
    visit.focus_card(1, 0, 0);
    visit.come_back();
    assert_eq!(visit.on(), Focus::Card(1, 2));
    asked(&mut visit);
    visit.select();
    assert_eq!(asked(&mut visit).len(), 1);
}

#[test]
fn a_short_press_opens_the_request_page_of_another_title() {
    let mut visit = visit(library());
    for (row, column, tmdb_id) in [(1, 1, 2), (0, 0, 7)] {
        visit.focus_card(row, column, 0);
        asked(&mut visit);
        visit.select();
        let title = Request::RequestTitle {
            media_type: "movie".to_owned(),
            tmdb_id,
        };
        assert_eq!(asked(&mut visit), [title]);
        visit.come_back();
    }
}

#[test]
fn a_title_of_a_type_without_a_page_says_so() {
    let mut library = library();
    let mut book = movie(1);
    book["media_type"] = json!("audiobook");
    library.shelves[0].1[0] = book;
    let mut visit = visit(library);
    visit.focus_card(1, 0, 0);
    asked(&mut visit);
    let text = "Request details for this media type are not available on TV yet";
    for _ in 0..2 {
        visit.select();
        assert_eq!(asked(&mut visit), [toast(text, ToastKind::Info)]);
    }
}

#[test]
fn a_press_is_held_after_half_a_second() {
    let mut visit = visit(library());
    let event = landing_content::Event::Press(CardPress::Down);
    let steps = visit.page.step(page::Event::Drawn { event, place: 0 });
    let [Step::Wait { after, .. }] = &steps[..] else {
        panic!("a timer");
    };
    assert_eq!(after.as_millis(), 500);
}

#[test]
fn a_held_press_asks_and_its_release_opens_nothing() {
    let mut visit = visit(library());
    visit.focus_card(0, 0, 0);
    hold(&mut visit);
    assert!(question(&mut visit).is_some());
    asked(&mut visit);
    visit.press_card(CardPress::Up);
    assert_eq!(asked(&mut visit), []);
    // Nor when there is nothing to ask.
    visit.focus_card(1, 0, 0);
    hold(&mut visit);
    visit.press_card(CardPress::Up);
    assert_eq!(asked(&mut visit), []);
}

#[test]
fn a_press_that_ends_on_another_card_does_nothing() {
    let mut visit = visit(library());
    asked(&mut visit);
    visit.press_card(CardPress::Down);
    visit.focus_card(1, 0, 0);
    visit.press_card(CardPress::Up);
    visit.focus_card(0, 0, 0);
    visit.press_card(CardPress::Down);
    visit.focus_card(0, 1, 1);
    visit.time_up();
    visit.press_card(CardPress::Up);
    assert_eq!(asked(&mut visit), []);
}

#[test]
fn a_direction_ends_the_press_even_where_focus_cant_move() {
    let mut visit = visit(library());
    asked(&mut visit);
    visit.press_card(CardPress::Down);
    visit.press_card(CardPress::Off);
    visit.time_up();
    visit.press_card(CardPress::Up);
    assert_eq!(asked(&mut visit), []);
}

#[test]
fn a_press_ends_when_focus_leaves_the_page() {
    let mut visit = visit(library());
    asked(&mut visit);
    visit.press_card(CardPress::Down);
    visit.step(page::Event::HostFocus(false));
    visit.time_up();
    assert_eq!(asked(&mut visit), []);
}

#[test]
fn a_press_stays_with_its_card_when_the_list_is_read_meanwhile() {
    let mut visit = visit(library());
    visit.focus_card(0, 0, 0);
    visit.leave();
    visit.is_slow = true;
    visit.enter();
    visit.press_card(CardPress::Down);
    visit.library().own.as_mut().unwrap().push(newer("c"));
    visit.answer();
    assert_eq!(visit.on(), Focus::Card(0, 1));
    asked(&mut visit);
    visit.time_up();
    assert!(question(&mut visit).is_some());
}

#[test]
fn menu_asks_at_once() {
    let mut visit = visit(library());
    asked(&mut visit);
    visit.press_card(CardPress::Menu);
    assert_eq!(
        question(&mut visit),
        Some(("Waiting for approval".to_owned(), CANCEL))
    );
}

// ---- The questions

#[test]
fn a_waiting_request_can_be_cancelled_and_a_failed_one_removed() {
    let mut library = library();
    library.own = Some(vec![
        own("pending", "pending", "active"),
        own("processing", "processing", "active"),
        own("failed", "failed", "failed"),
        own("declined", "declined", "declined"),
        own("available", "available", "active"),
    ]);
    let mut visit = visit(library);
    let mut offered = Vec::new();
    for column in 0..5 {
        visit.focus_card(0, column, 0);
        hold(&mut visit);
        offered.push(question(&mut visit).map(|(_, confirm)| confirm));
        if offered.last() != Some(&None) {
            visit.answer_question(Told::Dismissed);
        }
    }
    assert_eq!(offered, [Some(CANCEL), None, Some(REMOVE), None, None]);
    // A title of a shelf is nobody's request.
    visit.focus_card(1, 0, 0);
    hold(&mut visit);
    assert_eq!(question(&mut visit), None);
}

#[test]
fn the_question_names_the_title_and_starts_on_the_safe_button() {
    let mut visit = visit(library());
    visit.focus_card(0, 0, 0);
    hold(&mut visit);
    let question = Request::Question {
        title: "Own a".to_owned(),
        text: "Waiting for approval".to_owned(),
        scrolls: false,
        alternative: None,
        confirm: CANCEL,
        other: "Close",
        first: Button::Other,
    };
    assert_eq!(asked(&mut visit), [question]);
    assert!(visit.page.describe().ends_with("focus=0/0 question=cancel"));
}

#[test]
fn a_question_that_is_dismissed_changes_nothing() {
    for column in 0..2 {
        let mut visit = visit(library());
        visit.focus_card(0, column, 0);
        let before = visit.server.requests().len();
        hold(&mut visit);
        visit.answer_question(Told::Dismissed);
        // An answer to no question.
        visit.told(Told::Confirmed);
        assert_eq!(visit.asked.len(), 1);
        assert_eq!(visit.server.requests().len(), before);
        assert_eq!(visit.on(), Focus::Card(0, column));
        // The card opens again.
        asked(&mut visit);
        visit.select();
        assert_eq!(asked(&mut visit).len(), 1);
    }
}

#[test]
fn a_removal_is_asked_twice() {
    let mut visit = visit(library());
    visit.focus_card(0, 1, 1);
    let before = visit.server.requests().len();
    hold(&mut visit);
    visit.answer_question(Told::Confirmed);
    let second = Request::Question {
        title: "Remove this request?".to_owned(),
        text: "Your failed request for \"Own b\" will be deleted. You can request the title again later.".to_owned(),
        scrolls: false,
        alternative: None,
        confirm: REMOVE,
        other: "Keep request",
        first: Button::Other,
    };
    assert_eq!(visit.asked.last(), Some(&second));
    visit.answer_question(Told::Dismissed);
    assert_eq!(visit.server.requests().len(), before);
}

#[test]
fn a_request_that_can_no_longer_be_cancelled_is_left_alone() {
    let mut visit = visit(library());
    visit.focus_card(0, 0, 0);
    hold(&mut visit);
    // The list is read again while the question is open, and says that it is under way.
    visit.library().own.as_mut().unwrap()[0] = own("a", "processing", "active");
    visit.told(Told::Reenter { fallback: false });
    let before = visit.server.requests().len();
    visit.told(Told::Confirmed);
    assert_eq!(visit.server.requests().len(), before);
}

// ---- Cancel

#[test]
fn a_cancelled_request_is_sent_once_and_the_list_read_again() {
    let mut visit = visit(library());
    let mut seen = 0;
    sent(&visit, &mut seen);
    visit.library().own.as_mut().unwrap().remove(0);
    cancel(&mut visit);
    let mut expected = READS.to_vec();
    expected.push("POST /api/v2/requests/a/cancel");
    assert_eq!(sent(&visit, &mut seen), expected);
    // It says nothing: the row shows it.
    assert_eq!(asked(&mut visit), [Request::FocusPage]);
    assert_eq!(visit.card(), "Own b");
}

#[test]
fn a_cancellation_that_failed_says_why_before_the_list_is_read() {
    let unconfirmed = "We couldn't confirm the cancellation. Refresh your requests to check it.";
    for (change, text) in [
        (
            (|| Reply::status(500)) as fn() -> Reply,
            "Couldn't cancel the request",
        ),
        (|| problem(409, "urn:x:conflict", "Too late"), "Too late"),
        (|| Reply::status(502), unconfirmed),
        (|| Reply::ok(b"{}".to_vec()), unconfirmed),
    ] {
        let mut library = library();
        library.change = change;
        let mut visit = visit(library);
        cancel(&mut visit);
        assert_eq!(
            asked(&mut visit),
            [toast(text, ToastKind::Info), Request::FocusPage]
        );
        assert_reads(&visit, 2);
        let changes = visit.server.requests().into_iter();
        assert_eq!(changes.filter(|sent| sent.method == "POST").count(), 1);
        assert_eq!(visit.on(), Focus::Card(0, 0));
    }
}

#[test]
fn a_cancellation_that_nobody_confirmed_isnt_offered_again() {
    let mut library = library();
    library.change = || Reply::status(502);
    let mut visit = visit(library);
    cancel(&mut visit);
    hold(&mut visit);
    assert_eq!(question(&mut visit), None);
}

/// An answer to Cancel or Remove, and what it says.
type Ending = (fn(&mut Visit), fn() -> Reply, Vec<Request>);

fn endings() -> [Ending; 4] {
    let info = |text| vec![toast(text, ToastKind::Info)];
    [
        (cancel, library().change, Vec::new()),
        (
            cancel,
            || Reply::status(500),
            info("Couldn't cancel the request"),
        ),
        (
            remove,
            || Reply::status(204),
            vec![toast("Request removed", ToastKind::Done)],
        ),
        (
            remove,
            || Reply::status(500),
            info("Couldn't remove the request"),
        ),
    ]
}

/// PM-Req-3, for this page too. The viewer goes there while the change is on its way, or the list after it.
#[test]
fn an_answer_leaves_focus_in_the_top_bar() {
    for (press, change, said) in endings() {
        for goes_first in [true, false] {
            let mut library = library();
            library.change = change;
            let mut visit = visit(library);
            visit.is_slow = true;
            press(&mut visit);
            if goes_first {
                visit.step(page::Event::HostFocus(false));
            }
            visit.answer();
            if !goes_first {
                visit.step(page::Event::HostFocus(false));
            }
            visit.answer();
            assert_eq!(asked(&mut visit), said);
        }
    }
}

#[test]
fn an_answer_takes_focus_again_on_the_page() {
    for (press, change, said) in endings() {
        let mut library = library();
        library.change = change;
        let mut visit = visit(library);
        press(&mut visit);
        let mut asked = asked(&mut visit);
        asked.retain(|request| !said.contains(request));
        assert_eq!(asked, [Request::FocusPage]);
    }
}

/// Down from the bar lands on something that is there, though the card went meanwhile.
#[test]
fn a_card_that_went_while_the_viewer_was_in_the_top_bar_leaves_its_place_to_another() {
    let next_one = |library: &mut Library| _ = library.own.as_mut().unwrap().remove(0);
    let next_row = |library: &mut Library| library.own = Some(Vec::new());
    let nothing = |library: &mut Library| {
        library.own = Some(Vec::new());
        library.shelves.clear();
    };
    for (goes, card) in [
        (next_one as fn(&mut Library), Some("Own b")),
        (next_row, Some("Movie 1")),
        (nothing, None),
    ] {
        let mut visit = visit(library());
        visit.is_slow = true;
        cancel(&mut visit);
        visit.step(page::Event::HostFocus(false));
        goes(&mut visit.library());
        visit.answer();
        visit.answer();
        assert_eq!(asked(&mut visit), []);
        visit.step(page::Event::HostFocus(true));
        match card {
            Some(card) => assert_eq!((visit.on(), visit.card()), (Focus::Card(0, 0), card)),
            None => assert!(matches!(visit.screen.state, State::Empty { .. })),
        }
    }
}

// ---- Remove

#[test]
fn a_removed_request_is_said_once_the_list_is_read() {
    let mut library = library();
    library.change = || Reply::status(204);
    let mut visit = visit(library);
    let mut seen = 0;
    sent(&visit, &mut seen);
    visit.library().own.as_mut().unwrap().pop();
    visit.is_slow = true;
    remove(&mut visit);
    visit.answer();
    assert_eq!(asked(&mut visit), []);
    visit.answer();
    assert_eq!(
        asked(&mut visit),
        [
            Request::FocusPage,
            toast("Request removed", ToastKind::Done)
        ]
    );
    let mut expected = vec!["DELETE /api/v2/requests/b"];
    expected.extend(READS);
    assert_eq!(sent(&visit, &mut seen), expected);
    assert_eq!(visit.on(), Focus::Card(0, 0));
}

/// What a removal says that ends with `change`; `is_listed`: the list still has the request afterwards.
fn removal(change: fn() -> Reply, is_listed: bool) -> Vec<Request> {
    let mut library = library();
    library.change = change;
    let mut visit = visit(library);
    if !is_listed {
        visit.library().own.as_mut().unwrap().pop();
    }
    remove(&mut visit);
    assert_reads(&visit, 2);
    let mut asked = asked(&mut visit);
    assert_eq!(asked.remove(0), Request::FocusPage);
    asked
}

#[test]
fn a_request_that_was_gone_already_is_not_mentioned() {
    assert_eq!(removal(|| Reply::status(404), false), []);
}

#[test]
fn a_removal_that_failed_says_why() {
    let changed = "This request changed since the list loaded, so it wasn't removed.";
    for (change, text) in [
        (
            (|| problem(409, "urn:x:conflict", "Detail")) as fn() -> Reply,
            changed,
        ),
        (|| Reply::status(500), "Couldn't remove the request"),
        (
            || problem(403, "urn:x:capability_disabled", "Detail"),
            "Requests are turned off",
        ),
    ] {
        assert_eq!(removal(change, true), [toast(text, ToastKind::Info)]);
    }
}

#[test]
fn a_removal_that_nobody_confirmed_is_one_when_the_list_doesnt_have_it() {
    let unsure = || Reply::status(504);
    let text = "We couldn't confirm the removal. Refresh your requests to check it.";
    assert_eq!(removal(unsure, true), [toast(text, ToastKind::Info)]);
    let removed = toast("Request removed", ToastKind::Done);
    assert_eq!(removal(unsure, false), [removed]);
}

#[test]
fn a_removal_is_said_after_a_list_that_couldnt_be_read() {
    let mut library = library();
    library.change = || Reply::status(204);
    let mut visit = visit(library);
    visit.library().own = None;
    remove(&mut visit);
    assert_eq!(
        asked(&mut visit),
        [
            toast("Failed to load requests", ToastKind::Info),
            Request::FocusPage,
            toast("Request removed", ToastKind::Done),
        ]
    );
}

#[test]
fn a_removal_is_said_when_another_read_takes_the_place_of_its_own() {
    let mut library = library();
    library.change = || Reply::status(204);
    let mut visit = visit(library);
    visit.is_slow = true;
    remove(&mut visit);
    visit.answer();
    visit.told(Told::Reenter { fallback: false });
    let removed = toast("Request removed", ToastKind::Done);
    assert_eq!(asked(&mut visit), [removed]);
}

// ---- Answers that come late

#[test]
fn a_change_goes_on_without_the_page_and_says_nothing() {
    for change in [cancel, remove] {
        let mut visit = visit(library());
        visit.is_slow = true;
        change(&mut visit);
        visit.leave();
        assert_eq!(visit.waiting.len(), 1);
        asked(&mut visit);
        visit.answer();
        assert_eq!(asked(&mut visit), []);
        assert_reads(&visit, 1);
        let requests = visit.server.requests();
        assert_ne!(
            requests.last().map(|sent| sent.method.as_str()),
            Some("GET")
        );
    }
}

#[test]
fn a_change_is_said_to_a_viewer_who_came_back() {
    let mut library = library();
    library.change = || Reply::status(500);
    let mut visit = visit(library);
    visit.is_slow = true;
    cancel(&mut visit);
    visit.leave();
    visit.enter();
    asked(&mut visit);
    visit.answer();
    let text = "Couldn't cancel the request";
    assert_eq!(asked(&mut visit), [toast(text, ToastKind::Info)]);
}

#[test]
fn another_viewer_hears_nothing_of_a_change() {
    for change in [cancel, remove] {
        let mut visit = visit(library());
        visit.is_slow = true;
        change(&mut visit);
        learn(&visit, VIEWER + 1);
        visit.answer();
        assert_eq!(asked(&mut visit), []);
        assert_eq!(visit.waiting.len(), 0);
        assert_reads(&visit, 1);
    }
}

#[test]
fn a_change_the_network_lost_is_not_confirmed() {
    let mut visit = visit(library());
    visit.is_slow = true;
    cancel(&mut visit);
    visit.fail(ApiError::NoAnswer(Failure::Lost));
    let text = "We couldn't confirm the cancellation. Refresh your requests to check it.";
    assert_eq!(asked(&mut visit), [toast(text, ToastKind::Info)]);
}

// ---- The sample page

#[test]
fn the_sample_page_sends_nothing_and_says_so() {
    let mut start = start();
    start.is_sample = true;
    let mut visit = Visit::of(RequestsPage::new(start), library());
    visit.enter();
    assert_eq!(visit.rows()[0].0, "My Requests");
    assert_eq!(visit.rows()[1].0, "Trending");
    asked(&mut visit);
    let nothing_sent = || toast("Sample page: nothing was sent", ToastKind::Info);
    visit.select();
    assert_eq!(asked(&mut visit), [nothing_sent()]);
    visit.show_hero();
    cancel(&mut visit);
    assert_eq!(asked(&mut visit), [nothing_sent()]);
    visit.focus_card(0, 2, 2);
    hold(&mut visit);
    visit.answer_question(Told::Confirmed);
    visit.answer_question(Told::Confirmed);
    assert_eq!(asked(&mut visit).last(), Some(&nothing_sent()));
    assert_eq!(visit.server.requests().len(), 0);
    assert!(visit.page.describe().ends_with(" sample"));
}
