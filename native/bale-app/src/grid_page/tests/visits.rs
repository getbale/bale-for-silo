//! First visits, paging, errors, empty pages, and what a card does.

use std::sync::Arc;

use bale_core::test_http::TestServer;

use super::*;
use crate::test_visit::Library as _;

impl Visit {
    pub(super) fn refuse(&mut self, status: u16, detail: &str) {
        self.library().refusal = Some((status, json!({ "title": "Refused", "detail": detail })));
    }
}

#[test]
fn a_library_enters_on_sort_and_reads_on_near_its_end() {
    let mut visit = Visit::new(movies(), "ab|cd|e");
    visit.library().total = Some(1_284);
    visit.is_slow = true;
    visit.enter();
    // The pills are there before the cards, and the first one has focus as nothing else can.
    assert_eq!(visit.screen.state, State::Loading);
    assert_eq!(
        visit.pills(),
        ["Sort · Date Added", "Filter", "Jump to letter"]
    );
    assert_eq!(visit.count(), None);
    visit.is_slow = false;
    visit.answer();
    assert_eq!(
        (visit.titles().as_str(), visit.count()),
        ("ab", Some("1,284 items"))
    );
    assert_eq!(visit.pill(), Some("Sort · Date Added"));
    let read = visit.last_read();
    for part in [
        "library_id=7",
        "type=movie",
        "sort=-added_at",
        "poster_width=276",
    ] {
        assert!(read.contains(part), "{part} in {read}");
    }

    visit.focus_card(0, 0);
    visit.is_slow = true;
    visit.near_end();
    assert_eq!(visit.screen.more, More::Loading);
    // One read at a time.
    visit.near_end();
    assert_eq!(visit.waiting.len(), 1);
    visit.is_slow = false;
    visit.answer();
    assert_eq!(
        (visit.titles().as_str(), visit.screen.more),
        ("abcd", More::Idle)
    );
    assert_eq!(visit.screen.focus, Focus::Card(0));
    assert_eq!(visit.screen.drawings, 1);
    visit.near_end();
    visit.near_end();
    assert_eq!(visit.titles(), "abcde");
    assert_eq!(visit.reads().len(), 3);
}

#[test]
fn a_failed_next_page_waits_for_retry() {
    let mut visit = Visit::open(movies(), "ab|cd");
    visit.library().pages[1] = None;
    visit.near_end();
    assert_eq!(visit.screen.more, More::Failed);
    assert_eq!(
        (visit.titles().as_str(), &visit.screen.state),
        ("ab", &State::Content)
    );
    let reads = visit.reads().len();
    visit.near_end();
    assert_eq!(visit.reads().len(), reads);
    visit.library().hold("ab|cd");
    visit.drawn(grid_content::Event::RetryMore);
    assert_eq!(
        (visit.titles().as_str(), visit.screen.more),
        ("abcd", More::Idle)
    );
}

#[test]
fn each_page_says_what_failed() {
    // Whether the server's words are shown, and whether the title line stays.
    for (source, message, header) in [
        (history(), "Couldn't load watch history.", false),
        (
            json!({ "kind": "personal", "list": "watchlist" }),
            "Couldn't load your watchlist.",
            true,
        ),
        (favorites(), "Couldn't load your favorites.", true),
        (row(), "Couldn't load this row.", false),
        (collection(), "Failed to load collection", false),
        (collections(), "The server's words", false),
        (movies(), "The server's words", false),
    ] {
        let mut visit = Visit::new(source.clone(), "ab");
        visit.refuse(400, "The server's words");
        visit.enter();
        assert_eq!(visit.heading(), message);
        assert!(matches!(visit.screen.state, State::Error { .. }));
        assert_eq!(!visit.pills().is_empty(), header, "{source}");
        assert_eq!(visit.screen.action, None);
        assert_eq!(visit.screen.focus, Focus::Button);
        visit.library().refusal = None;
        visit.drawn(grid_content::Event::Retry);
        assert_eq!(visit.titles(), "ab");
        let on_sort = source["kind"] == "library";
        assert_eq!(visit.pill().is_some(), on_sort, "{source}");
    }
}

#[test]
fn what_failed_is_read_once_more_when_the_server_is_back() {
    for source in [history(), favorites(), row(), collection(), movies()] {
        let mut visit = Visit::new(source.clone(), "ab|cd");
        visit.refuse(500, "Down");
        visit.enter();
        let reads = visit.reads().len();
        visit.told(Told::ServerBack);
        assert!(matches!(visit.screen.state, State::Error { .. }));
        assert_eq!(visit.reads().len(), reads + 1, "{source}");
        visit.library().refusal = None;
        visit.told(Told::ServerBack);
        assert_eq!(visit.titles(), "ab");
        assert_eq!(visit.pill().is_some(), source["kind"] == "library");
        // The next page.
        visit.library().pages[1] = None;
        visit.near_end();
        visit.library().hold("ab|cd");
        visit.told(Told::ServerBack);
        visit.near_end();
        assert_eq!(visit.titles(), "abcd", "{source}");
        let reads = visit.reads().len();
        visit.told(Told::ServerBack);
        assert_eq!(visit.reads().len(), reads);
    }
}

#[test]
fn a_read_on_its_way_is_enough_when_the_server_is_back() {
    let mut visit = Visit::new(movies(), "ab");
    visit.refuse(500, "Down");
    visit.enter();
    visit.library().refusal = None;
    visit.is_slow = true;
    visit.drawn(grid_content::Event::Retry);
    visit.told(Told::ServerBack);
    assert_eq!(visit.waiting.len(), 1);
    visit.answer();
    assert_eq!(visit.titles(), "ab");
}

#[test]
fn what_was_refused_waits_for_the_viewer() {
    let mut visit = Visit::new(movies(), "ab");
    visit.refuse(403, "Not for you");
    visit.enter();
    let reads = visit.reads().len();
    visit.told(Told::ServerBack);
    assert_eq!(visit.reads().len(), reads);
    assert_eq!(visit.heading(), "Not for you");
}

#[test]
fn a_return_reads_a_next_page_that_failed() {
    let mut visit = Visit::open(movies(), "ab|cd");
    visit.library().pages[1] = None;
    visit.near_end();
    visit.leave();
    visit.library().hold("ab|cd");
    visit.enter();
    assert_eq!(
        (visit.titles().as_str(), visit.screen.more),
        ("abcd", More::Idle)
    );
}

#[test]
fn an_inline_list_that_failed_enters_on_sort() {
    let mut visit = Visit::new(inline_favorites(), "ab");
    visit.refuse(400, "");
    visit.enter();
    assert_eq!(visit.pill(), Some("Sort · Recently Saved"));
}

#[test]
fn only_a_row_can_be_gone() {
    for (source, state) in [
        (row(), "Row unavailable"),
        (movies(), "Gone"),
        (history(), "Couldn't load watch history."),
    ] {
        let mut visit = Visit::new(source, "ab");
        visit.refuse(404, "Gone");
        visit.enter();
        assert_eq!(visit.heading(), state);
        let is_gone = state == "Row unavailable";
        assert_eq!(matches!(visit.screen.state, State::Empty { .. }), is_gone);
    }
}

#[test]
fn a_collection_whose_next_page_fails_shows_the_error() {
    let mut visit = Visit::open(collection(), "ab|cd");
    assert_eq!(visit.count(), None);
    visit.focus_card(1, 0);
    visit.library().pages[1] = None;
    visit.near_end();
    assert_eq!(visit.heading(), "Failed to load collection");
    visit.library().hold("ab|cd");
    visit.drawn(grid_content::Event::Retry);
    // Back on the card that was left.
    assert_eq!(
        (visit.titles().as_str(), visit.screen.focus),
        ("ab", Focus::Card(1))
    );
    visit.near_end();
    assert_eq!(
        (visit.titles().as_str(), visit.count()),
        ("abcd", Some("4 items"))
    );
}

#[test]
fn a_rejected_filter_can_be_cleared_from_the_error() {
    let mut visit = Visit::open(movies(), "ab");
    visit.refuse(400, "The selected genre is unavailable.");
    visit.press("Filter");
    visit.choose("Any selected filter");
    visit.choose("Done");
    assert_eq!(visit.heading(), "The selected genre is unavailable.");
    assert_eq!(visit.screen.action, Some("Clear filters"));
    visit.library().refusal = None;
    visit.drawn(grid_content::Event::Action);
    assert_eq!(
        (visit.titles().as_str(), visit.pill()),
        ("ab", Some("Filter"))
    );
    assert!(visit.last_read().starts_with('/'), "{}", visit.last_read());
}

#[test]
fn an_empty_library_is_not_one_whose_filters_hide_everything() {
    let mut visit = Visit::open(movies(), "");
    // The server was asked for one title without the filter.
    assert!(visit.last_read().contains("limit=1"));
    assert_eq!(visit.heading(), "This library is empty");
    assert_eq!(visit.screen.action, None);
    assert_eq!(visit.pill(), Some("Sort · Date Added"));

    visit.drawn(grid_content::Event::Letter {
        entry: 27,
        from_card: false,
    });
    assert_eq!(visit.heading(), "This library is empty");
    visit.library().hold("a");
    // A server that hides them behind the letter.
    let answers = Arc::clone(&visit.library);
    visit.server = TestServer::start(move |request| {
        let is_filtered = request.target.contains("name_prefix");
        let library = Library {
            pages: vec![Some(if is_filtered { "" } else { "a" }.to_owned())],
            ..Library::default()
        };
        drop(answers.lock());
        library.answer(&request.target, &request.body)
    });
    visit.drawn(grid_content::Event::Letter {
        entry: 27,
        from_card: false,
    });
    assert_eq!(visit.heading(), "No titles match your filters");
    assert_eq!(visit.screen.action, Some("Clear filters"));
    visit.drawn(grid_content::Event::Action);
    assert_eq!(
        (visit.titles().as_str(), visit.pill()),
        ("a", Some("Sort · Date Added"))
    );
}

#[test]
fn each_empty_page_has_its_words() {
    for (source, heading, on_sort) in [
        (history(), "No watch history", false),
        (row(), "Nothing here yet", false),
        (collection(), "Collection is empty", true),
        (collections(), "No collections yet", false),
        (
            json!({ "kind": "personal", "list": "watchlist" }),
            "Watchlist is empty",
            true,
        ),
        (favorites(), "No favorites", true),
        (inline_favorites(), "No favorite movies", true),
    ] {
        let visit = Visit::open(source, "");
        assert_eq!(visit.heading(), heading);
        assert_eq!(
            visit.pill().is_some_and(|pill| pill.starts_with("Sort")),
            on_sort
        );
        assert_eq!((visit.count(), visit.screen.action), (None, None));
    }
}

#[test]
fn collections_are_shelves_that_open_in_their_library() {
    let mut visit = Visit::open(collections(), "ab|a");
    assert_eq!(visit.titles(), "aba");
    assert_eq!(visit.count(), Some("3 collections"));
    let sections: Vec<_> = visit.screen.items.iter().map(|item| item.section).collect();
    assert_eq!(sections, [0, 0, 1]);
    assert!(visit.pills().is_empty());
    let Some(Request::Grid { source }) = visit.activate(1) else {
        panic!("a collection opens a grid");
    };
    let opened = json!({ "kind": "collection", "id": "b", "title": "b", "user_collection": false,
        "library_id": "7", "media_scope": "movie", "library_type": null });
    assert_eq!(serde_json::to_value(&source).unwrap(), opened);
    // It has no menu, and nothing to read ahead.
    visit.focus_card(1, 0);
    assert_eq!(visit.offered(), None);
    assert_eq!(visit.rested(), None);
    visit.come_back();
    assert_eq!(visit.screen.focus, Focus::Card(1));
}

#[test]
fn a_card_opens_its_title_in_the_pages_library() {
    for (source, library) in [
        (movies(), Some("7")),
        (collection(), Some("7")),
        (row(), Some("4")),
        (history(), None),
        (favorites(), None),
    ] {
        let mut visit = Visit::open(source, "ab");
        let title = Request::Title {
            content_id: "b".to_owned(),
            kind: Some("movie".to_owned()),
            library: library.map(str::to_owned),
        };
        assert_eq!(visit.activate(1), Some(title));
    }
    // The press was for a list that has been replaced since.
    let mut visit = Visit::open(movies(), "ab");
    visit.asked.clear();
    for (index, id) in [(0, "b"), (9, "a")] {
        let id = id.to_owned();
        visit.drawn(grid_content::Event::Activate { index, id });
    }
    assert!(visit.asked.is_empty());
}

#[test]
fn the_title_of_a_card_that_keeps_focus_is_read_ahead() {
    let mut visit = Visit::open(movies(), "ab");
    let first = visit.waits.last().copied();
    visit.focus_card(1, 0);
    // Focus has moved on from the first one.
    if let Some((timer, ticket)) = first {
        visit.step(Event::TimeUp { timer, ticket });
    }
    assert!(visit.read_ahead.is_empty());
    let title = |id: &str| TitleArguments::for_page(id.to_owned(), Some("7".to_owned()));
    assert_eq!(visit.rested(), Some(title("b")));
    // Not while the page waits under the top bar; again once it has focus.
    visit.focus_card(0, 0);
    visit.step(Event::HostFocus(false));
    assert_eq!(visit.rested(), None);
    visit.step(Event::HostFocus(true));
    assert_eq!(visit.rested(), Some(title("a")));
    visit.press("Sort");
    assert_eq!(visit.rested(), None);
}

#[test]
fn only_a_card_with_focus_has_a_menu() {
    const FLAG_ROWS: [&str; 3] = ["Mark as Watched", "Add to Favorites", "Add to Watchlist"];
    let mut visit = Visit::open(history(), "ab");
    visit.focus_card(1, 0);
    assert_eq!(visit.offered().unwrap(), FLAG_ROWS);
    assert_eq!(visit.card_flags().unwrap().content_id, "b");
    let mut visit = Visit::open(movies(), "ab");
    assert_eq!(visit.offered(), None);
    visit.focus_card(0, 0);
    assert_eq!(visit.card_flags().unwrap().content_id, "a");
}

#[test]
fn pictures_come_from_the_cards_on_the_page() {
    let mut visit = Visit::open(history(), "ab");
    let key = visit.screen.items[1].picture.clone().unwrap();
    let keys = vec!["unknown".to_owned(), key.clone()];
    let event = grid_content::Event::WantPictures(keys);
    let steps = visit.page.step(Event::Drawn { event, place: 0 });
    let [Step::Pictures(pictures)] = &steps[..] else {
        panic!("{steps:?}");
    };
    assert!(pictures[0].0 == "unknown" && pictures[0].1.is_none());
    let address = pictures[1].1.as_ref().unwrap();
    assert_eq!(
        (address.key(), address.url()),
        (&*key, format!("{}/b.jpg", visit.server.base).as_str())
    );
}

#[test]
fn another_viewers_page_shows_nothing() {
    let mut visit = Visit::new(movies(), "ab");
    let attach = Attach {
        current: false,
        ..attach()
    };
    visit.step(Event::Open {
        attach: Box::new(attach),
        scale: 2.0,
    });
    assert_eq!(visit.heading(), "Row unavailable");
    assert!(visit.pills().is_empty() && visit.reads().is_empty());
    visit.drawn(grid_content::Event::Retry);
    assert!(visit.reads().is_empty());
}

#[test]
fn saved_titles_in_place_of_recommendations_say_so() {
    let watchlist =
        json!({ "kind": "personal", "list": "watchlist", "inline": true, "fallback": true });
    let mut visit = Visit::open(watchlist, "ab");
    let caption = "No recommendations yet — showing your saved titles.";
    assert_eq!(visit.screen.header.caption.as_deref(), Some(caption));
    assert_eq!(visit.pills(), ["Sort · Recently Saved", "Filter"]);
    // Picked from the menu: the same page without the note, on its first card.
    visit.focus_card(1, 0);
    visit.told(Told::Reenter { fallback: false });
    assert_eq!(visit.screen.header.caption, None);
    assert_eq!(visit.screen.focus, Focus::Card(0));
}

#[test]
fn the_debug_server_learns_the_query() {
    let mut visit = Visit::open(movies(), "ab");
    let text = "library=7 section=Movies sort=Date Added/Newest filters=0 match=all prefix=All";
    assert_eq!(visit.page.describe(), text);
    visit.press("Sort");
    assert!(
        visit
            .page
            .describe()
            .contains(" menu=[sort facet=- draft=empty rows=")
    );
    let mut visit = Visit::open(favorites(), "ab");
    let text = "library=all section=Favorites sort=Recently Saved/Default filters=0 match=all prefix=All list=favorites";
    assert_eq!(visit.page.describe(), text);
    visit.step(Event::Close);
    assert_eq!(
        Visit::new(history(), "").page.describe(),
        "section=Watch History"
    );
    assert_eq!(
        Visit::new(row(), "").page.describe(),
        "library=all section=recent (Recently Added)"
    );
}
