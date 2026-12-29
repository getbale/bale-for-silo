//! The titles that the viewer can request, against a server that finds some.

use bale_core::api::{Api, Stop};
use bale_core::request_calls::{
    CreateArguments, NewRequest, Outcome, RequestArguments, ViewerArguments,
};
use ui::access::InRow;
use ui::card::Mark;
use ui::card_press::CardPress;

use super::*;

const VIEWER: u64 = 1;
const PENDING: &str = "Requested · Pending";

/// The server's part for requests.
pub fn answer(library: &Library, target: &str, page: Option<&str>) -> Reply {
    let body = if target.contains("/requests/status") {
        json!({ "requests_enabled": true, "allowed": true, "state": "available" })
    } else if target.contains("/requests/search") {
        let number: usize = page.unwrap().parse().unwrap();
        let Some(titles) = &library.to_request[number - 1] else {
            return Reply::status(500);
        };
        json!({ "page": number, "total_pages": library.to_request.len(), "results": titles })
    } else {
        library.request.clone()
    };
    Reply::Full {
        status: 200,
        headers: Vec::new(),
        body: body.to_string().into_bytes(),
    }
}

/// Movies that can be requested.
fn titles(ids: impl IntoIterator<Item = i64>) -> Value {
    ids.into_iter().map(|id| title(id, "unavailable")).collect()
}

fn title(id: i64, availability: &str) -> Value {
    json!({
        "media_type": "movie", "tmdb_id": id, "title": format!("Title {id}"), "year": 2020,
        "poster_path": format!("/{id}.jpg"), "availability": availability, "request": { "requestable": true },
        "library_content_id": (availability != "unavailable").then(|| format!("l{id}")),
    })
}

/// The viewer's request for a title, as the server confirms it.
fn request(id: i64, state: &str, outcome: &str) -> Value {
    json!({
        "id": format!("r{id}"), "media_type": "movie", "tmdb_id": id, "title": format!("Title {id}"), "state": state,
        "status": state, "outcome": outcome, "created_at": "2026-01-02T03:04:05Z",
        "library_content_id": (state == "available").then(|| format!("l{id}")),
    })
}

impl Visit {
    /// The page of a viewer whose requests the server takes, with these titles in the library and these to request.
    fn wanting(pages: &[&'static str], to_request: impl IntoIterator<Item = Value>) -> Self {
        let mut visit = Self::new(pages);
        visit.want(to_request);
        visit.enter_wanting();
        visit
    }

    fn want(&mut self, to_request: impl IntoIterator<Item = Value>) {
        self.library().to_request = to_request.into_iter().map(Some).collect();
    }

    fn enter_wanting(&mut self) {
        self.enter_as(Attach {
            requester: Some(VIEWER),
            ..attach()
        });
    }

    /// Off the screen and back, with the server taking requests still.
    fn return_wanting(&mut self) {
        self.leave();
        self.enter_wanting();
    }

    /// The numbers of the rail's titles.
    fn rail(&self) -> Vec<i64> {
        numbers(&self.screen.requests)
    }

    fn wanted_searches(&self) -> Vec<String> {
        let mut requests = self.requests();
        requests.retain(|request| request.contains("/requests/search"));
        requests
    }

    /// Focus goes to this title of the rail, in this slot of it.
    fn go_to_rail(&mut self, index: usize, slot: usize) {
        if self.is_in_field() {
            self.go_down();
        }
        self.screen.focus = Focus::Request(index);
        self.screen.line = slot;
        self.tell_focus();
    }

    /// Select on this title of the rail, and what the page asks for with it.
    fn open_from_rail(&mut self, index: usize) -> Option<Request> {
        self.asked.clear();
        let id = self.screen.requests[index].id.clone();
        self.drawn(grid_content::Event::Request { index, id });
        self.asked.pop()
    }

    /// The shell asks whether the server takes requests from the viewer.
    fn ask_for_status(&self) {
        let stop = Stop::default();
        let viewer = ViewerArguments { viewer: VIEWER };
        request_calls::status(self.of_other_page(&stop), &self.memory.requests, &viewer).unwrap();
    }

    /// The viewer requests the title on another page, and the server says this.
    fn request(&self, id: i64, answer: Value) {
        self.library().request = answer;
        let stop = Stop::default();
        let title = NewRequest {
            media_type: "movie".into(),
            tmdb_id: id,
            title: format!("Title {id}"),
            backdrop_path: None,
            imdb_id: None,
            overview: None,
            poster_path: None,
            tvdb_id: None,
            year: None,
        };
        let arguments = CreateArguments {
            viewer: VIEWER,
            title,
        };
        let made =
            request_calls::create(self.of_other_page(&stop), &self.memory.requests, &arguments);
        assert_eq!(made.unwrap(), Outcome::Done);
    }

    fn cancel(&self, id: i64) {
        self.library().request = request(id, "cancelled", "cancelled");
        let stop = Stop::default();
        let arguments = RequestArguments {
            viewer: VIEWER,
            id: format!("r{id}"),
        };
        let made =
            request_calls::cancel(self.of_other_page(&stop), &self.memory.requests, &arguments);
        assert_eq!(made.unwrap(), Outcome::Done);
    }

    fn of_other_page<'a>(&'a self, stop: &'a Stop) -> Api<'a> {
        Api {
            server: &self.server.base,
            headers: &[],
            stop,
        }
    }

    /// The place of the only call of this kind among those that wait.
    fn waits_for(&self, name: &str) -> usize {
        let mut waiting = self.waiting.iter();
        let index = waiting.position(|call| page::Call::name(call) == name);
        index.unwrap_or_else(|| panic!("{name} in {:?}", self.waiting))
    }

    fn answer_of(&mut self, name: &str) {
        self.answer_at(self.waits_for(name));
    }
}

fn numbers(items: &[grid_content::Item]) -> Vec<i64> {
    let number = |item: &grid_content::Item| item.id.rsplit(':').next().unwrap().parse().unwrap();
    items.iter().map(number).collect()
}

fn marks(items: &[grid_content::Item]) -> Vec<bool> {
    let marks = items.iter().map(|item| item.face.mark);
    marks.map(|mark| mark == Some(Mark::Requested)).collect()
}

fn request_page(id: i64) -> Request {
    Request::RequestTitle {
        media_type: "movie".into(),
        tmdb_id: id,
    }
}

fn library_page(id: i64) -> Request {
    Request::Title {
        content_id: format!("l{id}"),
        kind: None,
        library: None,
    }
}

// ---- Where the server takes no requests

#[test]
fn without_requests_search_is_as_it_was() {
    let mut visit = Visit::open(&["ab"]);
    visit.want([titles(1..=3)]);
    visit.search("harbor");
    assert_eq!(visit.pills(), ["All", "Movies", "Series"]);
    assert!(visit.wanted_searches().is_empty() && visit.rail().is_empty());
    // Nor does it say what it can't do.
    visit.hold(&[""]);
    visit.search("mill");
    assert_eq!(visit.hint(), "Try a shorter title or a different filter.");
    assert!(visit.page.describe().contains("requests=0"));
}

#[test]
fn requests_can_begin_and_end_while_search_is_on_screen() {
    let mut visit = Visit::open(&["ab"]);
    visit.want([titles(1..=3)]);
    visit.search("harbor");
    visit.go_to(1, 1);
    let searches = visit.searches().len();
    let viewer = Some(VIEWER);
    visit.told(Told::Requester { viewer });
    assert_eq!(visit.pills(), ["All", "Movies", "Series", "Request"]);
    // The search that is there finds them too, and nothing else is read or moved.
    assert_eq!(visit.rail(), [1, 2, 3]);
    assert_eq!(visit.screen.focus, Focus::Card(1));
    // The same again changes nothing.
    visit.told(Told::Requester { viewer });
    assert_eq!(visit.wanted_searches().len(), 1);
    visit.told(Told::Requester { viewer: None });
    assert_eq!(visit.pills(), ["All", "Movies", "Series"]);
    assert!(visit.rail().is_empty());
    assert_eq!(visit.searches().len(), searches);
    // The filter that goes away is All again.
    visit.told(Told::Requester { viewer });
    visit.press("Request");
    visit.told(Told::Requester { viewer: None });
    assert_eq!((visit.page.chosen, &*visit.titles()), (ALL, "ab"));
    // Also when that was while another page was on screen.
    visit.told(Told::Requester { viewer });
    visit.press("Request");
    visit.come_back();
    assert_eq!((visit.page.chosen, &*visit.titles()), (ALL, "ab"));
}

#[test]
fn a_search_that_has_not_begun_is_not_begun_by_requests() {
    let mut visit = Visit::open(&["ab"]);
    visit.want([titles(1..=3)]);
    visit.enter_text("harbor");
    let viewer = Some(VIEWER);
    visit.told(Told::Requester { viewer });
    assert!(visit.wanted_searches().is_empty());
    visit.time_up();
    assert_eq!((visit.wanted_searches().len(), visit.rail().len()), (1, 3));
}

// ---- The search (PM-Search-3)

#[test]
fn both_searches_run_at_once_and_neither_waits_for_the_other() {
    for to_request_first in [true, false] {
        let mut visit = Visit::wanting(&["ab"], [titles(1..=2)]);
        visit.is_slow = true;
        visit.search("harbor");
        assert_eq!(visit.waiting.len(), 3);
        if to_request_first {
            visit.answer_of("search requests");
            // The rail comes when nothing can come above it any more.
            assert!(visit.rail().is_empty());
            visit.answer_of("search titles");
        } else {
            visit.answer_of("search titles");
            assert_eq!((&*visit.titles(), visit.rail().len()), ("ab", 0));
            assert_eq!(visit.count(), Some("2 results"));
            visit.answer_of("search requests");
        }
        assert_eq!((&*visit.titles(), visit.rail()), ("ab", vec![1, 2]));
        assert_eq!(visit.count(), Some("2 results"));
    }
}

#[test]
fn neither_search_fails_with_the_other() {
    let mut visit = Visit::wanting(&["ab"], [titles(1..=2)]);
    visit.library().to_request = vec![None];
    visit.search("harbor");
    assert_eq!((&*visit.titles(), visit.rail().len()), ("ab", 0));
    assert_eq!(visit.count(), Some("2 results"));
    assert_eq!(
        (&visit.screen.state, visit.screen.more),
        (&State::Content, More::Idle)
    );
    // It is asked for again on the next visit, like people.
    visit.want([titles(1..=2)]);
    visit.return_wanting();
    assert_eq!(visit.rail(), [1, 2]);
    // A library that can't be read isn't one without the titles.
    visit.library().pages = vec![None];
    visit.search("mill");
    assert_eq!(visit.wanted_searches().len(), 3);
    assert_eq!(visit.count(), Some("Couldn't update results"));
    assert!(visit.rail().is_empty());
}

#[test]
fn titles_to_request_that_failed_are_read_again_when_the_server_is_back() {
    let mut visit = Visit::wanting(&["ab"], [titles(1..=2), titles(3..=4)]);
    visit.library().to_request[0] = None;
    visit.search("harbor");
    let searches = visit.searches().len();
    // The rail.
    visit.want([titles(1..=2), titles(3..=4)]);
    visit.told(Told::ServerBack);
    assert_eq!(visit.rail(), [1, 2]);
    assert_eq!(visit.searches().len(), searches);
    // The filter's first page, and its next one.
    visit.go_down();
    visit.library().to_request[0] = None;
    visit.press("Request");
    assert_eq!(visit.screen.focus, Focus::Button);
    visit.want([titles(1..=2), titles(3..=4)]);
    visit.library().to_request[1] = None;
    visit.told(Told::ServerBack);
    assert_eq!(visit.pill(), Some("Request"));
    visit.go_to(1, 1);
    assert_eq!(visit.screen.more, More::Failed);
    visit.library().to_request[1] = Some(titles(3..=4));
    visit.told(Told::ServerBack);
    assert_eq!(numbers(&visit.screen.items), [1, 2, 3, 4]);
}

#[test]
fn it_begins_with_two_characters_once_a_pause() {
    let mut visit = Visit::wanting(&["ab"], [titles(1..=2)]);
    visit.search("h");
    assert!(visit.wanted_searches().is_empty());
    assert_eq!(visit.titles(), "ab");
    visit.enter_text("ha");
    visit.enter_text("har");
    assert!(visit.wanted_searches().is_empty());
    visit.time_up();
    // Characters, not bytes.
    visit.search("é");
    visit.search("海港");
    let [first, second] = &visit.wanted_searches()[..] else {
        panic!("{:?}", visit.wanted_searches());
    };
    for part in ["q=har&", "media_type=all", "page=1"] {
        assert!(first.contains(part), "{part} in {first}");
    }
    assert!(second.contains("q=%E6%B5%B7%E6%B8%AF&"), "{second}");
}

#[test]
fn it_is_of_the_chosen_filters_kind() {
    let mut visit = Visit::new(&["ab"]);
    visit.library().kinds = Some(vec!["movies", "tv", "audiobooks"]);
    visit.want([titles(1..=2)]);
    visit.enter_wanting();
    let every = ["All", "Movies", "Series", "Audiobooks", "Request"];
    assert_eq!(visit.pills(), every);
    // The field says what the library has.
    assert_eq!(visit.placeholder(), "Search movies, series, and audiobooks");
    visit.search("harbor");
    for (pill, kind) in [("Movies", "movie"), ("Series", "series"), ("All", "all")] {
        visit.press(pill);
        let last = visit.wanted_searches().pop().unwrap();
        assert!(last.contains(&format!("media_type={kind}")), "{last}");
        assert_eq!((visit.pill(), visit.rail().len()), (Some(pill), 2));
    }
    let searches = visit.wanted_searches().len();
    visit.press("Audiobooks");
    assert_eq!(visit.wanted_searches().len(), searches);
    assert!(visit.rail().is_empty());
}

#[test]
fn an_answer_to_another_search_never_lands() {
    let late = |visit: &mut Visit| {
        let index = visit.waits_for("search requests");
        visit.waiting.remove(index)
    };
    let land = |visit: &mut Visit, call: Call| {
        let stop = Stop::default();
        let answer = page::Call::make(&call, visit.of_other_page(&stop), &visit.memory);
        assert!(answer.is_ok());
        visit.step(Event::Answered { call, answer });
    };
    let mut visit = Visit::wanting(&["ab"], [titles(1..=2)]);
    visit.is_slow = true;
    visit.search("harbor");
    let first = late(&mut visit);
    // Another text: it is over at once, not after the pause.
    visit.enter_text("mill");
    assert!(visit.waiting.is_empty());
    visit.time_up();
    let second = late(&mut visit);
    // Another filter.
    visit.go_down();
    visit.press("Movies");
    let third = late(&mut visit);
    visit.answer_of("search titles");
    for call in [first, second] {
        land(&mut visit, call);
        assert!(visit.rail().is_empty());
    }
    // Another viewer.
    visit.told(Told::Requester { viewer: Some(2) });
    land(&mut visit, third);
    assert!(visit.rail().is_empty());
    visit.answer_of("search requests");
    assert_eq!(visit.rail(), [1, 2]);
}

#[test]
fn a_page_that_was_left_takes_no_answer_and_asks_again() {
    let mut visit = Visit::wanting(&["ab"], [titles(1..=2)]);
    visit.is_slow = true;
    visit.search("harbor");
    visit.answer_of("search titles");
    visit.is_slow = false;
    visit.return_wanting();
    assert_eq!(visit.rail(), [1, 2]);
    assert_eq!(visit.searches().len(), 1);
}

// ---- The rail

#[test]
fn it_comes_with_the_last_page_and_moves_nothing() {
    let mut visit = Visit::wanting(&["bcdfghijkl", "mn"], [titles(1..=2)]);
    visit.search("harbor");
    assert!(visit.rail().is_empty());
    assert_eq!(visit.count(), Some("10+ results"));
    visit.go_to(9, 9);
    // Nothing was drawn anew, and focus is where it was.
    assert_eq!(
        (&*visit.titles(), visit.rail()),
        ("bcdfghijklmn", vec![1, 2])
    );
    assert_eq!(visit.screen.drawings, 2);
    assert_eq!(visit.screen.focus, Focus::Card(9));
    // A page that can't be read isn't the last.
    let mut visit = Visit::wanting(&["ab", "c"], [titles(1..=2)]);
    visit.library().pages[1] = None;
    visit.search("harbor");
    visit.go_to(1, 1);
    assert_eq!((visit.screen.more, visit.rail().len()), (More::Failed, 0));
    visit.library().pages[1] = Some("c");
    visit.drawn(grid_content::Event::RetryMore);
    assert_eq!((visit.screen.more, visit.rail().len()), (More::Idle, 2));
}

#[test]
fn it_is_one_page_without_what_the_library_has() {
    let page = json!([
        title(1, "unavailable"),
        title(2, "available"),
        title(3, "partially_available")
    ]);
    let mut visit = Visit::wanting(&["ab"], [page, titles(4..=5)]);
    visit.search("harbor");
    assert_eq!(visit.rail(), [1, 3]);
    visit.go_to_rail(1, 1);
    assert_eq!(visit.wanted_searches().len(), 1);
    // A page of nothing else isn't a reason to look further.
    visit.want([json!([title(2, "available")]), titles(4..=5)]);
    visit.search("mill");
    assert!(visit.rail().is_empty());
    assert_eq!(visit.wanted_searches().len(), 2);
}

#[test]
fn a_title_that_is_a_result_is_not_there_twice() {
    let of = |id: i64, content_id: &str| {
        let mut title = title(id, "partially_available");
        title["library_content_id"] = json!(content_id);
        title
    };
    // One is a result itself, one the series of an episode.
    let page = json!([of(1, "b"), of(2, "the series"), of(3, "elsewhere")]);
    let mut visit = Visit::wanting(&["ab", "e"], [page]);
    visit.search("harbor");
    visit.go_to(0, 1);
    assert_eq!((&*visit.titles(), visit.rail()), ("abe", vec![3]));
}

#[test]
fn it_goes_at_once_with_the_search_it_is_of() {
    let mut visit = Visit::wanting(&["ab"], [titles(1..=2)]);
    visit.search("harbor");
    visit.is_slow = true;
    visit.enter_text("mill");
    assert_eq!((&*visit.titles(), visit.rail().len()), ("ab", 0));
    visit.enter_text("");
    assert_eq!((&*visit.titles(), visit.rail().len()), ("", 0));
    assert_eq!(visit.heading(), "Search your library");
}

#[test]
fn no_matches_waits_for_both_and_says_what_is_below() {
    let mut visit = Visit::wanting(&[""], [titles(1..=2)]);
    visit.is_slow = true;
    visit.search("harbor");
    visit.answer_of("search titles");
    visit.answer_of("search people");
    assert_eq!(
        (visit.count(), &visit.screen.state),
        (Some("Searching…"), &State::Loading)
    );
    visit.answer_of("search requests");
    assert_eq!(visit.heading(), "No matches for “harbor”");
    assert_eq!(visit.hint(), "You can request a title below.");
    assert_eq!((visit.count(), visit.rail().len()), (Some("No results"), 2));
    // PM-Search-1.
    assert!(visit.is_in_field());
    // The other two searches wait for each other as before, whether they find anything or not.
    visit.search("mill");
    visit.answer_of("search requests");
    visit.answer_of("search titles");
    assert_eq!(visit.screen.state, State::Loading);
    visit.answer_of("search people");
    assert_eq!(visit.hint(), "You can request a title below.");
    visit.library().to_request = vec![None];
    visit.search("lantern");
    (0..3).for_each(|_| visit.answer());
    assert_eq!(visit.heading(), "No matches for “lantern”");
    assert_eq!(visit.hint(), "Try a shorter title or a different filter.");
}

#[test]
fn with_people_there_is_no_message() {
    let mut visit = Visit::wanting(&[""], [titles(1..=2)]);
    visit.library().people = vec!["Ann"];
    visit.is_slow = true;
    visit.search("harbor");
    visit.answer_of("search titles");
    visit.answer_of("search people");
    // They are an answer: nobody waits for what comes below them.
    let people = (Some("No matching titles"), &State::Content);
    assert_eq!((visit.count(), &visit.screen.state), people);
    visit.answer_of("search requests");
    assert_eq!((visit.count(), &visit.screen.state), people);
    assert_eq!(visit.rail(), [1, 2]);
}

// ---- The cards

#[test]
fn a_title_under_way_has_the_clock_and_says_so() {
    let requested = |id, by_viewer| {
        let mut title = title(id, "unavailable");
        title["request"] =
            json!({ "state": "pending", "status": "pending", "requested_by_viewer": by_viewer });
        title
    };
    let page = json!([
        title(1, "unavailable"),
        requested(2, true),
        requested(3, false)
    ]);
    let mut visit = Visit::wanting(&["ab"], [page]);
    visit.search("harbor");
    let cards = &visit.screen.requests;
    assert_eq!(marks(cards), [false, true, false]);
    let names: Vec<_> = cards.iter().map(|card| card.name.as_str()).collect();
    let requested = format!("Title 2, 2020, {PENDING}");
    assert_eq!(names, ["Title 1, 2020", &requested, "Title 3, 2020"]);
    assert_eq!(cards[0].face.title, "Title 1");
    assert!(cards.iter().all(|card| card.face.badges.is_empty()));
    visit.go_to_rail(1, 1);
    assert_eq!(visit.said.last(), Some(&(Some(1), requested)));
    let row = "Available to request".to_owned();
    let (index, count) = (1, 3);
    assert_eq!(visit.in_row, Some(InRow { row, index, count }));
}

#[test]
fn the_posters_go_by_their_keys() {
    let mut visit = Visit::wanting(&["ab"], [titles(1..=2)]);
    visit.search("harbor");
    let poster = |visit: &mut Visit, key: String| {
        let event = grid_content::Event::WantPictures(vec![key, "unknown".to_owned()]);
        let steps = visit.page.step(Event::Drawn { event, place: 0 });
        let [Step::Pictures(pictures)] = &steps[..] else {
            panic!("{steps:?}");
        };
        assert_eq!(pictures[1], ("unknown".to_owned(), None));
        pictures[0].1.as_ref().unwrap().url().to_owned()
    };
    let key = visit.screen.requests[1].picture.clone().unwrap();
    assert!(poster(&mut visit, key).ends_with("/2.jpg"));
    visit.press("Request");
    let key = visit.screen.items[0].picture.clone().unwrap();
    assert!(poster(&mut visit, key).ends_with("/1.jpg"));
}

#[test]
fn hold_and_menu_do_nothing_on_them() {
    let mut visit = Visit::wanting(&["ab"], [titles(1..=2)]);
    visit.search("harbor");
    visit.go_to(1, 1);
    assert!(visit.offered().is_some());
    visit.go_to_rail(1, 1);
    assert_eq!((visit.offered(), visit.card_flags()), (None, None));
    visit.press("Request");
    visit.focus_card(1, 0);
    assert_eq!((visit.offered(), visit.card_flags()), (None, None));
    // Select opens as it goes down: there is nothing to hold it for. Nor is there a title to read ahead.
    visit.read_ahead.clear();
    visit.asked.clear();
    visit.press_card(CardPress::Down);
    assert_eq!(visit.asked.pop(), Some(request_page(2)));
    assert_eq!(visit.rested(), None);
}

// ---- There and back (PM-Search-2)

#[test]
fn a_title_opens_and_a_return_is_on_its_card() {
    let mut visit = Visit::wanting(&["ab"], [titles(1..=9)]);
    visit.search("harbor");
    visit.go_to_rail(6, 4);
    assert_eq!(visit.open_from_rail(6), Some(request_page(7)));
    // A press for a title that isn't there any more opens nothing.
    visit.asked.clear();
    let id = "tmdb:movie:77".to_owned();
    visit.drawn(grid_content::Event::Request { index: 6, id });
    assert!(visit.asked.is_empty());
    let read = visit.requests().len();
    visit.return_wanting();
    assert_eq!(
        (visit.screen.focus, visit.screen.line, visit.is_in_field()),
        (Focus::Request(6), 4, false)
    );
    assert_eq!(visit.requests().len(), read);
    // While the page leaves, focus can move on: it is still that rail.
    visit.focus_card(0, 0);
    visit.return_wanting();
    assert_eq!(visit.screen.focus, Focus::Request(6));
    visit.go_to_rail(2, 2);
    visit.return_wanting();
    assert_eq!(
        (visit.screen.focus, visit.screen.line),
        (Focus::Request(2), 2)
    );
    // The place is of that search.
    visit.enter_text("mill");
    visit.return_wanting();
    assert!(visit.is_in_field());
}

#[test]
fn the_card_shows_what_was_done_on_its_page() {
    for filter in ["All", "Request"] {
        let mut visit = Visit::wanting(&["ab"], [titles(1..=3)]);
        visit.search("harbor");
        visit.go_down();
        visit.press(filter);
        let is_rail = filter == "All";
        let cards = |visit: &Visit| {
            if is_rail {
                visit.screen.requests.clone()
            } else {
                visit.screen.items.clone()
            }
        };
        if is_rail {
            visit.go_to_rail(1, 1);
            assert_eq!(visit.open_from_rail(1), Some(request_page(2)));
        } else {
            visit.focus_card(1, 0);
            assert_eq!(visit.activate(1), Some(request_page(2)));
        }
        assert_eq!(marks(&cards(&visit)), [false; 3]);
        let focus = if is_rail {
            Focus::Request(1)
        } else {
            Focus::Card(1)
        };
        let searches = visit.wanted_searches().len();
        visit.ask_for_status();
        visit.request(2, request(2, "pending", "active"));
        visit.return_wanting();
        assert_eq!(marks(&cards(&visit)), [false, true, false]);
        assert_eq!(visit.screen.focus, focus);
        visit.cancel(2);
        visit.return_wanting();
        assert_eq!(marks(&cards(&visit)), [false; 3]);
        assert_eq!(visit.screen.focus, focus);
        // The library has it by now: Select opens it there. No card moved for any of this.
        visit.request(3, request(3, "available", "completed"));
        visit.return_wanting();
        assert_eq!(numbers(&cards(&visit)), [1, 2, 3]);
        let opened = if is_rail {
            visit.open_from_rail(2)
        } else {
            visit.activate(2)
        };
        assert_eq!(opened, Some(library_page(3)));
        assert_eq!(visit.wanted_searches().len(), searches);
    }
}

// ---- The filter "Request"

#[test]
fn the_filter_shows_them_alone_page_by_page() {
    let mut visit = Visit::wanting(&["ab"], [titles(1..=10), titles(10..=16)]);
    visit.library().people = vec!["Ann"];
    visit.search("harbor");
    visit.go_down();
    let read = visit.requests().len();
    visit.press("Request");
    assert_eq!(visit.pill(), Some("Request"));
    assert_eq!(numbers(&visit.screen.items), (1..=10).collect::<Vec<_>>());
    assert_eq!(visit.count(), Some("10+ to request"));
    assert!(visit.rail().is_empty() && visit.people().is_empty());
    // Neither the library nor people are looked for.
    assert_eq!(visit.requests().len(), read + 1);
    assert!(visit.wanted_searches()[1].contains("media_type=all"));
    visit.go_to(0, 3);
    assert_eq!(visit.screen.items.len(), 10);
    visit.go_to(0, 4);
    // Each title once.
    assert_eq!(numbers(&visit.screen.items), (1..=16).collect::<Vec<_>>());
    assert_eq!(visit.count(), Some("16 to request"));
    assert!(visit.wanted_searches()[2].contains("page=2"));
    assert_eq!(visit.screen.focus, Focus::Card(0));
    visit.go_to(15, 15);
    assert_eq!(visit.requests().len(), read + 2);
    let line = visit.page.describe();
    assert!(
        line.contains("type=request cards=16 people=0 requests=0"),
        "{line}"
    );
    // The library again, with nothing of these left.
    visit.press("All");
    assert_eq!((&*visit.titles(), visit.people().len()), ("ab", 1));
    assert_eq!(visit.rail().len(), 10);
}

#[test]
fn cards_of_the_library_never_stand_under_the_filter() {
    let mut visit = Visit::wanting(&["ab"], [titles(1..=2)]);
    visit.search("harbor");
    visit.go_down();
    visit.is_slow = true;
    visit.press("Request");
    assert_eq!((visit.count(), &*visit.titles()), (Some("Searching…"), ""));
    assert_eq!(visit.screen.state, State::Loading);
    visit.answer();
    visit.press("Movies");
    assert_eq!((visit.count(), &*visit.titles()), (Some("Searching…"), ""));
    assert_eq!(visit.screen.state, State::Loading);
}

#[test]
fn an_empty_page_is_not_the_end_but_three_are() {
    let none = || json!([title(90, "available")]);
    let (first, second) = (titles(1..=2), titles(3..=4));
    let pages = [none(), none(), first, none(), second, none()];
    let mut visit = Visit::wanting(&["ab"], pages);
    visit.search("harbor");
    visit.go_down();
    let read = visit.wanted_searches().len();
    visit.press("Request");
    assert_eq!(visit.wanted_searches().len(), read + 3);
    assert_eq!(visit.count(), Some("2+ to request"));
    // After the first titles it goes on the same.
    visit.go_to(0, 1);
    assert_eq!(visit.wanted_searches().len(), read + 5);
    assert_eq!(visit.count(), Some("4+ to request"));
    visit.go_to(0, 3);
    assert_eq!(visit.count(), Some("4 to request"));
    // Three in a row are the end.
    visit.want([none(), none(), none(), titles(1..=2)]);
    visit.press("Request");
    assert_eq!(visit.wanted_searches().len(), read + 9);
    assert_eq!(visit.count(), Some("None to request"));
    assert_eq!(visit.heading(), "No matches for “harbor”");
    assert_eq!(visit.hint(), "Try a shorter title or a different filter.");
}

#[test]
fn a_reading_that_ended_early_starts_over() {
    let none = || json!([title(90, "available")]);
    let mut visit = Visit::wanting(&["ab"], [none(), titles(1..=2)]);
    visit.search("harbor");
    visit.go_down();
    visit.is_slow = true;
    visit.press("Request");
    visit.answer();
    assert_eq!(visit.screen.state, State::Loading);
    visit.is_slow = false;
    visit.return_wanting();
    assert_eq!(numbers(&visit.screen.items), [1, 2]);
}

#[test]
fn a_failed_filter_puts_focus_on_retry() {
    let mut visit = Visit::wanting(&["ab"], [titles(1..=2)]);
    visit.search("harbor");
    visit.go_down();
    visit.library().to_request = vec![None];
    visit.press("Request");
    assert_eq!(visit.heading(), "Search is unavailable");
    assert_eq!(visit.count(), Some("Couldn't update results"));
    assert_eq!(visit.screen.focus, Focus::Button);
    visit.want([titles(1..=2)]);
    visit.drawn(grid_content::Event::Retry);
    assert_eq!(numbers(&visit.screen.items), [1, 2]);
    assert_eq!(visit.pill(), Some("Request"));
    // Who types keeps the field.
    visit.library().to_request = vec![None];
    visit.press("All");
    visit.press("Request");
    visit.go_up();
    visit.search("mill");
    assert!(visit.is_in_field());
}

#[test]
fn a_failed_page_of_the_filter_waits_for_retry() {
    let mut visit = Visit::wanting(&["ab"], [titles(1..=2), titles(3..=4)]);
    visit.search("harbor");
    visit.go_down();
    visit.press("Request");
    visit.library().to_request[1] = None;
    visit.go_to(1, 1);
    assert_eq!(visit.screen.more, More::Failed);
    assert_eq!(visit.count(), Some("Couldn't update results"));
    let read = visit.wanted_searches().len();
    visit.go_to(0, 1);
    assert_eq!(visit.wanted_searches().len(), read);
    visit.library().to_request[1] = Some(titles(3..=4));
    visit.drawn(grid_content::Event::RetryMore);
    assert_eq!(numbers(&visit.screen.items), [1, 2, 3, 4]);
    assert_eq!(visit.count(), Some("4 to request"));
}

#[test]
fn typing_keeps_the_filter_and_its_titles_until_there_are_others() {
    let mut visit = Visit::wanting(&["ab"], [titles(1..=2)]);
    visit.search("harbor");
    visit.go_down();
    visit.press("Request");
    visit.is_slow = true;
    visit.enter_text("mill");
    assert_eq!(numbers(&visit.screen.items), [1, 2]);
    assert_eq!(visit.count(), Some("Searching…"));
    visit.time_up();
    visit.want([titles(5..=5)]);
    visit.answer();
    assert_eq!(numbers(&visit.screen.items), [5]);
    assert_eq!(visit.count(), Some("1 to request"));
    // One character is no search among them: nothing says that there are none.
    let read = visit.requests().len();
    visit.enter_text("m");
    assert!(visit.waits.is_empty() && visit.screen.items.is_empty());
    assert_eq!(
        (visit.count(), visit.heading()),
        (None, "Search your library")
    );
    assert_eq!(visit.requests().len(), read);
}
