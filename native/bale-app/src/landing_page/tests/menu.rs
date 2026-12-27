//! The card menu: its rows, and what they do.

use bale_core::http_request::Failure;
use bale_core::title_calls::TitleMemory;
use ui::card_press::CardPress;

use super::*;
use crate::card_menu::CardAction;
use crate::page::Call as _;

fn labels(visit: &mut Visit) -> Vec<&'static str> {
    visit.offered().expect("a title has focus")
}

/// Chooses a row of the menu of the card with focus.
fn choose(visit: &mut Visit, action: CardAction) {
    visit.change_card(action);
}

fn is_watched(visit: &Visit, row: usize, column: usize) -> bool {
    visit.screen.rows[row].cards[column].face.watched
}

/// The writes the server got: the method and the path.
fn writes(visit: &Visit) -> Vec<String> {
    let requests = visit.server.requests().into_iter();
    let writes = requests.filter(|request| request.method != "GET");
    writes
        .map(|request| format!("{} {}", request.method, request.target))
        .collect()
}

fn refused() -> Result<Answer, ApiError> {
    Err(ApiError::NoAnswer(Failure::Timeout))
}

/// The change that was asked for last gets this answer.
fn answer_change(visit: &mut Visit, answer: Result<Answer, ApiError>) {
    let call = visit.waiting.pop().unwrap();
    assert!(call.outlives_the_visit());
    visit.step(Event::Answered { call, answer });
}

const FLAGS: [&str; 3] = ["Mark as Watched", "Add to Favorites", "Add to Watchlist"];

#[test]
fn a_title_has_its_flags_and_details() {
    for feed in every_feed() {
        let mut visit = visit(feed, library());
        visit.focus_card(1, 0, 0);
        assert_eq!(labels(&mut visit)[..3], FLAGS);
        assert_eq!(labels(&mut visit)[3..], ["Details"]);
    }
}

#[test]
fn a_progress_row_plays_and_lets_go_and_for_yous_rows_do_not() {
    let mut library = library();
    let rows = library.rows.as_mut().unwrap();
    let mut next = started("n", "s");
    next["progress_updated_at"] = Value::Null;
    rows.push(row("next_up", vec![next]));
    let mut recommended = visit(recommended(None), library);
    recommended.focus_card(0, 0, 0);
    assert_eq!(labels(&mut recommended)[0], "Resume");
    assert_eq!(labels(&mut recommended)[1..4], FLAGS);
    let last = ["Details", "Remove from Continue Watching"];
    assert_eq!(labels(&mut recommended)[4..], last);
    // A film that was not started is only played.
    recommended.focus_card(0, 1, 1);
    assert_eq!(
        (labels(&mut recommended)[0], labels(&mut recommended).len()),
        ("Play", 5)
    );
    recommended.focus_card(3, 0, 0);
    assert_eq!(labels(&mut recommended)[0], FLAGS[0]);
    assert_eq!(
        labels(&mut recommended)[3..],
        ["Details", "Remove from Next Up"]
    );

    let mut for_you = visit(Feed::ForYou, self::library());
    for_you.focus_card(0, 0, 0);
    assert_eq!(labels(&mut for_you)[..3], FLAGS);
    assert_eq!(labels(&mut for_you)[3..], ["Details"]);
}

#[test]
fn explore_all_and_a_button_have_no_menu() {
    let mut visit = visit(recommended(None), library());
    visit.focus_card(1, 3, 3);
    assert_eq!(visit.offered(), None);
    visit.library().rows = Some(Vec::new());
    visit.told(Told::WarningRetry);
    assert_eq!(visit.offered(), None);
}

#[test]
fn every_card_of_a_title_takes_a_change_before_the_server_has_it() {
    let mut visit = visit(Feed::ForYou, library());
    visit.is_slow = true;
    visit.focus_card(1, 1, 1);
    choose(&mut visit, CardAction::Watched);
    assert!(is_watched(&visit, 1, 1) && is_watched(&visit, 2, 1));
    assert!(!is_watched(&visit, 1, 0));
    assert_eq!(visit.on(), Focus::Card(1, 1));
    // Until the server answers, the title takes no other change.
    assert_eq!(visit.offered(), None);
    assert_eq!(visit.waiting.len(), 1);
    visit.answer();
    assert_eq!(writes(&visit), ["POST /api/v2/watched/b"]);
    assert_eq!(labels(&mut visit)[0], "Mark as Unwatched");
    assert!(is_watched(&visit, 1, 1));
}

#[test]
fn each_flag_is_written_as_what_it_becomes() {
    let mut visit = visit(Feed::ForYou, library());
    visit.focus_card(1, 0, 0);
    for action in [
        CardAction::Watched,
        CardAction::Favorite,
        CardAction::Watchlist,
    ] {
        choose(&mut visit, action);
        choose(&mut visit, action);
    }
    let written = [
        "POST /api/v2/watched/a",
        "DELETE /api/v2/watched/a",
        "PUT /api/v2/favorites/a",
        "DELETE /api/v2/favorites/a",
        "PUT /api/v2/watchlist/a",
        "DELETE /api/v2/watchlist/a",
    ];
    assert_eq!(writes(&visit), written);
    assert_eq!(labels(&mut visit)[..3], FLAGS);
}

#[test]
fn a_refused_change_gives_the_card_back() {
    let mut visit = visit(recommended(None), library());
    visit.is_slow = true;
    visit.focus_card(0, 0, 0);
    let progress = |visit: &Visit| visit.screen.rows[0].cards[0].face.progress;
    let before = progress(&visit);
    assert!(before.is_some());
    choose(&mut visit, CardAction::Watched);
    assert_eq!(progress(&visit), None);
    answer_change(&mut visit, refused());
    assert_eq!(progress(&visit), before);
    assert!(!is_watched(&visit, 0, 0));
    let text = "Couldn't update that. Try again.";
    assert_eq!(visit.menu_status(), Some(text));
    // Nothing moved, so nothing is read again.
    assert!(visit.waiting.is_empty());
}

#[test]
fn a_change_of_another_viewer_is_left_alone() {
    let mut visit = visit(Feed::ForYou, library());
    visit.is_slow = true;
    visit.focus_card(1, 0, 0);
    choose(&mut visit, CardAction::Watchlist);
    visit.asked.clear();
    answer_change(&mut visit, Err(ApiError::Stopped));
    assert_eq!(visit.new_requests(), []);
}

#[test]
fn watched_moves_a_librarys_cards_and_other_flags_do_not() {
    for (action, reads) in [(CardAction::Watched, 2), (CardAction::Favorite, 1)] {
        let mut recommended = visit(recommended(None), library());
        recommended.focus_card(1, 0, 0);
        choose(&mut recommended, action);
        assert_eq!(recommended.reads(), reads);
        let mut for_you = visit(Feed::ForYou, library());
        for_you.focus_card(1, 0, 0);
        choose(&mut for_you, action);
        assert_eq!(for_you.reads(), 1);
    }
}

#[test]
fn an_answer_from_before_a_change_does_not_bring_the_old_card_back() {
    let mut visit = visit(recommended(None), library());
    visit.is_slow = true;
    visit.focus_card(1, 0, 0);
    visit.told(Told::WarningRetry);
    choose(&mut visit, CardAction::Watched);
    // The rows as they were before the server has the change.
    visit.library().rows.as_mut().unwrap().pop();
    visit.answer();
    assert!(is_watched(&visit, 1, 0));
    assert_eq!(visit.rows().len(), 3);
    // It is read again once the change is through.
    assert_eq!(visit.waiting.len(), 1);
    visit.answer();
    assert_eq!(visit.waiting.len(), 1);
    visit.answer();
    assert_eq!((visit.reads(), visit.rows().len()), (3, 2));
}

#[test]
fn a_dismissed_card_goes_once_the_server_took_it() {
    let mut visit = visit(recommended(None), library());
    visit.is_slow = true;
    choose(&mut visit, CardAction::RemoveFromHome);
    assert_eq!(visit.rows()[0].1[..2], ["e", "a"]);
    visit.library().rows = None;
    visit.answer();
    assert_eq!(visit.rows()[0].1[0], "a");
    let write = visit.server.requests().pop().unwrap();
    assert_eq!(write.target, "/api/v2/home/dismissals/continue_watching/e");
    let body: Value = serde_json::from_slice(&write.body).unwrap();
    assert_eq!(
        body,
        json!({ "progress_updated_at": "2026-10-01T12:00:00Z" })
    );
    // Other cards can have moved.
    assert_eq!(visit.waiting.len(), 1);
}

#[test]
fn the_last_card_that_is_dismissed_leaves_an_empty_page() {
    let mut library = library();
    library.rows = Some(vec![row("continue_watching", vec![started("e", "s")])]);
    let mut visit = visit(recommended(None), library);
    visit.is_slow = true;
    choose(&mut visit, CardAction::RemoveFromHome);
    visit.answer();
    assert!(matches!(visit.screen.state, State::Empty { .. }));
}

#[test]
fn a_refused_dismissal_leaves_the_card() {
    let mut visit = visit(recommended(None), library());
    visit.is_slow = true;
    choose(&mut visit, CardAction::RemoveFromHome);
    answer_change(&mut visit, refused());
    assert_eq!(visit.rows()[0].1[..2], ["e", "a"]);
    let text = "Couldn't remove that. Try again.";
    assert_eq!(visit.menu_status(), Some(text));
    assert!(visit.waiting.is_empty());
    // It can be tried again.
    assert!(visit.offered().is_some());
}

#[test]
fn a_change_ends_after_the_page_has_left() {
    let mut visit = visit(Feed::ForYou, library());
    visit.is_slow = true;
    visit.focus_card(1, 0, 0);
    choose(&mut visit, CardAction::Favorite);
    visit.focus_card(1, 1, 1);
    choose(&mut visit, CardAction::Watched);
    visit.leave();
    assert_eq!(visit.waiting.len(), 2);
    answer_change(&mut visit, refused());
    visit.answer();
    visit.enter();
    assert_eq!(writes(&visit), ["PUT /api/v2/favorites/a"]);
    assert!(!is_watched(&visit, 1, 1));
    visit.focus_card(1, 0, 0);
    assert_eq!(labels(&mut visit)[1], "Remove from Favorites");
}

#[test]
fn the_menu_is_about_the_card_it_was_opened_on() {
    let mut visit = visit(Feed::ForYou, library());
    visit.focus_card(1, 0, 0);
    visit.press_card(CardPress::Menu);
    visit.focus_card(1, 1, 1);
    let action = CardAction::Favorite;
    visit.told(Told::CardChosen { action });
    // One choice for each opening, and none once it was left.
    visit.told(Told::CardChosen { action });
    visit.press_card(CardPress::Menu);
    visit.told(Told::CardMenuLeft);
    visit.told(Told::CardChosen { action });
    assert_eq!(writes(&visit), ["PUT /api/v2/favorites/a"]);
}

#[test]
fn a_short_press_opens_the_card_and_a_held_one_offers_its_menu() {
    let mut visit = visit(recommended(None), library());
    visit.focus_card(1, 0, 0);
    visit.asked.clear();
    visit.hold_card();
    assert_eq!(visit.card_menu().unwrap()[..3], FLAGS);
    visit.press_card(CardPress::Up);
    assert_eq!(visit.asked.len(), 1);
    visit.select();
    let last = visit.asked.last();
    assert!(matches!(last, Some(Request::Title { content_id, .. }) if content_id == "a"));
    // Explore all has no menu: it opens as the key goes down.
    visit.focus_card(1, 3, 3);
    visit.asked.clear();
    visit.press_card(CardPress::Down);
    assert!(matches!(visit.asked[..], [Request::Grid { .. }]));
}

#[test]
fn a_press_ends_with_the_focus_or_the_visit() {
    let ends: [fn(&mut Visit); 3] = [
        |visit| visit.press_card(CardPress::Off),
        |visit| {
            visit.step(Event::HostFocus(false));
            visit.step(Event::HostFocus(true));
        },
        |visit| visit.come_back(),
    ];
    for end in ends {
        let mut visit = visit(recommended(None), library());
        visit.focus_card(1, 0, 0);
        visit.press_card(CardPress::Down);
        end(&mut visit);
        visit.asked.clear();
        visit.press_card(CardPress::Up);
        assert_eq!(visit.asked, []);
    }
}

#[test]
fn play_starts_the_cards_target_in_its_library() {
    let mut library = library();
    let mut show = started("s", "s");
    show["type"] = json!("series");
    show["play_content_id"] = json!("e7");
    library.rows = Some(vec![row("continue_watching", vec![show])]);
    let mut visit = visit(recommended(None), library);
    choose(&mut visit, CardAction::Play);
    let play = Request::Play {
        content_id: "e7".into(),
        library: Some("7".into()),
    };
    assert_eq!(visit.new_requests(), [play]);
}

#[test]
fn details_open_at_once_and_are_filled_from_the_title() {
    let mut library = library();
    let title = json!({ "type": "movie", "title": "Title", "overview": "The whole story.",
        "tagline": "A tagline", "content_rating": "PG", "runtime": 90 });
    library.titles = vec![("a", title)];
    let mut visit = visit(Feed::ForYou, library);
    visit.focus_card(1, 0, 0);
    visit.is_slow = true;
    choose(&mut visit, CardAction::Details);
    let opened = Request::Reader {
        title: "Title a".into(),
        facts: Some("2024".into()),
        tagline: None,
        text: "Loading details…".into(),
    };
    assert_eq!(visit.new_requests(), [opened]);
    visit.answer();
    let filled = Request::UpdateReader {
        title: "Title a".into(),
        facts: Some("2024 · 1h 30m · PG".into()),
        tagline: Some("A tagline".into()),
        text: "The whole story.".into(),
    };
    assert_eq!(visit.new_requests(), [filled]);
}

#[test]
fn details_that_cannot_be_read_are_the_cards_own() {
    let mut library = library();
    let mut known = film("b");
    known["overview"] = json!("The card's words.");
    library.rows = Some(vec![row("new", vec![film("a"), known])]);
    let mut visit = visit(Feed::ForYou, library);
    for (column, expected) in [
        (0, "Couldn't load details. Try again."),
        (1, "The card's words."),
    ] {
        visit.focus_card(0, column, column);
        choose(&mut visit, CardAction::Details);
        let requests = visit.new_requests();
        let Some(Request::UpdateReader { text, .. }) = requests.last() else {
            panic!("{requests:?}");
        };
        assert_eq!(text, expected);
    }
}

#[test]
fn only_the_details_asked_for_last_are_shown() {
    let mut visit = visit(Feed::ForYou, library());
    visit.is_slow = true;
    visit.focus_card(1, 0, 0);
    choose(&mut visit, CardAction::Details);
    visit.focus_card(1, 1, 1);
    choose(&mut visit, CardAction::Details);
    visit.asked.clear();
    visit.answer();
    assert_eq!(visit.new_requests(), []);
    visit.answer();
    let requests = visit.new_requests();
    let [Request::UpdateReader { title, .. }] = &requests[..] else {
        panic!("{requests:?}");
    };
    assert_eq!(title, "Title b");
}

#[test]
fn a_flags_write_counts_from_the_press() {
    let mut visit = visit(Feed::ForYou, library());
    visit.is_slow = true;
    visit.focus_card(1, 0, 0);
    let memory = TitleMemory::default();
    assert!(
        visit
            .page
            .feed_call()
            .unwrap()
            .begin_write(&memory)
            .is_none()
    );
    choose(&mut visit, CardAction::Favorite);
    let before = memory.changes();
    let write = visit.waiting[0].begin_write(&memory);
    assert!(write.is_some() && memory.changes() > before);
}
