//! The steps of a grid's list: paging, the card menu's edits, and reading the pages on screen again.

use serde_json::json;

use super::*;
use crate::catalog::landing::Layout;
use crate::catalog::shelves::{self, Shelf};
use crate::catalog::wire::{CatalogItem, LibraryCollectionCard};
use crate::catalog::{Page, grid};

fn page_of(titles: &[&str]) -> Landing {
    let item = |title: &&str| CatalogItem {
        content_id: Some((*title).to_owned()),
        ..CatalogItem::default()
    };
    grid::page(titles.iter().map(item).collect(), "https://s", false)
}

fn read_of(titles: &[&str], next: Option<usize>) -> Read {
    Read {
        next: next.map(Value::from),
        digest: titles.concat(),
        page: Some(page_of(titles)),
        total: None,
        total_exact: true,
        library_has_items: None,
    }
}

/// A page that is still as on screen.
fn unchanged(digest: &str, next: Option<usize>) -> Read {
    Read {
        page: None,
        digest: digest.to_owned(),
        ..read_of(&[], next)
    }
}

/// A list and the last read it asked for.
struct Driven {
    list: GridList,
    asked: Option<Ask>,
}

impl Driven {
    fn new(list: GridList) -> Self {
        Self { list, asked: None }
    }

    /// Whether the list asked for a read.
    fn asks(&mut self, ask: Option<Ask>) -> bool {
        let asks = ask.is_some();
        self.asked = ask.or(self.asked.take());
        asks
    }

    fn begin(&mut self) {
        let ask = self.list.read_first();
        self.asks(Some(ask));
    }

    fn more(&mut self, retry: bool) -> bool {
        let ask = self.list.read_next(retry);
        self.asks(ask)
    }

    fn again(&mut self, until: Option<&str>) -> bool {
        let ask = self.list.read_again(until);
        self.asks(ask)
    }

    fn asked(&self) -> Ask {
        self.asked.clone().unwrap()
    }

    /// Whether the answer to a read of this generation counted.
    fn answer(&mut self, generation: i32, titles: &[&str], next: Option<usize>) -> bool {
        self.list.take(generation, read_of(titles, next))
    }

    fn fail(&mut self, gone: bool) {
        let generation = self.asked().generation;
        assert!(self.list.refuse(generation, gone));
    }

    fn titles(&self) -> String {
        let rows = self.list.cards().map_or(&[][..], |page| &page.rows);
        let cards = rows.iter().flat_map(|row| &row.cards);
        cards.map(|card| card.content_id.as_str()).collect()
    }

    fn card(&self, title: &str) -> Arc<Card> {
        self.list.find(title).unwrap().1
    }

    fn favorite(&mut self, title: &str) {
        self.list.flag(favorite(title));
    }

    fn restore(&mut self, title: &str) {
        self.list.restore(&restore(title));
    }
}

fn favorite(title: &str) -> Flags {
    Flags {
        content_id: title.to_owned(),
        in_watchlist: false,
        favorite: true,
        played: false,
        clear_progress: false,
    }
}

fn restore(title: &str) -> Restore {
    Restore {
        content_id: title.to_owned(),
    }
}

#[test]
fn pages_join_without_repeats_and_late_answers_are_refused() {
    let mut list = Driven::new(GridList::default());
    list.begin();
    let generation = list.asked().generation;
    assert!(!list.asked().append);
    assert!(!list.more(true), "the first page is under way");
    assert!(list.answer(generation, &["a", "b"], Some(1)));
    assert!(!list.answer(generation, &["z"], Some(1)), "it is there");
    assert!(list.more(false));
    let ask = Ask {
        generation,
        after: Some(json!(1)),
        shown: None,
        append: true,
    };
    assert_eq!(list.asked(), ask);

    assert!(list.answer(generation, &["b", "a"], Some(2)));
    assert_eq!(list.titles(), "ab");
    assert_eq!(list.list.failed(), Some(Part::More));
    assert!(!list.more(false) && list.more(true));
    list.list.leave();
    assert!(!list.answer(generation, &["c"], None));
    assert!(!list.list.refuse(generation, true));
    assert_eq!(list.list.count(), 2);
    assert!(!list.list.is_loading() && !list.list.is_unavailable());

    assert!(list.more(false));
    assert_eq!(list.asked().after, Some(json!(2)));
    assert!(list.answer(list.asked().generation, &["b", "c"], None));
    assert_eq!(list.titles(), "abc");
    assert!(list.list.failed().is_none() && !list.more(true));
}

#[test]
fn a_failed_read_waits_for_a_retry_and_a_missing_grid_has_none() {
    let mut list = Driven::new(GridList::default());
    list.begin();
    list.fail(false);
    assert_eq!(list.list.failed(), Some(Part::First));
    assert!(!list.list.is_loaded());
    assert!(!list.more(true));

    list.begin();
    assert!(list.list.failed().is_none());
    list.answer(2, &["a"], Some(1));
    list.more(false);
    list.fail(false);
    assert_eq!(list.list.failed(), Some(Part::More));
    assert_eq!(list.titles(), "a");
    assert!(!list.more(false) && list.more(true));

    list.fail(true);
    assert!(list.list.is_unavailable());
    assert!(!list.list.has_more());
    assert!(!list.more(true));
    list.begin();
    assert!(!list.list.is_unavailable());
}

#[test]
fn a_new_query_clears_the_cards_or_keeps_them_until_its_own_are_there() {
    let mut list = Driven::new(GridList::default());
    list.begin();
    list.answer(1, &["a"], Some(1));
    list.favorite("a");
    for asks in [false, true] {
        if asks {
            let ask = list.list.read_first_keeping();
            list.asks(Some(ask));
        } else {
            list.list.change_query(true);
        }
        assert_eq!(list.list.is_loading(), asks);
        assert!(!list.answer(1, &["z"], None));
        assert_eq!(list.titles(), "a");
        assert!(!list.list.has_more());
    }
    list.restore("a");
    assert!(!list.card("a").favorite);
    assert!(list.answer(3, &["b"], None));
    assert_eq!(list.titles(), "b");

    list.begin();
    assert!(list.list.cards().is_none());
    assert_eq!(list.list.count(), 0);
    list.answer(4, &[], None);
    assert!(list.list.cards().is_some() && list.list.is_loaded());
}

#[test]
fn a_collections_list_keeps_a_collection_on_every_shelf() {
    let collection = || LibraryCollectionCard {
        id: Some("a".to_owned()),
        ..LibraryCollectionCard::default()
    };
    let shelf = |count: usize| Shelf::unnamed(Some((0..count).map(|_| collection()).collect()));
    let page = shelves::page(vec![shelf(2), shelf(1)], "7", "https://s");
    let mut list = Driven::new(GridList::default());
    list.begin();
    let read = || Read {
        page: Some(page.clone()),
        ..read_of(&[], Some(1))
    };
    assert!(list.list.take(1, read()));
    assert_eq!(list.titles(), "aaa");
    list.more(false);
    assert!(!list.list.take(1, read()), "shelves have no next page");
}

#[test]
fn an_edit_and_its_rollback_leave_the_paging_alone() {
    let mut list = Driven::new(GridList::default());
    list.begin();
    list.answer(1, &["a", "b"], Some(1));
    list.favorite("a");
    let accepted = list.card("a");
    list.list.flag(Flags {
        played: true,
        ..favorite("a")
    });
    assert!(list.card("a").played && accepted.favorite && !accepted.played);
    assert!(list.list.has_more());
    // Only the last edit is taken back.
    list.restore("a");
    assert!(Arc::ptr_eq(&list.card("a"), &accepted));
    for nothing in ["a", "b", "x"] {
        list.restore(nothing);
    }
    list.favorite("x");
    assert!(Arc::ptr_eq(&list.card("a"), &accepted));
    assert_eq!(list.titles(), "ab");
}

/// A grid on the server, its titles page by page. A page's digest is its titles, its `next` the number of the one after it.
struct Server(&'static [&'static [&'static str]]);

impl Server {
    /// Reads the first `pages` pages, as scrolling does.
    fn list(&self, pages: usize) -> Driven {
        let mut list = Driven::new(GridList::default());
        list.begin();
        self.serve(&mut list);
        for _ in 1..pages {
            list.more(false);
            self.serve(&mut list);
        }
        assert_eq!(list.titles(), self.0[..pages].concat().concat());
        list
    }

    /// Answers the list's last read; gives the page it was for and whether its digest came along.
    fn serve(&self, list: &mut Driven) -> (usize, bool) {
        let asked = list.asked();
        let number = asked.after.as_ref().and_then(Value::as_u64).unwrap_or(0) as usize;
        assert_eq!(asked.append, number > 0);
        let titles = self.0[number];
        let next = (number + 1 < self.0.len()).then_some(number + 1);
        let read = match asked.shown.as_deref() {
            Some(shown) if shown == titles.concat() => unchanged(shown, next),
            _ => read_of(titles, next),
        };
        assert!(list.list.take(asked.generation, read));
        (number, asked.shown.is_some())
    }

    fn read_on(&self, list: &mut Driven, until: Option<&str>) -> Vec<(usize, bool)> {
        let mut asked = Vec::new();
        while list.again(until) {
            asked.push(self.serve(list));
        }
        asked
    }

    /// Reads a list on screen again; gives the second list and what was asked for.
    fn read_again(&self, shown: &Driven, until: Option<&str>) -> (Driven, Vec<(usize, bool)>) {
        let mut list = Driven::new(shown.list.refresh());
        let asked = self.read_on(&mut list, until);
        (list, asked)
    }
}

const FOUR: Server = Server(&[&["a", "b"], &["c", "d"], &["e", "f"], &["g"]]);

#[test]
fn unchanged_pages_are_compared_up_to_the_one_with_the_title() {
    let on_screen = FOUR.list(3);
    for (until, pages) in [
        (None, 1),
        (Some("b"), 1),
        (Some("c"), 2),
        (Some("f"), 3),
        (Some("x"), 3),
    ] {
        let (list, asked) = FOUR.read_again(&on_screen, until);
        let expected: Vec<_> = (0..pages).map(|page| (page, true)).collect();
        assert_eq!(asked, expected, "{until:?}");
        assert!(list.list.is_same(), "{until:?}");
        assert_eq!(list.titles(), "abcdef");
    }
    let empty = Server(&[&[]]);
    let (list, asked) = empty.read_again(&empty.list(1), None);
    assert_eq!(asked, [(0, true)]);
    assert!(list.list.is_same());
}

#[test]
fn from_the_first_changed_page_on_the_list_is_new() {
    struct Case {
        name: &'static str,
        server: Server,
        until: &'static str,
        asked: &'static [(usize, bool)],
        titles: &'static str,
    }
    let on_screen = FOUR.list(3);
    for case in [
        Case {
            name: "a change before the title",
            server: Server(&[&["a"], &["b", "c"], &["d", "e"], &["f", "g"]]),
            until: "d",
            asked: &[(0, true), (1, false), (2, false)],
            titles: "abcde",
        },
        Case {
            name: "on its page",
            server: Server(&[&["a", "b"], &["d", "e"], &["f", "g"]]),
            until: "d",
            asked: &[(0, true), (1, true)],
            titles: "abde",
        },
        Case {
            name: "after it",
            server: Server(&[&["a", "b"], &["c", "d"], &["x"]]),
            until: "d",
            asked: &[(0, true), (1, true)],
            titles: "abcdef",
        },
        Case {
            name: "a new title at the top",
            server: Server(&[&["n", "a"], &["b", "c"], &["d", "e"]]),
            until: "a",
            asked: &[(0, true)],
            titles: "na",
        },
        Case {
            name: "the title is gone",
            server: Server(&[&["a", "b"], &["c", "e"], &["f", "g"]]),
            until: "d",
            asked: &[(0, true), (1, true), (2, false)],
            titles: "abcefg",
        },
        Case {
            // As many cards are read as were on screen, not the rest of the list.
            name: "the title is gone from the first of three pages of a longer list",
            server: Server(&[&["b", "c"], &["d", "e"], &["f", "g"], &["h", "i"], &["j"]]),
            until: "a",
            asked: &[(0, true), (1, false), (2, false)],
            titles: "bcdefg",
        },
        Case {
            name: "fewer pages",
            server: Server(&[&["a", "b"], &["c"]]),
            until: "e",
            asked: &[(0, true), (1, true)],
            titles: "abc",
        },
        Case {
            name: "nothing is left",
            server: Server(&[&[]]),
            until: "d",
            asked: &[(0, true)],
            titles: "",
        },
    ] {
        let (list, asked) = case.server.read_again(&on_screen, Some(case.until));
        assert_eq!(asked, case.asked, "{}", case.name);
        assert_eq!(list.titles(), case.titles, "{}", case.name);
        assert_eq!(list.list.is_same(), case.name == "after it");
    }
    assert_eq!(on_screen.titles(), "abcdef");
}

#[test]
fn a_new_list_goes_on_where_it_stopped() {
    let server = Server(&[&["a", "b"], &["c", "x"], &["y"], &["z"]]);
    let (mut list, _) = server.read_again(&FOUR.list(2), Some("c"));
    assert_eq!(list.titles(), "abcx");
    while list.more(false) {
        server.serve(&mut list);
    }
    assert_eq!(list.titles(), "abcxyz");
    assert!(list.list.failed().is_none());
}

#[test]
fn a_failed_read_ends_the_second_list() {
    let on_screen = FOUR.list(3);
    let mut list = Driven::new(on_screen.list.refresh());
    list.again(Some("f"));
    FOUR.serve(&mut list);
    list.again(Some("f"));
    assert!(!list.again(Some("f")), "a read is under way");
    list.fail(false);
    assert_eq!(list.list.failed(), Some(Part::More));
    assert!(!list.again(Some("f")));
    // So does a grid that is gone from the server,
    let mut list = Driven::new(on_screen.list.refresh());
    list.again(Some("f"));
    list.fail(true);
    assert!(list.list.is_unavailable());
    assert!(!list.again(Some("f")));
    // and a page that adds nothing while others follow.
    let stuck = Server(&[&["a", "b"], &["b", "a"], &["c"]]);
    let (list, asked) = stuck.read_again(&on_screen, Some("c"));
    assert_eq!(asked.len(), 2);
    assert_eq!(list.list.failed(), Some(Part::More));
}

#[test]
fn an_edited_page_is_read_whole() {
    let mut on_screen = FOUR.list(3);
    on_screen.favorite("c");
    // The edit was undone elsewhere: the server says what it said before.
    let (list, asked) = FOUR.read_again(&on_screen, Some("c"));
    assert_eq!(asked, [(0, true), (1, false)]);
    assert_eq!(list.titles(), "abcd");
    assert!(!list.list.is_same());
    assert!(!list.card("c").favorite && on_screen.card("c").favorite);

    let (list, asked) = FOUR.read_again(&on_screen, Some("a"));
    assert_eq!(asked, [(0, true)]);
    assert!(list.card("c").favorite);
}

#[test]
fn edits_during_the_second_read_stay() {
    let on_screen = FOUR.list(3);
    let server = Server(&[&["a", "b"], &["c", "x"], &["d", "y"], &["e", "f"]]);
    let mut list = Driven::new(on_screen.list.refresh());
    list.again(Some("d"));
    // On a card whose page stays, and on two whose page is replaced.
    for title in ["a", "c", "d"] {
        list.favorite(title);
    }
    server.serve(&mut list);
    server.read_on(&mut list, Some("d"));
    assert_eq!(list.titles(), "abcxdy");
    for title in ["a", "c", "d"] {
        assert!(list.card(title).favorite, "{title}");
        list.restore(title);
        assert!(!list.card(title).favorite, "{title}");
    }

    // One the server refused meanwhile is not made again, nor one from after the read on a later page.
    let mut list = Driven::new(on_screen.list.refresh());
    list.again(Some("c"));
    list.favorite("c");
    list.restore("c");
    server.serve(&mut list);
    server.read_on(&mut list, Some("c"));
    assert_eq!(list.titles(), "abcx");
    list.favorite("e");
    while list.more(false) {
        server.serve(&mut list);
    }
    assert!(!list.card("c").favorite && !list.card("e").favorite);
}

#[test]
fn only_a_second_list_has_pages_to_read_again() {
    let mut list = FOUR.list(1);
    for until in [None, Some("b"), Some("e")] {
        assert!(!list.again(until), "{until:?}");
    }
    assert!(!list.list.is_same());

    list.more(false);
    assert!(!list.list.take(1, unchanged("", None)));
    assert!(list.answer(1, &["c"], None));
}

#[test]
fn a_page_knows_its_titles_by_place_and_name() {
    let mut rows = page_of(&["a", "b"]).rows;
    rows.push(rows[0].clone());
    let page = Page::Landing(Landing {
        rows,
        layout: Layout::Shelves,
    });
    let ask = |name: &str, input: Value| {
        let answer = page.call(name, input.to_string().as_bytes()).unwrap();
        serde_json::from_slice::<Value>(&answer).unwrap()
    };
    assert_eq!(ask("index", json!("b")), 1);
    assert!(ask("index", json!("x")).is_null());
    assert_eq!(ask("names", json!(3)), json!([""]));
}
