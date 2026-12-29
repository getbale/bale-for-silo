//! The return to a page: the cards it had, and behind them those of History and the saved lists read again.

use bale_core::api::ApiError;
use bale_core::http_request::Failure;

use super::*;
use crate::card_menu::CardAction;

/// The page after scrolling through its first three pages, left for the title at `index`.
fn scrolled(source: Value, index: usize) -> Visit {
    let mut visit = Visit::open(source, "ab|cd|ef|g");
    visit.near_end();
    visit.near_end();
    assert_eq!(visit.titles(), "abcdef");
    visit.focus_card(index, 1);
    visit
}

fn index(title: &str) -> usize {
    "abcdef".find(title).unwrap()
}

impl Visit {
    fn is_favorite(&mut self, title: &str) -> bool {
        self.focus_title(title);
        self.card_flags().unwrap().favorite
    }

    /// In the menu of its card.
    fn make_favorite(&mut self, title: &str) {
        self.focus_title(title);
        self.change_card(CardAction::Favorite);
    }

    /// The server answers the reads of cards, and not the change on its way.
    fn answer_cards(&mut self) {
        let is_read = |call: &Call| matches!(call, Call::Cards { .. });
        while let Some(index) = self.waiting.iter().position(is_read) {
            self.answer_at(index);
        }
    }

    fn focus_title(&mut self, title: &str) {
        let index = self.titles().find(title).unwrap();
        self.focus_card(index, 0);
    }
}

#[test]
fn a_library_shows_the_cards_it_had_and_reads_on() {
    let mut visit = scrolled(movies(), 3);
    visit.come_back();
    assert_eq!(visit.titles(), "abcdefg");
    assert_eq!((visit.screen.focus, visit.screen.line), (Focus::Card(3), 1));
    assert_eq!(visit.screen.state, State::Content);
    assert_eq!(visit.screen.drawings, 1);
    // One read for the page that follows, none again.
    assert_eq!(visit.reads().len(), 4);
    assert!(visit.last_read().contains("cursor=3"));
}

#[test]
fn a_page_left_while_it_loads_starts_again() {
    let mut visit = Visit::new(movies(), "ab");
    visit.is_slow = true;
    visit.enter();
    visit.step(Event::Close);
    // The answer comes late, to a page that is not there.
    visit.answer();
    assert_eq!(visit.titles(), "");
    visit.is_slow = false;
    visit.enter();
    assert_eq!(visit.titles(), "ab");
    assert_eq!(visit.pill(), Some("Sort · Date Added"));
}

#[test]
fn while_nothing_has_changed_the_cards_stay() {
    for (source, title, pages) in [
        (history(), "a", 1),
        (history(), "d", 2),
        (favorites(), "f", 3),
        (inline_favorites(), "b", 1),
    ] {
        let mut visit = scrolled(source, index(title));
        let before = visit.reads().len();
        visit.come_back();
        assert_eq!(visit.screen.drawings, 1, "{title}");
        assert_eq!(visit.reads().len() - before, pages, "{title}");
        assert_eq!(visit.screen.focus, Focus::Card(index(title)));
        // The pages behind the title's are still there, and it goes on.
        assert_eq!(visit.titles(), "abcdef");
        visit.near_end();
        assert_eq!(visit.titles(), "abcdefg");
    }
}

#[test]
fn a_list_that_could_not_be_read_behind_its_cards_is_once_the_server_is_back() {
    let mut visit = scrolled(history(), 1);
    visit.refuse(500, "Down");
    visit.come_back();
    assert_eq!(visit.titles(), "abcdef");
    visit.library().refusal = None;
    visit.library().hold("na|bc");
    visit.told(Told::ServerBack);
    // The new list up to the card that was left, which keeps focus.
    assert_eq!(visit.titles(), "nabc");
    assert_eq!(visit.screen.focus, Focus::Card(2));
}

#[test]
fn from_the_first_changed_page_on_the_list_is_new() {
    // What the server has now; the title that was opened; how many pages are read; the cards; the one with focus.
    let cases = [
        ("the title is gone", "ab|de|fg", "c", 3, "abdefg", "d"),
        ("it is gone from the end", "ab|cd|e", "f", 3, "abcde", "e"),
        ("a change before its page", "ac|de|fg", "e", 2, "acde", "e"),
        ("a change on its page", "ab|dc|ef|g", "d", 2, "abdc", "d"),
        ("a new one at the top", "na|bc|de|fg", "a", 1, "na", "a"),
        ("it is at the top now", "da|bc|ef|g", "d", 1, "da", "d"),
        (
            "it is on a later page",
            "na|bc|de|fg",
            "d",
            3,
            "nabcde",
            "d",
        ),
        ("fewer pages than before", "ab|c", "e", 2, "abc", "c"),
        ("nothing is left", "", "e", 1, "", ""),
        // As many cards as were on screen, not the rest of the list.
        (
            "a longer list without it",
            "bc|de|fg|hi|jk|l",
            "a",
            3,
            "bcdefg",
            "b",
        ),
    ];
    for (name, server, title, pages, shown, focus) in cases {
        for source in [history(), favorites()] {
            let mut visit = scrolled(source, index(title));
            visit.library().hold(server);
            let before = visit.reads().len();
            visit.come_back();
            assert_eq!(visit.titles(), shown, "{name}");
            assert_eq!(visit.reads().len() - before, pages, "{name}");
            match shown.find(focus).filter(|_| !focus.is_empty()) {
                Some(card) => assert_eq!(visit.screen.focus, Focus::Card(card), "{name}"),
                None => assert!(matches!(visit.screen.state, State::Empty { .. }), "{name}"),
            }
            // It goes on where it stopped.
            while visit.page.reading.list.has_more() {
                visit.near_end();
            }
            assert_eq!(visit.titles(), server.replace('|', ""), "{name}");
        }
    }
}

#[test]
fn a_change_behind_the_titles_page_is_not_looked_for() {
    let mut visit = scrolled(history(), index("c"));
    visit.library().hold("ab|cd|x");
    let before = visit.reads().len();
    visit.come_back();
    assert_eq!(visit.titles(), "abcdef");
    assert_eq!(visit.reads().len() - before, 2);
}

#[test]
fn a_failure_changes_nothing_on_screen() {
    for first in ["ab", "xy"] {
        let mut visit = scrolled(favorites(), index("d"));
        visit.library().hold(&format!("{first}|cd|ef|g"));
        visit.library().pages[1] = None;
        visit.come_back();
        assert_eq!(visit.titles(), "abcdef");
        assert_eq!(visit.screen.drawings, 1);
        assert_eq!(visit.screen.more, More::Idle);
        visit.near_end();
        assert_eq!(visit.titles(), "abcdefg");
    }
}

#[test]
fn nothing_is_read_before_the_titles_own_changes_are_saved() {
    let mut visit = scrolled(history(), 0);
    let before = visit.reads().len();
    visit.step(Event::Close);
    visit.is_slow = true;
    visit.enter();
    assert_eq!(visit.waiting, [Call::Settle]);
    // Focus came near the end meanwhile, which the drawn page says only once.
    visit.near_end();
    assert_eq!(visit.waiting, [Call::Settle]);
    assert_eq!(visit.reads().len(), before);
    visit.is_slow = false;
    visit.answer();
    assert_eq!(visit.reads().len(), before + 2);
    assert_eq!(visit.titles(), "abcdefg");
}

#[test]
fn a_next_page_that_failed_is_read_again_after_a_return() {
    let mut visit = Visit::open(history(), "ab|cd");
    visit.library().pages[1] = None;
    visit.near_end();
    assert_eq!(visit.screen.more, More::Failed);
    visit.library().hold("ab|cd");
    visit.come_back();
    assert_eq!(visit.titles(), "abcd");
    assert_eq!(visit.screen.more, More::Idle);
}

#[test]
fn a_card_menus_change_during_the_read_stays_until_the_server_refuses_it() {
    // A card of the page that is on its way, one of a page that is read next, and one of a page that isn't read.
    for title in ["a", "c", "e"] {
        let opened = if title == "c" { "c" } else { "a" };
        let mut visit = scrolled(history(), index(opened));
        visit.is_slow = true;
        visit.come_back();
        // Nothing is on its way to the server.
        visit.answer();
        visit.make_favorite(title);
        visit.focus_title(opened);
        visit.answer_cards();
        assert!(visit.is_favorite(title), "{title}");
        visit.fail_change(ApiError::NoAnswer(Failure::Timeout));
        assert!(!visit.is_favorite(title), "{title}");
    }
}

#[test]
fn a_page_the_card_menu_changed_is_drawn_from_the_servers_answer() {
    let mut visit = scrolled(history(), index("c"));
    visit.make_favorite("c");
    assert_eq!(visit.requests().pop().unwrap(), "/api/v2/favorites/c");
    visit.library().favorites = "c".to_owned();
    visit.come_back();
    assert_eq!(visit.screen.drawings, 2);
    assert!(visit.is_favorite("c"));
    // From then on it is a page like any other.
    visit.come_back();
    assert_eq!(visit.screen.drawings, 1);
}

#[test]
fn a_saved_list_that_was_emptied_enters_on_nothing_but_its_pills() {
    let mut visit = scrolled(favorites(), index("a"));
    visit.library().hold("");
    visit.come_back();
    assert_eq!(visit.titles(), "");
    assert!(
        matches!(&visit.screen.state, State::Empty { heading, .. } if heading == "No favorites")
    );
    assert_eq!(visit.pill(), Some("Sort · Recently Saved"));
}
