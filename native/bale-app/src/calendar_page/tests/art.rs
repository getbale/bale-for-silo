//! The art of the shown day's cards.

use bale_core::http_request::Failure;
use ui::card_art::CardArt;

use super::*;

fn many(count: usize) -> Vec<(&'static str, Value)> {
    let ids = (0..count).map(|index| format!("m{index:02}"));
    ids.map(|id| ("2026-12-26", movie(&id))).collect()
}

fn reading(visit: &Visit) -> Vec<&str> {
    let calls = visit.waiting.iter().filter_map(|call| match call {
        Call::Art { arguments, .. } => Some(arguments.card.id.as_str()),
        Call::Month { .. } | Call::Card(_) => None,
    });
    calls.collect()
}

/// How many cards have a picture.
fn covers(visit: &Visit) -> usize {
    let Body::Cards(cards) = &visit.screen.day.body else {
        panic!("no cards");
    };
    let covers = cards
        .iter()
        .filter(|card| matches!(card.art, CardArt::Cover(_)));
    covers.count()
}

/// A day with this many movies whose art is being read.
fn shown(count: usize) -> Visit {
    let mut visit = Visit::new(&many(count));
    visit.library().has_details = true;
    visit.is_slow = true;
    visit.enter_on("2026-12-26");
    visit.answer();
    visit
}

#[test]
fn a_day_reads_the_art_of_eight_cards_at_a_time_in_its_order() {
    let mut visit = shown(12);
    let first = ["m00", "m01", "m02", "m03", "m04", "m05", "m06", "m07"];
    assert_eq!((reading(&visit), covers(&visit)), (first.to_vec(), 0));
    visit.answer_at(3);
    assert_eq!((reading(&visit)[7], covers(&visit)), ("m08", 1));
    let Body::Cards(cards) = &visit.screen.day.body else {
        panic!("no cards");
    };
    let CardArt::Cover(key) = &cards[3].art else {
        panic!("no picture");
    };
    assert!(key.ends_with("/wide/m03.jpg"));
    while !visit.waiting.is_empty() {
        visit.answer();
    }
    assert_eq!(covers(&visit), 12);
    // The day has everything: another showing reads nothing.
    visit.turn(1);
    visit.turn(-1);
    visit.dwelt();
    assert_eq!((visit.waiting.len(), covers(&visit)), (0, 12));
}

#[test]
fn a_day_that_is_left_begins_no_more_reads_but_keeps_what_comes() {
    let mut visit = shown(12);
    visit.turn(1);
    while !visit.waiting.is_empty() {
        visit.answer();
    }
    assert_eq!(covers(&visit), 8, "the cards are still on screen");
    visit.turn(-1);
    visit.dwelt();
    assert_eq!(reading(&visit), ["m08", "m09", "m10", "m11"]);
}

#[test]
fn art_on_its_way_is_not_read_again() {
    let mut visit = shown(9);
    visit.turn(1);
    visit.turn(-1);
    visit.dwelt();
    // The ninth card is the only one nobody reads yet.
    assert_eq!((reading(&visit).len(), reading(&visit)[8]), (9, "m08"));
    while !visit.waiting.is_empty() {
        visit.answer();
    }
    assert_eq!(covers(&visit), 9);
}

#[test]
fn art_that_cannot_be_read_leaves_the_card_for_the_next_showing() {
    let mut visit = shown(1);
    visit.fail(ApiError::NoAnswer(Failure::Lost));
    assert_eq!((covers(&visit), visit.state()), (0, "cards"));
    visit.turn(1);
    visit.turn(-1);
    visit.dwelt();
    assert_eq!(reading(&visit), ["m00"]);
}

#[test]
fn an_old_months_art_does_not_reach_the_month_read_after_it() {
    let mut visit = shown(1);
    visit.leave();
    assert_eq!(reading(&visit), ["m00"], "it runs to its end");
    visit.enter_on("2026-12-26");
    let art = visit.waiting.remove(0);
    visit.answer();
    visit.waiting.insert(0, art);
    assert_eq!(reading(&visit), ["m00", "m00"]);
    visit.answer();
    assert_eq!(covers(&visit), 0);
    // The session remembers it: the new month asks no server.
    let asked = visit.requests().len();
    visit.answer();
    assert_eq!((covers(&visit), visit.requests().len()), (1, asked));
}

#[test]
fn the_pictures_come_from_their_own_addresses() {
    let mut visit = shown(1);
    let key = "https://pictures.test/wide.jpg?sig=1".to_owned();
    let event = calendar_content::Event::Want(vec![key.clone(), "nothing".to_owned()]);
    let steps = visit
        .page
        .step(crate::page::Event::Drawn { event, place: 0 });
    let [Step::Pictures(pictures)] = &steps[..] else {
        panic!("no pictures");
    };
    let [(first, Some(address)), (second, None)] = &pictures[..] else {
        panic!("other pictures");
    };
    assert_eq!((first, address.url(), &**second), (&key, &*key, "nothing"));
}
