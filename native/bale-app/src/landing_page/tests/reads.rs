//! What the page shows of an answer, and when it reads again.

use bale_core::http_request::Failure;

use super::*;

const INCOMPLETE: &str =
    "Some shelves could not be fully loaded for this media type. Retry or open Browse.";

fn error(message: &str) -> State {
    State::Error {
        message: message.into(),
        button: "Retry".into(),
    }
}

fn warning(text: Option<&str>, can_reach: bool) -> Request {
    Request::Warning {
        text: text.map(str::to_owned),
        can_reach,
    }
}

#[test]
fn the_skeleton_stays_until_the_rows_are_here() {
    for (feed, title) in feeds().into_iter().zip(["Movies", "For You"]) {
        let mut visit = Visit::of(LandingPage::new(feed), library());
        visit.is_slow = true;
        visit.enter();
        let title = Request::Page {
            title: title.into(),
        };
        assert_eq!(visit.asked, [title]);
        assert_eq!(visit.screen.state, State::Loading);
        assert!(visit.page.describe().contains("state=loading rows=0"));
        visit.answer();
        assert_eq!(visit.screen.state, State::Content);
        assert_eq!(visit.rows().len(), 3);
        assert_eq!((visit.on(), visit.reads()), (Focus::Card(0, 0), 1));
        assert!(visit.page.describe().contains("state=content rows=3"));
    }
}

#[test]
fn an_empty_library_says_so_and_for_you_offers_the_watchlist() {
    let empty = |heading: &str, hint: &str| State::Empty {
        heading: heading.into(),
        hint: hint.into(),
        button: None,
    };
    let library = || Library {
        rows: Some(Vec::new()),
        ..library()
    };
    let mut recommended = visit(recommended(None), library());
    assert_eq!(recommended.screen.state, empty("Movies is empty.", ""));
    assert_eq!(recommended.new_requests(), []);
    let mut for_you = visit(Feed::ForYou, library());
    let hint = "Watch a few titles and check back.";
    assert_eq!(for_you.screen.state, empty("No recommendations yet", hint));
    assert_eq!(for_you.new_requests(), [Request::OfferWatchlist]);
    assert_eq!(for_you.on(), Focus::Nothing);
}

#[test]
fn a_feed_that_cannot_be_read_offers_to_retry() {
    for feed in feeds() {
        let mut visit = visit(
            feed,
            Library {
                rows: None,
                ..library()
            },
        );
        assert_eq!(visit.screen.state, error("Couldn't load this page."));
        // Only an answer can say that there is nothing to recommend.
        assert_eq!(visit.new_requests(), []);
        visit.library().rows = library().rows;
        visit.is_slow = true;
        visit.button();
        assert_eq!(visit.screen.state, State::Loading);
        visit.answer();
        assert_eq!(visit.screen.state, State::Content);
        assert_eq!(visit.on(), Focus::Card(0, 0));
    }
}

#[test]
fn a_failure_is_said_in_the_viewers_words() {
    for feed in feeds() {
        let mut visit = Visit::of(LandingPage::new(feed), library());
        visit.is_slow = true;
        visit.enter();
        visit.fail(ApiError::NoAnswer(Failure::Timeout));
        let message = "Network error. Check your connection.";
        assert_eq!(visit.screen.state, error(message));
    }
}

#[test]
fn a_return_reads_a_library_and_for_you_again_behind_their_rows() {
    for feed in feeds() {
        let mut visit = visit(feed, library());
        visit.leave();
        visit.is_slow = true;
        visit.enter();
        // The rows are there before the answer.
        assert_eq!(visit.screen.state, State::Content);
        assert_eq!(visit.screen.drawings, 1);
        assert_eq!(visit.waiting.len(), 1);
        visit.answer();
        // The same rows are not drawn again.
        assert_eq!((visit.reads(), visit.screen.drawings), (2, 1));
    }
}

/// RT-4: focus follows the card, not the column.
#[test]
fn rows_that_changed_meanwhile_come_with_focus_on_the_same_card() {
    for feed in feeds() {
        let before = vec![row("new", vec![film("a"), film("b")])];
        let library = Library {
            rows: Some(before),
            ..library()
        };
        let mut visit = visit(feed, library);
        visit.focus_card(0, 1, 1);
        visit.leave();
        visit.library().rows = Some(vec![row("new", vec![film("z"), film("a"), film("b")])]);
        visit.is_slow = true;
        visit.enter();
        assert_eq!(visit.rows()[0].1[..2], ["a", "b"]);
        assert_eq!(visit.on(), Focus::Card(0, 1));
        visit.answer();
        assert_eq!(visit.rows()[0].1[..3], ["z", "a", "b"]);
        assert_eq!(visit.on(), Focus::Card(0, 2));
    }
}

#[test]
fn a_return_to_for_you_that_cannot_read_it_keeps_its_rows_without_a_word() {
    let mut visit = visit(Feed::ForYou, library());
    visit.leave();
    visit.is_slow = true;
    visit.enter();
    visit.new_requests();
    visit.fail(ApiError::NoAnswer(Failure::Lost));
    assert_eq!(visit.screen.state, State::Content);
    assert_eq!(visit.rows().len(), 3);
    assert_eq!(visit.new_requests(), []);
}

#[test]
fn a_return_without_rows_starts_again() {
    for feed in feeds() {
        let mut visit = visit(
            feed,
            Library {
                rows: Some(Vec::new()),
                ..library()
            },
        );
        visit.leave();
        visit.library().rows = library().rows;
        visit.is_slow = true;
        visit.enter();
        assert_eq!(visit.screen.state, State::Loading);
        visit.answer();
        assert_eq!(visit.rows().len(), 3);
    }
}

#[test]
fn a_first_read_that_ends_with_the_visit_is_made_again() {
    for feed in feeds() {
        let mut visit = Visit::of(LandingPage::new(feed), library());
        visit.is_slow = true;
        visit.enter();
        visit.leave();
        assert!(visit.waiting.is_empty());
        visit.enter();
        visit.answer();
        assert_eq!(visit.rows().len(), 3);
    }
}

#[test]
fn rows_that_changed_are_drawn_and_the_same_are_not() {
    let mut visit = visit(recommended(None), library());
    visit.told(Told::WarningRetry);
    assert_eq!((visit.reads(), visit.screen.drawings), (2, 1));
    visit.library().rows = Some(vec![row("new", vec![film("z")])]);
    visit.told(Told::WarningRetry);
    assert_eq!((visit.reads(), visit.screen.drawings), (3, 2));
    assert_eq!(visit.rows()[0].0, "Row new");
}

#[test]
fn the_first_badges_are_drawn_at_once_and_others_with_the_next_answer() {
    let mut visit = visit(recommended(None), library());
    let mut look = Look {
        ratings: vec!["imdb".into()],
        ..Look::default()
    };
    visit.told(Told::Look(Box::new(look.clone())));
    assert_eq!(visit.screen.drawings, 1, "no badges yet");
    look.badges = Some(crate::cards::tests::preferences());
    visit.told(Told::Look(Box::new(look.clone())));
    assert_eq!(visit.screen.drawings, 2);
    look.badges.as_mut().unwrap().enabled = false;
    visit.told(Told::Look(Box::new(look)));
    assert_eq!(visit.screen.drawings, 2);
    visit.told(Told::WarningRetry);
    assert_eq!(visit.screen.drawings, 3);
}

#[test]
fn the_first_badges_wait_for_rows_to_be_drawn_on() {
    let mut visit = Visit::of(LandingPage::new(recommended(None)), library());
    visit.is_slow = true;
    visit.enter();
    let look = Look {
        badges: Some(crate::cards::tests::preferences()),
        ..Look::default()
    };
    visit.told(Told::Look(Box::new(look)));
    assert_eq!(visit.screen.drawings, 0);
    visit.answer();
    assert_eq!(visit.screen.drawings, 1);
}

#[test]
fn nothing_is_drawn_on_a_page_that_is_covered() {
    let mut visit = visit(recommended(None), library());
    visit.leave();
    let look = Look {
        badges: Some(crate::cards::tests::preferences()),
        ..Look::default()
    };
    visit.told(Told::Look(Box::new(look)));
    assert_eq!(visit.screen.drawings, 1);
}

/// A library of films and series whose page shows series alone: a row that lacks some can't be filled again.
fn half_filled(items: Vec<Value>) -> Library {
    Library {
        rows: Some(vec![row("mixed", items)]),
        ..library()
    }
}

fn show(id: &str) -> Value {
    json!({ "content_id": id, "type": "series", "title": id })
}

#[test]
fn a_library_that_is_partly_filled_stays_with_a_warning() {
    let text = Some(INCOMPLETE);
    let shelves = half_filled(vec![show("s"), film("a")]);
    let mut visit = visit(recommended(Some("series")), shelves);
    assert_eq!(visit.screen.state, State::Content);
    // Focus comes to the last row, the only one, right after.
    let warnings = visit.new_requests();
    assert_eq!(warnings, [warning(text, false), warning(text, true)]);

    // It is there again after a return, and goes with Retry.
    visit.leave();
    visit.is_slow = true;
    visit.enter();
    let warnings = visit.new_requests();
    assert_eq!(warnings, [warning(text, false), warning(text, true)]);
    visit.answer();
    assert_eq!(visit.new_requests(), []);
    visit.told(Told::WarningRetry);
    assert_eq!(visit.new_requests(), [warning(None, false)]);
    visit.answer();
    assert_eq!(visit.new_requests(), [warning(text, true)]);
}

#[test]
fn a_library_that_is_partly_filled_and_has_nothing_is_not_empty() {
    let shelves = half_filled(vec![film("a")]);
    let mut visit = visit(recommended(Some("series")), shelves);
    assert_eq!(visit.screen.state, error(INCOMPLETE));
    assert_eq!(visit.new_requests(), []);
}

#[test]
fn down_reaches_the_warning_from_the_last_row_alone() {
    let mut shelves = half_filled(vec![show("s"), film("a")]);
    let rows = shelves.rows.as_mut().unwrap();
    rows.push(row("more", vec![show("t"), film("b")]));
    let mut visit = visit(recommended(Some("series")), shelves);
    visit.asked.clear();
    let text = Some(INCOMPLETE);
    visit.focus_card(1, 0, 0);
    assert_eq!(visit.new_requests(), [warning(text, true)]);
    visit.focus_card(0, 0, 0);
    assert_eq!(visit.new_requests(), [warning(text, false)]);
}

#[test]
fn a_library_with_rows_warns_of_a_failure_and_for_you_keeps_still() {
    for (feed, warnings) in feeds().into_iter().zip([1, 0]) {
        let mut visit = visit(feed, library());
        visit.library().rows = None;
        visit.told(Told::WarningRetry);
        assert_eq!(visit.screen.state, State::Content);
        let text = Some("Couldn't load this page.");
        let shown = visit.new_requests();
        assert_eq!(
            shown,
            Vec::from_iter((0..warnings).map(|_| warning(text, false)))
        );
        // An answer takes the warning away.
        visit.library().rows = library().rows;
        visit.told(Told::WarningRetry);
        let gone = visit.new_requests();
        assert_eq!(
            gone,
            Vec::from_iter((0..warnings).map(|_| warning(None, false)))
        );
    }
}

#[test]
fn a_feed_that_failed_is_read_once_more_when_the_server_is_back() {
    for feed in feeds() {
        let broken = Library {
            rows: None,
            ..library()
        };
        let mut visit = visit(feed, broken);
        visit.told(Told::ServerBack);
        assert_eq!(visit.screen.state, error("Couldn't load this page."));
        assert_eq!(visit.reads(), 2);
        visit.library().rows = library().rows;
        visit.is_slow = true;
        visit.told(Told::ServerBack);
        assert_eq!(visit.screen.state, State::Loading);
        visit.answer();
        assert_eq!(visit.on(), Focus::Card(0, 0));
        // There is nothing left to do.
        visit.told(Told::ServerBack);
        assert_eq!((visit.reads(), visit.waiting.len()), (3, 0));
    }
}

#[test]
fn a_feed_that_was_refused_waits_for_the_viewer() {
    for feed in feeds() {
        let mut visit = Visit::of(LandingPage::new(feed), library());
        visit.is_slow = true;
        visit.enter();
        visit.fail(crate::failure_text::refused(403, None, None));
        visit.told(Told::ServerBack);
        assert!(matches!(visit.screen.state, State::Error { .. }));
        assert!(visit.waiting.is_empty());
    }
}

#[test]
fn a_warning_stays_until_the_server_that_is_back_has_answered() {
    let mut visit = visit(recommended(None), library());
    visit.library().rows = None;
    visit.told(Told::WarningRetry);
    visit.new_requests();
    visit.library().rows = library().rows;
    visit.is_slow = true;
    visit.told(Told::ServerBack);
    assert_eq!(visit.new_requests(), []);
    assert_eq!(visit.screen.state, State::Content);
    visit.answer();
    assert_eq!(visit.new_requests(), [warning(None, false)]);
}

#[test]
fn a_page_of_a_viewer_who_left_reads_nothing() {
    for feed in feeds() {
        let mut visit = Visit::of(LandingPage::new(feed), library());
        let mut attach = test_visit::attach();
        attach.current = false;
        visit.enter_as(attach);
        assert_eq!(visit.reads(), 0);
    }
}

#[test]
fn the_debug_servers_empty_answer_empties_the_page() {
    for feed in feeds() {
        let mut visit = Visit::of(LandingPage::new(feed), library());
        visit.is_slow = true;
        visit.enter();
        let call = visit.waiting.remove(0);
        let answer = page::Call::empty_answer(&call).unwrap();
        visit.step(Event::Answered {
            call,
            answer: Ok(answer),
        });
        assert!(matches!(visit.screen.state, State::Empty { .. }));
    }
}
