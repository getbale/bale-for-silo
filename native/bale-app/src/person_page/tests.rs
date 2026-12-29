//! The page against a server.

use bale_core::http_request::Failure;
use bale_core::test_http::Reply;
use bale_core::title_calls::TitleArguments;
use serde_json::{Value, json};

use super::*;
use crate::card_menu::CardAction;
use crate::test_visit::grid::{Focus, GridScreen};
use crate::test_visit::{self, attach};

type Visit = test_visit::Visit<PersonPage, GridScreen, Library>;

/// What the server has: a string a page and a letter a title. None: it can't be read.
struct Library {
    person: Option<Value>,
    /// The types the person has titles of.
    types: Option<&'static str>,
    pages: Vec<Option<&'static str>>,
    total: Option<i64>,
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
        if target.contains("/people/") {
            return self.person.clone().map_or(Reply::status(500), ok);
        }
        if target.contains("/user/libraries") {
            return ok(json!({ "items": [{ "type": "audiobooks" }, { "type": "music" }] }));
        }
        if target.contains("limit=1") && !target.contains("limit=1&") && part("limit=") == Some("1")
        {
            let Some(types) = self.types else {
                return Reply::status(500);
            };
            return ok(json!({ "total": i32::from(types.contains(part("type=").unwrap())) }));
        }
        let number: usize = part("cursor=").map_or(0, |cursor| cursor.parse().unwrap());
        let Some(titles) = self.pages[number] else {
            return Reply::status(500);
        };
        let has_more = number + 1 < self.pages.len();
        let items = titles.chars().map(|title| {
            json!({ "content_id": title, "type": if title == 'z' { "audiobook" } else { "movie" }, "title": title })
        });
        ok(
            json!({ "items": items.collect::<Vec<_>>(), "total": self.total,
            "page": { "has_more": has_more, "next_cursor": has_more.then(|| (number + 1).to_string()) } }),
        )
    }
}

impl Visit {
    /// The page before it is on screen, and a server with these titles.
    fn new(pages: &[&'static str]) -> Self {
        let library = Library {
            person: Some(
                json!({ "name": "Ann Marie Lee", "photo_url": "/ann.jpg?exp=9", "bio": "A bio.",
                "birth_date": "1970-01-01", "birthplace": "Lima" }),
            ),
            types: Some("movie series"),
            pages: pages.iter().copied().map(Some).collect(),
            total: None,
        };
        let start = Start {
            person_id: "7".into(),
        };
        Self::of(PersonPage::new(start), library)
    }

    fn open(pages: &[&'static str]) -> Self {
        let mut visit = Self::new(pages);
        visit.enter();
        visit
    }

    fn person(&self) -> &ui::grid_content::Person {
        self.screen.person.as_ref().unwrap()
    }

    fn last_read(&self) -> String {
        self.requests().pop().unwrap()
    }
}

#[test]
fn the_page_opens_on_its_first_pill_and_fills_from_the_top() {
    let mut visit = Visit::new(&["ab"]);
    visit.is_slow = true;
    visit.enter();
    assert_eq!(visit.screen.state, State::Loading);
    assert_eq!(visit.person().name, "");
    assert_eq!(visit.pills(), ["All", "Movies", "Series"]);
    assert_eq!(visit.pill(), Some("All"));
    assert_eq!(
        visit.asked[0],
        Request::Page {
            title: "Person".to_owned()
        }
    );
    // The media types.
    visit.answer();
    visit.answer();
    let person = visit.person().clone();
    assert_eq!(
        (person.name.as_str(), person.initials.as_str()),
        ("Ann Marie Lee", "AM")
    );
    assert_eq!(person.birth, "Born Jan 1, 1970 · 56 years old · Lima");
    assert_eq!(
        (person.bio.as_str(), person.details.as_str()),
        ("A bio.", "")
    );
    assert!(visit.asked.contains(&Request::Page {
        title: "Ann Marie Lee".to_owned()
    }));
    assert_eq!(visit.screen.state, State::Loading);
    visit.answer();
    assert_eq!(
        (visit.titles().as_str(), visit.pill()),
        ("ab", Some("All 2"))
    );
    assert_eq!(visit.person().details, "2 titles in your library");
    assert_eq!(visit.screen.state, State::Content);
    let read = visit.last_read();
    for part in [
        "source=person",
        "person_id=7",
        "limit=60",
        "poster_width=276",
    ] {
        assert!(read.contains(part), "{part} in {read}");
    }
    assert!(!read.contains("type="));
}

#[test]
fn the_photo_goes_by_its_key() {
    let mut visit = Visit::open(&["ab"]);
    let photo = visit.person().photo.clone().unwrap();
    assert!(!photo.contains("exp"));
    let event = grid_content::Event::WantPictures(vec![photo, "unknown".to_owned()]);
    let steps = visit.page.step(Event::Drawn { event, place: 0 });
    let [Step::Pictures(pictures)] = &steps[..] else {
        panic!("{steps:?}");
    };
    let address = pictures[0].1.as_ref().unwrap();
    assert_eq!(
        address.url(),
        format!("{}/ann.jpg?exp=9", visit.server.base)
    );
    assert_eq!(pictures[1], ("unknown".to_owned(), None));
}

#[test]
fn a_pill_shows_its_titles_and_keeps_focus_and_every_count() {
    let mut visit = Visit::open(&["ab", "c"]);
    visit.focus_card(1, 0);
    visit.library().pages = vec![Some("d")];
    visit.library().total = Some(1_200);
    visit.press("Movies");
    assert!(visit.last_read().contains("type=movie"));
    assert_eq!(
        (visit.titles().as_str(), visit.pill()),
        ("d", Some("Movies 1,200"))
    );
    // How many there are of all is not known: there were more pages.
    assert_eq!(visit.pills(), ["All", "Movies 1,200", "Series"]);
    assert_eq!(visit.person().details, "");
    let reads = visit.requests().len();
    visit.press("Movies");
    assert_eq!(visit.requests().len(), reads);
    // The one that was left is not among these.
    visit.come_back();
    assert_eq!(visit.screen.focus, Focus::Card(0));
}

#[test]
fn a_late_answer_to_another_pill_does_not_count() {
    let mut visit = Visit::open(&["ab"]);
    visit.is_slow = true;
    visit.press("Movies");
    assert_eq!(visit.titles(), "");
    visit.press("Series");
    visit.answer();
    assert_eq!(
        (visit.titles().as_str(), &visit.screen.state),
        ("", &State::Loading)
    );
    visit.library().pages = vec![Some("s")];
    visit.answer();
    assert_eq!(visit.titles(), "s");
}

#[test]
fn only_types_with_titles_are_offered() {
    let mut visit = Visit::new(&["ab"]);
    visit.library().types = Some("movie audiobook music");
    visit.is_slow = true;
    visit.enter();
    // Series is chosen before the server says there are none.
    let types = visit.waiting.remove(0);
    visit.answer();
    visit.answer();
    visit.press("Series");
    visit.answer();
    visit.waiting.push(types);
    visit.answer();
    // Back on All, whose titles are known.
    assert_eq!(visit.pills(), ["All 2", "Movies", "Audiobooks", "Music"]);
    visit.answer();
    assert_eq!(
        (visit.titles().as_str(), visit.page.chosen),
        ("ab", Media::All)
    );
}

#[test]
fn unknown_types_are_asked_for_again_on_the_next_visit() {
    let mut visit = Visit::new(&["ab"]);
    visit.is_slow = true;
    visit.enter();
    visit.fail(ApiError::Unreadable);
    visit.is_slow = false;
    visit.answer();
    let asks = |visit: &Visit| {
        visit
            .requests()
            .iter()
            .filter(|read| read.contains("/user/libraries"))
            .count()
    };
    assert_eq!(asks(&visit), 0);
    visit.come_back();
    assert_eq!(asks(&visit), 1);
    visit.come_back();
    assert_eq!(asks(&visit), 1);
}

/// The person's types arrive when they like, and with them the setting for the next titles.
#[test]
fn every_page_is_read_with_the_audiobook_setting_of_the_first() {
    let mut visit = Visit::new(&["a", "bz"]);
    let attach = Attach {
        audiobooks: false,
        ..attach()
    };
    visit.enter_as(attach);
    visit.near_end();
    assert_eq!(visit.titles(), "ab");
    assert!(!visit.page.show_audiobooks);
}

#[test]
fn a_failed_page_waits_for_retry() {
    let mut visit = Visit::open(&["ab", "c"]);
    visit.library().pages[1] = None;
    visit.near_end();
    assert_eq!(
        (visit.titles().as_str(), visit.screen.more),
        ("ab", More::Failed)
    );
    let reads = visit.requests().len();
    visit.near_end();
    assert_eq!(visit.requests().len(), reads);
    visit.library().pages[1] = Some("c");
    visit.drawn(grid_content::Event::RetryMore);
    assert_eq!(
        (visit.titles().as_str(), visit.screen.more),
        ("abc", More::Idle)
    );
    assert_eq!(visit.pills()[0], "All 3");
}

#[test]
fn what_cannot_be_read_offers_retry() {
    let mut visit = Visit::new(&["ab"]);
    let person = visit.library().person.take();
    visit.enter();
    assert_eq!(visit.heading(), "Couldn't load this person.");
    visit.library().person = person;
    visit.library().pages[0] = None;
    visit.drawn(grid_content::Event::Retry);
    assert_eq!(visit.person().name, "Ann Marie Lee");
    assert_eq!(visit.heading(), "Couldn't load works. Try again.");
    visit.library().pages[0] = Some("");
    visit.drawn(grid_content::Event::Retry);
    assert_eq!(visit.heading(), "No titles found");
    assert_eq!(visit.person().details, "0 titles in your library");
    visit.library().pages[0] = Some("a");
    visit.press("Series");
    assert_eq!(visit.titles(), "a");
}

#[test]
fn a_return_shows_the_card_that_was_left() {
    let mut visit = Visit::open(&["abc", "d"]);
    visit.focus_card(2, 1);
    let reads = visit.requests().len();
    let title = Request::Title {
        content_id: "c".to_owned(),
        kind: Some("movie".to_owned()),
        library: None,
    };
    assert_eq!(visit.activate(2), Some(title));
    visit.come_back();
    assert_eq!(
        (
            visit.titles().as_str(),
            visit.screen.focus,
            visit.screen.line
        ),
        ("abc", Focus::Card(2), 1)
    );
    assert_eq!(visit.requests().len(), reads);
    // A read that was under way starts again when it is needed.
    visit.is_slow = true;
    visit.near_end();
    visit.is_slow = false;
    visit.come_back();
    assert_eq!(visit.screen.more, More::Idle);
    visit.near_end();
    assert_eq!(visit.titles(), "abcd");
}

#[test]
fn a_visit_that_ended_early_goes_on_where_it_was() {
    let mut visit = Visit::new(&["ab"]);
    visit.is_slow = true;
    visit.enter();
    visit.is_slow = false;
    visit.come_back();
    assert_eq!(
        (visit.titles().as_str(), visit.person().name.as_str()),
        ("ab", "Ann Marie Lee")
    );
}

#[test]
fn the_bio_opens_in_full() {
    let mut visit = Visit::open(&["ab"]);
    visit.drawn(grid_content::Event::Above);
    let reader = Request::Reader {
        title: "Ann Marie Lee".to_owned(),
        facts: Some("Born Jan 1, 1970 · 56 years old · Lima".to_owned()),
        tagline: None,
        text: "A bio.".to_owned(),
    };
    assert_eq!(visit.asked.pop(), Some(reader));
}

#[test]
fn a_cards_menu_changes_its_card() {
    let mut visit = Visit::open(&["ab"]);
    visit.focus_card(1, 0);
    assert_eq!(visit.card_flags().unwrap().content_id, "b");
    let title = TitleArguments::for_page("b".to_owned(), None);
    assert_eq!(visit.rested(), Some(title));
    visit.is_slow = true;
    visit.change_card(CardAction::Watched);
    assert!(visit.screen.items[1].face.watched);
    visit.fail_change(ApiError::NoAnswer(Failure::Timeout));
    assert!(!visit.screen.items[1].face.watched);
    visit.press("All");
    assert_eq!(visit.offered(), None);
}

#[test]
fn another_viewers_page_reads_nothing() {
    let mut visit = Visit::new(&["ab"]);
    visit.enter_as(Attach {
        current: false,
        ..attach()
    });
    assert_eq!(visit.heading(), "Couldn't load this person.");
    assert!(visit.requests().is_empty());
}

/// Its filters aren't shown, so they can't have focus either.
#[test]
fn a_person_who_cannot_be_read_leaves_only_retry() {
    let mut visit = Visit::new(&["ab"]);
    visit.is_slow = true;
    visit.enter();
    let types = visit.waiting.remove(0);
    visit.fail(ApiError::Unreadable);
    assert_eq!(visit.heading(), "Couldn't load this person.");
    assert_eq!(visit.screen.focus, Focus::Button);
    // The media types are known later.
    visit.waiting.push(types);
    visit.answer();
    assert!(visit.pills().is_empty());
    assert_eq!(visit.screen.focus, Focus::Button);

    visit.drawn(grid_content::Event::Retry);
    assert_eq!(visit.pill(), Some("All"));
    visit.answer();
    visit.answer();
    assert_eq!(
        (visit.titles().as_str(), visit.pill()),
        ("ab", Some("All 2"))
    );
}

#[test]
fn what_failed_is_read_once_more_when_the_server_is_back() {
    let mut visit = Visit::new(&["ab", "c"]);
    let person = visit.library().person.take();
    let types = visit.library().types.take();
    visit.enter();
    visit.told(Told::ServerBack);
    assert_eq!(visit.heading(), "Couldn't load this person.");
    // The person, then the titles, then the next page.
    visit.library().person = person;
    visit.library().types = types;
    visit.library().pages[0] = None;
    visit.told(Told::ServerBack);
    assert_eq!(visit.person().name, "Ann Marie Lee");
    assert_eq!(visit.heading(), "Couldn't load works. Try again.");
    assert!(visit.page.is_offer_known);
    visit.library().pages[0] = Some("ab");
    visit.told(Told::ServerBack);
    assert_eq!((&*visit.titles(), visit.pill()), ("ab", Some("All")));
    for by_return in [false, true] {
        visit.library().pages[1] = None;
        visit.near_end();
        assert_eq!(visit.screen.more, More::Failed);
        visit.library().pages[1] = Some("c");
        if by_return {
            visit.come_back();
        } else {
            visit.told(Told::ServerBack);
        }
        assert_eq!(visit.titles(), "abc");
        visit = Visit::open(&["ab", "c"]);
    }
    let reads = visit.requests().len();
    visit.told(Told::ServerBack);
    assert_eq!(visit.requests().len(), reads);
}
