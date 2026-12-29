//! The page against a server.

mod samples;
mod to_request;

use bale_core::http_request::Failure;
use bale_core::test_http::Reply;
use serde_json::{Value, json};
use ui::grid_content::{Clear, More, State};
use ui::icon::Icon;
use ui::input::Action;
use ui::text_entry::{Caret, Kind, Scope};

use super::*;
use crate::card_menu::CardAction;
use crate::test_visit::grid::{Focus, GridScreen};
use crate::test_visit::{self, attach};

type Visit = test_visit::Visit<SearchPage, GridScreen, Library>;

/// What the server has: a string a page and a letter a title. None: it can't be read.
struct Library {
    kinds: Option<Vec<&'static str>>,
    pages: Vec<Option<&'static str>>,
    total: Option<i64>,
    is_total_exact: bool,
    /// The ids, which are also the names.
    people: Vec<&'static str>,
    /// The pages of titles that can be requested.
    to_request: Vec<Option<Value>>,
    /// What it says to a request, sent or cancelled.
    request: Value,
}

impl test_visit::Library for Library {
    fn answer(&self, target: &str, _: &[u8]) -> Reply {
        let ok = |body: Value| Reply::Full {
            status: 200,
            headers: Vec::new(),
            body: body.to_string().into_bytes(),
        };
        let part = |name: &str| {
            target
                .split(['?', '&'])
                .find_map(|part| part.strip_prefix(name))
        };
        if target.contains("/user/libraries") {
            let Some(kinds) = &self.kinds else {
                return Reply::status(500);
            };
            let libraries: Vec<_> = kinds.iter().map(|kind| json!({ "type": kind })).collect();
            return ok(json!({ "items": libraries }));
        }
        if target.contains("/capabilities") {
            return ok(json!({ "people_media_scope": true }));
        }
        if target.contains("/catalog/people") {
            let person = |id: &&str| json!({ "id": id, "name": id, "photo_url": format!("/{id}.jpg?exp=9") });
            let people: Vec<_> = self.people.iter().map(person).collect();
            return ok(json!({ "items": people }));
        }
        if target.contains("/requests") {
            return to_request::answer(self, target, part("page="));
        }
        let number: usize = part("cursor=").map_or(0, |cursor| cursor.parse().unwrap());
        let Some(titles) = self.pages[number] else {
            return Reply::status(500);
        };
        let has_more = number + 1 < self.pages.len();
        let items = titles.chars().map(|title| {
            let kind = match title {
                'z' => "audiobook",
                'e' => "episode",
                _ => "movie",
            };
            json!({ "content_id": title, "type": kind, "title": title,
                "series_id": (kind == "episode").then_some("the series") })
        });
        ok(
            json!({ "items": items.collect::<Vec<_>>(), "total": self.total, "total_exact": self.is_total_exact,
            "page": { "has_more": has_more, "next_cursor": has_more.then(|| (number + 1).to_string()) } }),
        )
    }
}

impl Visit {
    /// The page is on screen, and a server with these titles.
    fn open(pages: &[&'static str]) -> Self {
        let mut visit = Self::new(pages);
        visit.enter();
        visit
    }

    fn new(pages: &[&'static str]) -> Self {
        let library = Library {
            kinds: Some(vec!["movies", "tv"]),
            pages: pages.iter().copied().map(Some).collect(),
            total: None,
            is_total_exact: false,
            people: Vec::new(),
            to_request: Vec::new(),
            request: Value::Null,
        };
        Self::of(SearchPage::default(), library)
    }

    /// The page after a search.
    fn found(pages: &[&'static str]) -> Self {
        let mut visit = Self::open(pages);
        visit.search("x");
        visit
    }

    fn hold(&mut self, pages: &[&'static str]) {
        self.library().pages = pages.iter().copied().map(Some).collect();
    }

    /// The field's text is this now.
    fn enter_text(&mut self, text: &str) {
        let is_in_field = self.is_in_field();
        self.go_up();
        self.type_in(text);
        if !is_in_field {
            self.go_down();
        }
    }

    /// Up from the page to the field, if focus isn't there.
    fn go_up(&mut self) {
        if !self.is_in_field() {
            assert!(self.go_on(Action::Up));
        }
    }

    fn is_in_field(&self) -> bool {
        assert_eq!(self.typing.is_some(), self.page.is_beside());
        self.typing.is_some()
    }

    /// Types, and waits for the search to start.
    fn search(&mut self, text: &str) {
        self.enter_text(text);
        self.time_up();
    }

    /// Down from the field, onto the chosen filter.
    fn go_down(&mut self) {
        assert!(self.press_beside(Action::Down));
    }

    /// From the field to a card, with this one as the last on screen.
    fn go_to(&mut self, index: usize, last_visible: usize) {
        if self.is_in_field() {
            self.go_down();
        }
        self.screen.focus = Focus::Card(index);
        let name = self.screen.items[index].name.clone();
        self.drawn(grid_content::Event::Focus {
            index: Some(index),
            last_visible: Some(last_visible),
            name,
        });
    }

    fn people(&self) -> Vec<&str> {
        let people = self.screen.people.iter();
        people.map(|person| person.name.as_str()).collect()
    }

    fn searches(&self) -> Vec<String> {
        let mut requests = self.requests();
        requests.retain(|request| request.contains("source=query"));
        requests
    }

    fn hint(&self) -> &str {
        match &self.screen.state {
            State::Empty { hint, .. } => hint,
            state => panic!("{state:?}"),
        }
    }

    fn placeholder(&self) -> &str {
        &self.fields[0].0.placeholder
    }

    fn clear(&self) -> Clear {
        let field = self.screen.header.field.expect("there is a field");
        assert!(field.width > 0.0);
        field.clear
    }

    /// The answers come in another order.
    fn answer_last(&mut self) {
        let call = self.waiting.pop().unwrap();
        self.waiting.insert(0, call);
        self.answer();
    }
}

#[test]
fn the_page_opens_on_its_field() {
    let visit = Visit::open(&["a"]);
    assert_eq!(
        visit.asked[0],
        Request::Page {
            title: "Search".to_owned()
        }
    );
    assert!(visit.is_in_field());
    assert_eq!(visit.pills(), ["All", "Movies", "Series"]);
    assert_eq!(visit.heading(), "Search your library");
    assert_eq!(visit.hint(), "Find movies and series in one place.");
    assert_eq!(visit.placeholder(), "Search movies and series");
    assert_eq!((visit.count(), visit.titles().as_str()), (None, ""));
    assert!(visit.searches().is_empty());
}

#[test]
fn a_search_starts_when_the_typing_pauses() {
    let mut visit = Visit::open(&["ab"]);
    assert_eq!(visit.clear(), Clear::Hidden);
    visit.enter_text("a");
    assert_eq!(visit.clear(), Clear::Shown);
    visit.enter_text(" a film ");
    assert!(visit.searches().is_empty());
    // Not "No matches": nobody has looked yet.
    assert_eq!(visit.count(), Some("Searching…"));
    assert_eq!(visit.screen.state, State::Loading);
    visit.time_up();
    let [search] = &visit.searches()[..] else {
        panic!("{:?}", visit.searches());
    };
    for part in ["q=a%20film&", "limit=40", "poster_width=276"] {
        assert!(search.contains(part), "{part} in {search}");
    }
    assert!(!search.contains("type="));
    assert_eq!(
        (visit.titles().as_str(), visit.count()),
        ("ab", Some("2 results"))
    );
    assert_eq!(visit.screen.state, State::Content);
    assert!(visit.is_in_field());
}

#[test]
fn an_old_pause_starts_nothing() {
    let mut visit = Visit::open(&["ab"]);
    visit.enter_text("a");
    let (timer, ticket) = visit.waits.pop().unwrap();
    visit.enter_text("ab");
    visit.step(Event::TimeUp { timer, ticket });
    assert!(visit.searches().is_empty());
    visit.enter_text("");
    visit.time_up();
    assert!(visit.searches().is_empty());
}

#[test]
fn spaces_around_it_are_the_same_search() {
    let mut visit = Visit::found(&["ab"]);
    visit.enter_text("x ");
    assert!(visit.waits.is_empty());
    assert_eq!(
        (visit.titles().as_str(), visit.count()),
        ("ab", Some("2 results"))
    );
}

#[test]
fn the_titles_stay_until_the_next_search_has_its_own() {
    let mut visit = Visit::found(&["ab"]);
    visit.library().people = vec!["Ann"];
    visit.search("y");
    assert_eq!(visit.people(), ["Ann"]);
    visit.is_slow = true;
    visit.enter_text("z");
    // People go at once: whoever is there now may not be who is looked for.
    assert_eq!((visit.titles().as_str(), visit.people().len()), ("ab", 0));
    assert_eq!(visit.count(), Some("Searching…"));
    visit.time_up();
    visit.hold(&["c"]);
    assert_eq!(visit.titles(), "ab");
    visit.answer();
    visit.answer();
    assert_eq!(
        (visit.titles().as_str(), visit.count()),
        ("c", Some("1 result"))
    );
}

#[test]
fn clear_takes_everything_away() {
    let mut visit = Visit::open(&["ab"]);
    visit.library().people = vec!["Ann"];
    visit.search("x");
    visit.enter_text("");
    assert_eq!((visit.titles().as_str(), visit.people().len()), ("", 0));
    assert_eq!(
        (visit.count(), visit.heading()),
        (None, "Search your library")
    );
}

#[test]
fn another_search_ends_the_one_before() {
    let mut visit = Visit::open(&["ab"]);
    visit.library().people = vec!["Ann"];
    visit.is_slow = true;
    visit.search("x");
    assert_eq!(visit.waiting.len(), 2);
    visit.enter_text("y");
    assert!(visit.waiting.is_empty());
    assert_eq!(visit.screen.state, State::Loading);
    visit.time_up();
    visit.press("Movies");
    assert_eq!(visit.count(), Some("Searching…"));
    assert_eq!(visit.waiting.len(), 2);
    visit.answer();
    visit.answer();
    assert_eq!((visit.titles().as_str(), visit.people().len()), ("ab", 1));
    assert_eq!(visit.searches().len(), 1);
}

#[test]
fn from_the_bar_focus_goes_to_the_field() {
    let mut visit = Visit::open(&["ab"]);
    visit.search("x");
    visit.go_down();
    assert!(!visit.is_in_field());
    visit.told(Told::Entered);
    assert!(visit.is_in_field());
}

#[test]
fn people_and_titles_come_in_any_order() {
    for people_first in [true, false] {
        let mut visit = Visit::open(&["ab"]);
        visit.library().people = vec!["Ann", "Bob"];
        visit.is_slow = true;
        visit.search("x");
        if people_first {
            visit.answer();
            assert_eq!((visit.titles().as_str(), visit.people().len()), ("", 2));
            assert_eq!(visit.screen.state, State::Loading);
        } else {
            visit.answer_last();
            assert_eq!((visit.titles().as_str(), visit.people().len()), ("ab", 0));
        }
        visit.answer();
        assert_eq!((visit.titles().as_str(), visit.people().len()), ("ab", 2));
        // Neither fails with the other.
        visit.search("y");
        visit.answer();
        visit.library().pages[0] = None;
        visit.answer();
        assert_eq!((visit.titles().as_str(), visit.people().len()), ("ab", 2));
        assert_eq!(visit.count(), Some("Couldn't update results"));
    }
}

#[test]
fn people_alone_are_an_answer() {
    let mut visit = Visit::open(&[""]);
    visit.library().people = vec!["Ann"];
    visit.is_slow = true;
    visit.search("Ann");
    // The titles are known first: it isn't "No matches" while people are still looked for.
    visit.answer_last();
    assert_eq!(
        (visit.count(), &visit.screen.state),
        (Some("Searching…"), &State::Loading)
    );
    visit.answer();
    assert_eq!(
        (visit.count(), &visit.screen.state),
        (Some("No matching titles"), &State::Content)
    );
    // Nor do people who can't be read hold the answer up.
    visit.search("Bob");
    visit.fail(ApiError::Unreadable);
    visit.answer();
    assert_eq!(visit.heading(), "No matches for “Bob”");
}

#[test]
fn nothing_found_says_what_to_try() {
    let visit = Visit::found(&[""]);
    assert_eq!(visit.heading(), "No matches for “x”");
    assert_eq!(visit.hint(), "Try a shorter title or a different filter.");
    assert_eq!(visit.count(), Some("No results"));
    assert!(visit.is_in_field());
}

#[test]
fn a_filter_searches_again_and_keeps_focus() {
    let mut visit = Visit::found(&["ab"]);
    visit.go_down();
    assert_eq!(visit.pill(), Some("All"));
    visit.hold(&["s"]);
    visit.library().total = Some(1200);
    visit.press("Series");
    assert!(visit.searches()[1].contains("type=series"));
    assert_eq!(
        (visit.titles().as_str(), visit.pill()),
        ("s", Some("Series"))
    );
    assert_eq!(visit.count(), Some("About 1,200 results"));
    visit.library().is_total_exact = true;
    visit.press("Series");
    assert_eq!(visit.count(), Some("1,200 results"));
    // Among all are titles that Bale doesn't show, which the server counts.
    visit.press("All");
    assert_eq!(visit.count(), Some("1 result"));
}

/// As every count of the app, with the separators of the viewer's region.
#[test]
fn a_large_count_is_grouped_as_in_the_viewers_region() {
    let mut visit = Visit::new(&["ab"]);
    visit.library().total = Some(1_284_567);
    visit.library().is_total_exact = true;
    let mut attach = attach();
    attach.thousands.separator = ".".to_owned();
    visit.enter_as(attach);
    visit.search("x");
    visit.press("Movies");
    assert_eq!(visit.count(), Some("1.284.567 results"));
}

#[test]
fn up_to_the_field_and_down_again_is_on_the_chosen_filter() {
    let mut visit = Visit::found(&["ab"]);
    visit.go_down();
    visit.press("Movies");
    visit.focus_card(1, 0);
    visit.go_up();
    assert_eq!(visit.pill(), Some("Movies"));
    visit.go_down();
    assert_eq!(visit.pill(), Some("Movies"));
    assert!(!visit.is_in_field());
}

#[test]
fn the_filters_follow_the_libraries() {
    let kinds = |kinds: &[&str], audiobooks| {
        let kinds: Vec<_> = kinds.iter().copied().map(str::to_owned).collect();
        offered(&kinds, audiobooks)
    };
    use Media::*;
    assert_eq!(kinds(&[], true), [All]);
    // Music alone is no reason to offer audiobooks.
    assert_eq!(kinds(&["music", "audio", "ebook"], true), [All]);
    assert_eq!(kinds(&["movies"], true), [All, Movies, Series]);
    assert_eq!(kinds(&["series"], true), [All, Movies, Series]);
    assert_eq!(kinds(&["audiobooks"], true), [All, Audiobooks]);
    assert_eq!(kinds(&["audiobooks"], false), [All]);
    let mixed = ["mixed", "audiobook"];
    assert_eq!(kinds(&mixed, true), [All, Movies, Series, Audiobooks]);
}

#[test]
fn a_search_starts_over_when_its_filter_is_not_offered() {
    let mut visit = Visit::new(&["ab"]);
    visit.library().kinds = Some(vec![" AUDIOBOOKS "]);
    visit.is_slow = true;
    visit.enter();
    let libraries = visit.waiting.remove(0);
    visit.is_slow = false;
    visit.search("x");
    visit.press("Movies");
    assert_eq!(visit.searches().len(), 2);
    visit.waiting.push(libraries);
    visit.answer();
    assert_eq!(visit.pills(), ["All", "Audiobooks"]);
    assert_eq!(visit.placeholder(), "Search audiobooks");
    assert_eq!(visit.page.chosen, ALL);
    assert_eq!(visit.searches().len(), 3);
}

#[test]
fn audiobooks_are_found_only_where_they_are_offered() {
    for (audiobooks, titles) in [(true, "az"), (false, "a")] {
        let mut visit = Visit::new(&["az"]);
        visit.library().kinds = Some(vec!["movies", "audiobooks"]);
        visit.is_slow = true;
        visit.enter_as(Attach {
            audiobooks,
            ..attach()
        });
        let libraries = visit.waiting.remove(0);
        visit.is_slow = false;
        visit.search("x");
        assert_eq!(visit.titles(), "a");
        // The search that is there starts over when that changes.
        visit.waiting.push(libraries);
        visit.answer();
        assert_eq!(visit.titles(), titles);
        assert_eq!(visit.searches().len(), if audiobooks { 2 } else { 1 });
    }
}

#[test]
fn unknown_libraries_are_asked_for_again_on_the_next_visit() {
    let mut visit = Visit::new(&["a"]);
    visit.library().kinds = None;
    visit.enter();
    assert_eq!(visit.pills(), ["All", "Movies", "Series"]);
    visit.library().kinds = Some(vec!["music"]);
    visit.come_back();
    assert_eq!(visit.pills(), ["All"]);
    let reads = visit.requests().len();
    visit.come_back();
    assert_eq!(visit.requests().len(), reads);
}

#[test]
fn a_failed_search_puts_focus_on_retry_unless_the_viewer_types() {
    let mut visit = Visit::open(&["ab"]);
    visit.library().pages[0] = None;
    visit.search("x");
    assert_eq!(visit.heading(), "Search is unavailable");
    assert_eq!(visit.count(), Some("Couldn't update results"));
    assert!(visit.is_in_field());
    visit.go_down();
    visit.press("Movies");
    assert_eq!(visit.screen.focus, Focus::Button);
    assert!(!visit.is_in_field());
    visit.library().pages[0] = Some("ab");
    visit.drawn(grid_content::Event::Retry);
    assert_eq!(
        (visit.titles().as_str(), visit.pill()),
        ("ab", Some("Movies"))
    );
}

#[test]
fn a_failed_search_keeps_the_titles_and_retry_starts_it_over() {
    let mut visit = Visit::found(&["ab", "c"]);
    visit.library().pages[0] = None;
    visit.search("y");
    assert_eq!(
        (visit.titles().as_str(), visit.screen.more),
        ("ab", More::Failed)
    );
    assert_eq!(visit.count(), Some("Couldn't update results"));
    // They are another search's, which doesn't go on.
    visit.go_to(1, 1);
    let searches = visit.searches().len();
    assert_eq!(searches, 2);
    visit.hold(&["d"]);
    visit.drawn(grid_content::Event::RetryMore);
    assert_eq!(
        (visit.titles().as_str(), visit.screen.more),
        ("d", More::Idle)
    );
}

#[test]
fn a_search_that_failed_starts_over_when_the_server_is_back() {
    let mut visit = Visit::open(&["ab"]);
    visit.library().pages[0] = None;
    visit.search("x");
    // Who is typing keeps the field, and who is on Retry gets the filter.
    for is_below in [false, true] {
        if is_below {
            visit.go_down();
            visit.press("Movies");
            assert_eq!(visit.screen.focus, Focus::Button);
        }
        let searches = visit.searches().len();
        visit.told(Told::ServerBack);
        assert_eq!(visit.searches().len(), searches + 1);
        assert_eq!(visit.heading(), "Search is unavailable");
        assert_eq!(visit.is_in_field(), !is_below);
    }
    visit.library().pages[0] = Some("ab");
    visit.told(Told::ServerBack);
    assert_eq!(
        (visit.titles().as_str(), visit.pill()),
        ("ab", Some("Movies"))
    );
    let requests = visit.requests().len();
    visit.told(Told::ServerBack);
    assert_eq!(visit.requests().len(), requests);
}

#[test]
fn a_next_page_that_failed_comes_when_the_server_is_back_and_on_a_return() {
    for by_return in [false, true] {
        let mut visit = Visit::found(&["ab", "c"]);
        visit.library().pages[1] = None;
        visit.go_to(0, 1);
        assert_eq!(visit.screen.more, More::Failed);
        visit.library().pages[1] = Some("c");
        if by_return {
            visit.come_back();
        } else {
            visit.told(Told::ServerBack);
        }
        assert_eq!(
            (visit.titles().as_str(), visit.count()),
            ("abc", Some("3 results"))
        );
    }
}

#[test]
fn people_who_were_not_found_for_want_of_an_answer_are_searched_for_again() {
    let mut visit = Visit::new(&["ab"]);
    visit.library().people = vec!["ann"];
    visit.enter();
    visit.is_slow = true;
    visit.search("x");
    let people = |call: &Call| matches!(call, Call::People { .. });
    let index = visit.waiting.iter().position(people).unwrap();
    visit.fail_at(index, ApiError::NoAnswer(Failure::Lost));
    while !visit.waiting.is_empty() {
        visit.answer();
    }
    let searches = visit.searches().len();
    visit.told(Told::ServerBack);
    assert_eq!(visit.waiting.len(), 1);
    visit.answer();
    assert_eq!(visit.screen.people.len(), 1);
    assert_eq!(visit.searches().len(), searches);
}

#[test]
fn the_next_page_comes_near_the_end_and_only_to_a_viewer_among_the_cards() {
    let first = "bcdfghijkl";
    let mut visit = Visit::found(&[first, "bmn"]);
    assert_eq!(visit.count(), Some("10+ results"));
    // The drawn page's own rule doesn't count.
    visit.near_end();
    visit.drawn(grid_content::Event::Focus {
        index: Some(0),
        last_visible: Some(9),
        name: String::new(),
    });
    assert_eq!(visit.titles(), first);
    visit.go_to(0, 3);
    assert_eq!(visit.titles(), first);
    visit.go_to(0, 4);
    // Each title once.
    assert_eq!(visit.titles(), "bcdfghijklmn");
    assert_eq!(visit.count(), Some("12 results"));
}

#[test]
fn a_failed_page_waits_for_retry() {
    let mut visit = Visit::found(&["ab", "c"]);
    visit.library().pages[1] = None;
    visit.go_to(0, 1);
    assert_eq!(
        (visit.titles().as_str(), visit.screen.more),
        ("ab", More::Failed)
    );
    assert_eq!(visit.count(), Some("Couldn't update results"));
    let searches = visit.searches().len();
    visit.go_to(1, 1);
    assert_eq!(visit.searches().len(), searches);
    visit.library().pages[1] = Some("c");
    visit.drawn(grid_content::Event::RetryMore);
    assert_eq!(
        (visit.titles().as_str(), visit.count()),
        ("abc", Some("3 results"))
    );
}

#[test]
fn a_page_that_adds_nothing_is_not_asked_for_over_and_over() {
    let mut visit = Visit::found(&["ab", "ab", "c"]);
    visit.go_to(0, 1);
    assert_eq!(visit.screen.more, More::Failed);
    let searches = visit.searches().len();
    visit.go_to(1, 1);
    assert_eq!(visit.searches().len(), searches);
}

#[test]
fn a_result_opens_its_title_and_a_return_shows_its_card() {
    let mut visit = Visit::found(&["abe"]);
    visit.go_to(1, 2);
    visit.focus_card(2, 1);
    let title = Request::Title {
        content_id: "the series".to_owned(),
        kind: Some("series".to_owned()),
        library: None,
    };
    assert_eq!(visit.activate(2), Some(title));
    let searches = visit.searches().len();
    visit.come_back();
    assert_eq!(
        (visit.screen.focus, visit.screen.line, visit.is_in_field()),
        (Focus::Card(2), 1, false)
    );
    assert_eq!(visit.searches().len(), searches);
    // The place is of that one return.
    visit.press("Movies");
    assert_eq!(visit.pill(), Some("Movies"));
    visit.come_back();
    assert!(visit.is_in_field());
    // Focus comes back to where it was when nothing was opened.
    visit.go_down();
    visit.told(Told::RestoreFocus);
    assert!(!visit.is_in_field());
}

#[test]
fn a_person_opens_and_a_return_is_on_them() {
    let mut visit = Visit::open(&["ab"]);
    visit.library().people = vec!["Ann", "Bob"];
    visit.search("x");
    visit.go_down();
    visit.screen.focus = Focus::Person(1);
    visit.tell_focus();
    visit.asked.clear();
    visit.drawn(grid_content::Event::Person { index: 1 });
    let person = Request::Person {
        person_id: "Bob".to_owned(),
    };
    assert_eq!(visit.asked.pop(), Some(person));
    visit.come_back();
    assert_eq!(
        (visit.screen.focus, visit.is_in_field()),
        (Focus::Person(1), false)
    );
    // While the page leaves, focus can fall on a card or a portrait. It is still that person.
    visit.focus_card(0, 0);
    visit.come_back();
    assert_eq!(visit.screen.focus, Focus::Person(1));
}

#[test]
fn a_visit_that_ended_early_goes_on_where_it_was() {
    let mut visit = Visit::open(&["ab"]);
    visit.library().people = vec!["Ann"];
    // Before the pause was over.
    visit.enter_text("x");
    visit.come_back();
    assert_eq!((visit.titles().as_str(), visit.people().len()), ("ab", 1));
    assert_eq!(visit.field_text(FIELD), "x");
    // With the titles there, and the people on their way.
    visit.is_slow = true;
    visit.search("y");
    visit.answer_last();
    visit.is_slow = false;
    let searches = visit.searches().len();
    visit.come_back();
    assert_eq!((visit.titles().as_str(), visit.people().len()), ("ab", 1));
    assert_eq!(visit.searches().len(), searches);
}

#[test]
fn a_return_asks_only_for_what_is_missing() {
    let mut visit = Visit::open(&["ab"]);
    visit.library().people = vec!["Ann", "Bob"];
    visit.library().pages = vec![None];
    visit.search("x");
    assert!(matches!(visit.screen.state, State::Error { .. }));
    // Down goes to the people.
    visit.go_down();
    visit.screen.focus = Focus::Person(1);
    visit.tell_focus();
    visit.drawn(grid_content::Event::Person { index: 1 });
    visit.hold(&["ab"]);
    let looked_for_people = |visit: &Visit| {
        let requests = visit.requests();
        let people = requests.iter().filter(|r| r.contains("/catalog/people"));
        people.count()
    };
    let before = looked_for_people(&visit);
    visit.is_slow = true;
    visit.come_back();
    // The people are still there, and focus is on the one who was opened.
    assert_eq!(visit.people(), ["Ann", "Bob"]);
    assert_eq!(
        (visit.screen.focus, visit.is_in_field()),
        (Focus::Person(1), false)
    );
    visit.is_slow = false;
    visit.answer();
    assert_eq!(visit.titles(), "ab");
    assert_eq!(looked_for_people(&visit), before);
}

#[test]
fn the_photos_go_by_their_keys() {
    let mut visit = Visit::open(&["ab"]);
    visit.library().people = vec!["Ann"];
    visit.search("x");
    let photo = visit.screen.people[0].picture.clone().unwrap();
    assert!(!photo.contains("exp"));
    let event = grid_content::Event::WantPictures(vec![photo, "unknown".to_owned()]);
    let steps = visit.page.step(Event::Drawn { event, place: 0 });
    let [Step::Pictures(pictures)] = &steps[..] else {
        panic!("{steps:?}");
    };
    let address = pictures[0].1.as_ref().unwrap();
    assert_eq!(
        address.url(),
        format!("{}/Ann.jpg?exp=9", visit.server.base)
    );
    assert_eq!(pictures[1], ("unknown".to_owned(), None));
}

#[test]
fn a_card_that_rests_is_read_ahead_and_its_menu_changes_it() {
    let mut visit = Visit::found(&["ae"]);
    visit.go_to(1, 1);
    let series = TitleArguments::for_page("the series".to_owned(), None);
    assert_eq!(visit.rested(), Some(series));
    assert_eq!(visit.card_flags().unwrap().content_id, "e");
    visit.is_slow = true;
    visit.change_card(CardAction::Watched);
    assert!(visit.screen.items[1].face.watched);
    visit.fail_change(ApiError::NoAnswer(Failure::Timeout));
    assert!(!visit.screen.items[1].face.watched);
    visit.go_up();
    assert_eq!(visit.offered(), None);
}

#[test]
fn a_search_without_an_answer_can_be_left_and_entered() {
    let mut visit = Visit::open(&["ab"]);
    visit.is_slow = true;
    visit.search("x");
    visit.answer();
    visit.fail(ApiError::NoAnswer(Failure::Timeout));
    assert_eq!(visit.heading(), "Search is unavailable");
    visit.is_slow = false;
    visit.come_back();
    assert_eq!(visit.titles(), "ab");
}

#[test]
fn another_viewers_page_reads_nothing() {
    let mut visit = Visit::new(&["ab"]);
    visit.enter_as(Attach {
        current: false,
        ..attach()
    });
    assert_eq!(visit.typing, None);
    let (id, text) = (FIELD.to_owned(), "x".to_owned());
    visit.step(Event::Field(Notice::Text { id, text }));
    assert!(visit.requests().is_empty() && visit.waits.is_empty());
}

// ---- The field and Clear

fn focused_field(text: &str) -> Request {
    Request::FocusedField {
        name: "Search movies and series".to_owned(),
        text: text.to_owned(),
        is_password: false,
        takes_text: true,
    }
}

#[test]
fn the_field_takes_any_text_and_moves_its_own_caret() {
    let visit = Visit::open(&["a"]);
    let [(field, _)] = &visit.fields[..] else {
        panic!("{:?}", visit.fields);
    };
    assert_eq!((field.kind, field.icon), (Kind::Search, Some(Icon::Search)));
    let spec = &field.spec;
    assert_eq!((spec.scope, spec.caret), (Scope::Search, Caret::Always));
    assert_eq!(spec.limit, 4096);
    assert!(spec.enabled && spec.opens && !spec.password);
    // Focus alone doesn't open the keyboard.
    assert!(!visit.is_keyboard_up);
    assert!(visit.asked.contains(&focused_field("")));
}

#[test]
fn clear_is_right_of_the_text_and_opens_the_keyboard() {
    let mut visit = Visit::open(&["ab"]);
    // Nothing to clear yet.
    assert!(visit.press_beside(Action::Right));
    assert!(visit.is_in_field());
    visit.search("x");
    assert!(visit.press_beside(Action::Right));
    assert_eq!(
        (visit.clear(), visit.typing.as_ref()),
        (Clear::Focused, None)
    );
    assert_eq!(visit.said.last(), Some(&(None, "Clear search".to_owned())));
    // Right stays on it, Left goes back to the text.
    assert!(visit.press_beside(Action::Right));
    assert_eq!(visit.clear(), Clear::Focused);
    assert!(visit.press_beside(Action::Left));
    assert_eq!((visit.clear(), visit.is_in_field()), (Clear::Shown, true));
    assert!(visit.press_beside(Action::Right));
    visit.asked.clear();
    assert!(visit.press_beside(Action::Select));
    assert!(visit.is_in_field() && visit.is_keyboard_up);
    assert_eq!(
        (visit.field_text(FIELD), visit.clear()),
        ("", Clear::Hidden)
    );
    assert_eq!(visit.heading(), "Search your library");
    assert_eq!(visit.asked.last(), Some(&focused_field("")));
}

#[test]
fn down_from_clear_is_the_chosen_filter() {
    let mut visit = Visit::found(&["ab"]);
    visit.press_beside(Action::Right);
    visit.go_down();
    assert_eq!((visit.pill(), visit.clear()), (Some("All"), Clear::Shown));
    assert_eq!(visit.said.last(), Some(&(None, "All".to_owned())));
}

/// BK-4.
#[test]
fn back_is_the_field_first_and_then_leaves() {
    let mut visit = Visit::found(&["ab"]);
    visit.go_to(1, 1);
    assert!(visit.go_on(Action::Back));
    assert!(visit.is_in_field());
    assert_eq!(visit.pill(), Some("All"));
    for key in [Action::Back, Action::Up] {
        assert!(!visit.press_beside(key));
        visit.press_beside(Action::Right);
        assert!(!visit.press_beside(key));
        visit.press_beside(Action::Left);
    }
    // From the shell's bar it is the shell's, wherever focus was here.
    visit.go_down();
    visit.step(Event::HostFocus(false));
    assert!(!visit.go_on(Action::Back));
}

#[test]
fn typing_ends_with_the_hosts_focus_and_comes_back_with_it() {
    let mut visit = Visit::open(&["ab"]);
    visit.enter_text("x");
    visit.step(Event::HostFocus(false));
    assert_eq!(visit.typing, None);
    visit.asked.clear();
    visit.told(Told::RestoreFocus);
    assert_eq!(visit.asked, [Request::FocusPage, focused_field("x")]);
    // From the bar it is the field again, not Clear.
    visit.press_beside(Action::Right);
    visit.step(Event::HostFocus(false));
    assert_eq!(visit.clear(), Clear::Shown);
    visit.step(Event::HostFocus(true));
    assert_eq!(visit.typing.as_deref(), Some(FIELD));
}

#[test]
fn a_screen_reader_can_type() {
    let mut visit = Visit::open(&["ab"]);
    visit.told(Told::FieldText {
        text: "x".to_owned(),
    });
    visit.time_up();
    assert_eq!(
        (visit.field_text(FIELD), visit.titles().as_str()),
        ("x", "ab")
    );
    visit.go_down();
    visit.told(Told::FieldText {
        text: "y".to_owned(),
    });
    assert_eq!(visit.field_text(FIELD), "x");
}
