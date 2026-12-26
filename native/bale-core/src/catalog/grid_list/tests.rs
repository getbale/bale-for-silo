//! The steps of a grid's list: paging, the card menu's edits, and reading the pages on screen again.

use serde_json::json;

use super::*;
use crate::catalog::shelves::{self, Shelf};
use crate::catalog::wire::{CatalogItem, LibraryCollectionCard};
use crate::catalog::{Layout, Page, grid};

fn page_of(titles: &[&str]) -> Landing {
    let item = |title: &&str| CatalogItem {
        content_id: Some((*title).to_owned()),
        ..CatalogItem::default()
    };
    grid::page(titles.iter().map(item).collect(), "https://s", false)
}

/// A list and what its steps said.
struct Driven {
    list: GridList,
    state: Value,
    /// The last read a step asked for.
    request: Value,
    /// How often cards were handed out.
    shown: usize,
}

impl Driven {
    fn new(list: GridList) -> Self {
        Self {
            list,
            state: Value::Null,
            request: Value::Null,
            shown: 0,
        }
    }

    fn try_step(&mut self, step: Value, page: Option<&Landing>) -> Result<(), String> {
        let stepped = self.list.step(step.to_string().as_bytes(), page)?;
        self.state = serde_json::from_slice(&stepped.state).unwrap();
        self.shown += usize::from(stepped.cards.is_some());
        Ok(())
    }

    /// Whether the step asked for a read.
    fn step(&mut self, step: Value) -> bool {
        self.try_step(step, None).unwrap();
        let asks = !self.state["request"].is_null();
        if asks {
            self.request = self.state["request"].clone();
        }
        asks
    }

    /// Whether a second list asked for a read.
    fn again(&mut self, until: Option<&str>) -> bool {
        let Some(ask) = self.list.read_again(until) else {
            return false;
        };
        self.request = json!({ "generation": ask.generation, "after": ask.after, "shown": ask.shown,
            "append": ask.append });
        true
    }

    /// Whether the answer to a request of this generation counted.
    fn answer(&mut self, generation: &Value, titles: &[&str], next: Value) -> bool {
        let answer = json!({ "step": "apply", "generation": generation, "next": next,
            "digest": titles.concat(), "unchanged": false });
        self.try_step(answer, Some(&page_of(titles))).unwrap();
        self.state["accepted"] == true
    }

    fn fail(&mut self, not_found: bool) {
        let generation = self.request["generation"].clone();
        self.step(json!({ "step": "fail", "generation": generation, "not_found": not_found }));
        assert_eq!(self.state["accepted"], true);
    }

    fn titles(&self) -> String {
        let rows = self.list.page.as_ref().map_or(&[][..], |page| &page.rows);
        let cards = rows.iter().flat_map(|row| &row.cards);
        cards.map(|card| card.content_id.as_str()).collect()
    }

    fn card(&self, title: &str) -> Arc<Card> {
        self.list.find(title).unwrap().1
    }
}

fn begin(keep: bool) -> Value {
    json!({ "step": "begin", "keep": keep })
}

fn more(retry: bool) -> Value {
    json!({ "step": "more", "retry": retry })
}

fn favorite(title: &str) -> Value {
    json!({ "step": "flags", "content_id": title, "in_watchlist": false, "favorite": true,
        "played": false, "clear_progress": false })
}

fn restore(title: &str) -> Value {
    json!({ "step": "restore", "content_id": title })
}

#[test]
fn pages_join_without_repeats_and_late_answers_are_refused() {
    let mut list = Driven::new(GridList::default());
    assert!(list.step(begin(false)));
    assert_eq!(list.request["append"], false);
    let generation = list.request["generation"].clone();
    assert!(!list.step(more(true)), "the first page is under way");
    assert!(list.answer(&generation, &["a", "b"], json!(1)));
    assert!(!list.answer(&generation, &["z"], json!(1)), "it is there");
    assert!(list.step(more(false)));
    let request = json!({ "generation": generation, "after": 1, "shown": null, "append": true });
    assert_eq!(list.request, request);

    assert!(list.answer(&generation, &["b", "a"], json!(2)));
    assert_eq!(list.titles(), "ab");
    assert_eq!(list.state["failed"], "more");
    assert!(!list.step(more(false)) && list.step(more(true)));
    list.step(json!({ "step": "stop" }));
    assert!(!list.answer(&generation, &["c"], Value::Null));
    list.step(json!({ "step": "fail", "generation": generation, "not_found": true }));
    assert_eq!(list.state["accepted"], false);
    assert_eq!(list.state["count"], 2);
    assert!(list.state["loading"].is_null());

    assert!(list.step(more(false)));
    assert_eq!(list.request["after"], 2);
    let generation = list.request["generation"].clone();
    assert!(list.answer(&generation, &["b", "c"], Value::Null));
    assert_eq!(list.titles(), "abc");
    assert!(list.state["failed"].is_null() && !list.step(more(true)));
}

#[test]
fn a_failed_read_waits_for_a_retry_and_a_missing_grid_has_none() {
    let mut list = Driven::new(GridList::default());
    list.step(begin(false));
    list.fail(false);
    assert_eq!(list.state["failed"], "first");
    assert_eq!(list.state["loaded"], false);
    assert!(!list.step(more(true)));

    assert!(list.step(begin(false)) && list.state["failed"].is_null());
    list.answer(&json!(2), &["a"], json!(1));
    list.step(more(false));
    list.fail(false);
    assert_eq!(list.state["failed"], "more");
    assert_eq!(list.titles(), "a");
    assert!(!list.step(more(false)) && list.step(more(true)));

    list.fail(true);
    assert!(list.list.is_unavailable());
    assert_eq!(list.state["has_more"], false);
    assert!(!list.step(more(true)));
    list.step(begin(false));
    assert!(!list.list.is_unavailable());
}

#[test]
fn a_new_query_clears_the_cards_or_keeps_them_until_its_own_are_there() {
    let mut list = Driven::new(GridList::default());
    list.step(begin(false));
    list.answer(&json!(1), &["a"], json!(1));
    list.step(favorite("a"));
    for (step, asks) in [
        (json!({ "step": "reset", "keep": true }), false),
        (begin(true), true),
    ] {
        assert_eq!(list.step(step), asks);
        assert!(!list.answer(&json!(1), &["z"], Value::Null));
        assert_eq!(list.titles(), "a");
        assert_eq!(list.state["has_more"], false);
    }
    list.step(restore("a"));
    assert!(!list.card("a").favorite);
    assert!(list.answer(&json!(3), &["b"], Value::Null));
    assert_eq!(list.titles(), "b");

    list.step(begin(false));
    assert_eq!(list.state["has_page"], false);
    assert_eq!(list.state["count"], 0);
    list.answer(&json!(4), &[], Value::Null);
    assert_eq!(list.state["has_page"], true);
    assert_eq!(list.state["loaded"], true);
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
    list.step(begin(false));
    let answer = json!({ "step": "apply", "generation": 1, "next": 1, "digest": "",
        "unchanged": false });
    list.try_step(answer.clone(), Some(&page)).unwrap();
    assert_eq!(list.titles(), "aaa");
    list.step(more(false));
    assert!(list.try_step(answer, Some(&page)).is_err());
}

#[test]
fn an_edit_and_its_rollback_leave_the_paging_alone() {
    let mut list = Driven::new(GridList::default());
    list.step(begin(false));
    list.answer(&json!(1), &["a", "b"], json!(1));
    list.step(favorite("a"));
    let accepted = list.card("a");
    let mut watched = favorite("a");
    watched["played"] = json!(true);
    list.step(watched);
    assert!(list.card("a").played && accepted.favorite && !accepted.played);
    assert_eq!(list.state["has_more"], true);
    // Only the last edit is taken back.
    list.step(restore("a"));
    assert!(Arc::ptr_eq(&list.card("a"), &accepted));
    assert_eq!(list.shown, 4);
    for nothing in [restore("a"), restore("b"), restore("x"), favorite("x")] {
        list.step(nothing);
        assert_eq!((list.shown, list.titles().as_str()), (4, "ab"));
    }
}

/// A grid on the server, its titles page by page. A page's digest is its titles, its `next` the number of the one after it.
struct Server(&'static [&'static [&'static str]]);

impl Server {
    /// Reads the first `pages` pages, as scrolling does.
    fn list(&self, pages: usize) -> Driven {
        let mut list = Driven::new(GridList::default());
        list.step(begin(false));
        self.serve(&mut list);
        for _ in 1..pages {
            list.step(more(false));
            self.serve(&mut list);
        }
        assert_eq!(list.titles(), self.0[..pages].concat().concat());
        list
    }

    /// Answers the list's last request; gives the page it was for and whether its digest came along.
    fn serve(&self, list: &mut Driven) -> (usize, bool) {
        let request = list.request.clone();
        let number = request["after"].as_u64().unwrap_or(0) as usize;
        assert_eq!(request["append"], number > 0);
        let titles = self.0[number];
        let next = json!((number + 1 < self.0.len()).then_some(number + 1));
        let shown = request["shown"].as_str();
        if shown == Some(&*titles.concat()) {
            list.step(
                json!({ "step": "apply", "generation": request["generation"], "next": next,
                "digest": shown, "unchanged": true }),
            );
            assert_eq!(list.state["accepted"], true);
        } else {
            assert!(list.answer(&request["generation"], titles, next));
        }
        (number, shown.is_some())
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
        // The first answer hands out the cards it starts with.
        assert_eq!((list.titles().as_str(), list.shown), ("abcdef", 1));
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
    while list.step(more(false)) {
        server.serve(&mut list);
    }
    assert_eq!(list.titles(), "abcxyz");
    assert!(list.state["failed"].is_null());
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
    assert_eq!(list.state["failed"], "more");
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
    assert_eq!(list.state["failed"], "more");
}

#[test]
fn an_edited_page_is_read_whole() {
    let mut on_screen = FOUR.list(3);
    on_screen.step(favorite("c"));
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
        list.step(favorite(title));
    }
    server.serve(&mut list);
    server.read_on(&mut list, Some("d"));
    assert_eq!(list.titles(), "abcxdy");
    for title in ["a", "c", "d"] {
        assert!(list.card(title).favorite, "{title}");
        list.step(restore(title));
        assert!(!list.card(title).favorite, "{title}");
    }

    // One the server refused meanwhile is not made again, nor one from after the read on a later page.
    let mut list = Driven::new(on_screen.list.refresh());
    list.again(Some("c"));
    list.step(favorite("c"));
    list.step(restore("c"));
    server.serve(&mut list);
    server.read_on(&mut list, Some("c"));
    assert_eq!(list.titles(), "abcx");
    list.step(favorite("e"));
    while list.step(more(false)) {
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

    list.step(more(false));
    for unchanged in [true, false] {
        let answer = json!({ "step": "apply", "generation": 1, "next": null, "digest": "",
            "unchanged": unchanged });
        assert!(list.try_step(answer, None).is_err());
    }
    assert!(list.answer(&json!(1), &["c"], Value::Null));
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
