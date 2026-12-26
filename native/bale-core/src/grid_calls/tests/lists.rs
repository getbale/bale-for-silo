//! What the grid pages ask the server, and what they make of its answers.

use std::collections::BTreeMap;

use super::*;
use crate::catalog::grid_list::{Ask, Read};
use crate::grid_calls;

const WIDTHS: Widths = Widths {
    poster: 208,
    backdrop: 1920,
    logo: 880,
    still: 372,
};

fn ask(after: Option<Value>) -> Ask {
    Ask {
        generation: 1,
        append: after.is_some(),
        after,
        shown: None,
    }
}

fn titles(source: Source) -> Cards {
    Cards::Titles {
        source,
        widths: WIDTHS,
    }
}

fn read(server: &TestServer, cards: &Cards, after: Option<Value>) -> Result<Read, ApiError> {
    grid_calls::read(api(server, &Stop::default()), cards, &ask(after))
}

fn ids(read: &Read) -> Vec<&str> {
    let rows = &read.page.as_ref().unwrap().rows;
    let cards = rows.iter().flat_map(|row| &row.cards);
    cards.map(|card| card.content_id.as_str()).collect()
}

const PICTURES: [&str; 4] = [
    "poster_width",
    "backdrop_width",
    "logo_width",
    "still_width",
];

/// The parameters of a request, except the pictures' widths.
fn parameters(request: &Request) -> BTreeMap<String, String> {
    let mut parameters = all_parameters(request);
    parameters.retain(|name, _| !PICTURES.contains(&name.as_str()));
    parameters
}

fn all_parameters(request: &Request) -> BTreeMap<String, String> {
    let query = request.target.split_once('?').unwrap().1;
    let parameters = query.split('&').map(|part| {
        let (name, value) = part.split_once('=').unwrap();
        (name.to_owned(), unescaped(value))
    });
    parameters.collect()
}

fn asks_for_the_pictures_widths(request: &Request) {
    let parameters = all_parameters(request);
    let widths = PICTURES.map(|name| &*parameters[name]);
    assert_eq!(widths, ["208", "1920", "880", "372"]);
}

fn unescaped(text: &str) -> String {
    let mut bytes = text.bytes();
    let mut plain = Vec::new();
    while let Some(byte) = bytes.next() {
        plain.push(match byte {
            b'%' => {
                let digits = [bytes.next().unwrap(), bytes.next().unwrap()];
                u8::from_str_radix(std::str::from_utf8(&digits).unwrap(), 16).unwrap()
            }
            byte => byte,
        });
    }
    String::from_utf8(plain).unwrap()
}

fn from<const N: usize>(pairs: [(&str, &str); N]) -> BTreeMap<String, String> {
    let owned = |(name, value): (&str, &str)| (name.to_owned(), value.to_owned());
    pairs.into_iter().map(owned).collect()
}

fn filter(sort: &str, descending: bool) -> Filter {
    Filter {
        sort: sort.to_owned(),
        descending,
        match_all: true,
        facets: BTreeMap::new(),
    }
}

fn with_facet(name: &str, values: &[&str]) -> Filter {
    let values = values.iter().map(|value| (*value).to_owned()).collect();
    Filter {
        facets: BTreeMap::from([(name.to_owned(), values)]),
        ..filter("added_at", true)
    }
}

fn library() -> Browse {
    Browse {
        library_id: Some("7".to_owned()),
        media_type: Some("movie".to_owned()),
        collection_id: None,
        user_collection: false,
        personal_list: None,
        name_prefix: None,
        filter: filter("added_at", true),
    }
}

fn saved(list: PersonalList) -> Browse {
    Browse {
        library_id: None,
        media_type: None,
        personal_list: Some(list),
        filter: filter("", false),
        ..library()
    }
}

fn collection(user_collection: bool) -> Browse {
    Browse {
        library_id: None,
        media_type: None,
        collection_id: Some("12".to_owned()),
        user_collection,
        filter: filter("", false),
        ..library()
    }
}

fn row(library_id: Option<&str>, media_scope: Option<&str>) -> Source {
    Source::Section {
        section_id: "recent".to_owned(),
        library_id: library_id.map(str::to_owned),
        media_scope: media_scope.map(str::to_owned),
    }
}

/// One of each, and two that ask by POST.
fn every_kind() -> Vec<Source> {
    let narrowed = Browse {
        filter: with_facet("Genre", &["Drama"]),
        ..library()
    };
    let narrowed_list = Browse {
        filter: with_facet("Genre", &["Drama"]),
        ..saved(PersonalList::Favorites)
    };
    vec![
        row(None, None),
        row(Some("12"), Some("movie")),
        Source::History {},
        Source::Browse(library()),
        Source::Browse(narrowed),
        Source::Browse(saved(PersonalList::Watchlist)),
        Source::Browse(narrowed_list),
        Source::Browse(collection(true)),
        Source::Browse(collection(false)),
    ]
}

fn item(id: &str, kind: &str) -> Value {
    json!({ "content_id": id, "type": kind, "title": id })
}

fn answer(items: &[Value], next: Option<&str>) -> Value {
    json!({ "items": items, "page": { "has_more": next.is_some(), "next_cursor": next } })
}

fn cursor_of(request: &Request) -> Option<String> {
    if request.body.is_empty() {
        return parameters(request).remove("cursor");
    }
    let body: Value = serde_json::from_slice(&request.body).unwrap();
    body.get("cursor")?.as_str().map(str::to_owned)
}

/// Answers the first request with the first page, then the one behind "p1", "p2" and so on.
fn paged(pages: Vec<Value>) -> TestServer {
    TestServer::start(move |request| {
        let number = cursor_of(request).map_or(0, |cursor| cursor[1..].parse().unwrap());
        ok(pages[number].clone())
    })
}

fn always(answer: Value) -> TestServer {
    TestServer::start(move |_| ok(answer.clone()))
}

fn asks(source: Source, path: &str, expected: BTreeMap<String, String>) {
    let server = always(answer(&[item("a", "movie")], None));
    read(&server, &titles(source.clone()), None).unwrap();
    let request = server.requests().remove(0);
    assert_eq!((&*request.method, request.path()), ("GET", path));
    assert_eq!(parameters(&request), expected, "{source:?}");
    asks_for_the_pictures_widths(&request);
}

#[test]
fn each_page_asks_for_its_own_list() {
    let of_row = [("source", "section"), ("section_id", "recent")];
    let [source, section] = of_row;
    let home = from([source, section, ("scope", "home"), ("limit", "50")]);
    asks(row(None, None), TITLES, home);
    // A type in the query would change which titles the row has.
    let in_library = [("scope", "library"), ("library_id", "12"), ("limit", "50")];
    let [scope, id, limit] = in_library;
    let library_row = from([source, section, scope, id, limit]);
    asks(row(Some("12"), Some("movie")), TITLES, library_row);

    asks(
        Source::History {},
        "/api/v2/history",
        from([("limit", "40")]),
    );
    let watchlist = Source::Browse(saved(PersonalList::Watchlist));
    let expected = from([("source", "watchlist"), ("limit", "40")]);
    asks(watchlist, TITLES, expected);
    let series = Browse {
        media_type: Some("series".to_owned()),
        ..saved(PersonalList::Favorites)
    };
    let expected = from([("source", "favorites"), ("type", "series"), ("limit", "40")]);
    asks(Source::Browse(series), TITLES, expected);
}

#[test]
fn a_library_and_a_collection_ask_in_their_scope() {
    let [source, id, kind] = [("source", "query"), ("library_id", "7"), ("type", "movie")];
    let newest = from([source, id, kind, ("sort", "-added_at"), ("limit", "100")]);
    asks(Source::Browse(library()), TITLES, newest);
    let numbers = Browse {
        name_prefix: Some("#".to_owned()),
        filter: filter("title", false),
        ..library()
    };
    let limit = ("limit", "100");
    let numbers_asked = from([
        source,
        id,
        kind,
        ("sort", "title"),
        ("name_prefix", "#"),
        limit,
    ]);
    asks(Source::Browse(numbers), TITLES, numbers_asked);

    // Without a sort it keeps its own order.
    for (user_collection, source) in [(true, "user_collection"), (false, "library_collection")] {
        let of = [("source", source), ("collection_id", "12"), ("limit", "60")];
        asks(
            Source::Browse(collection(user_collection)),
            TITLES,
            from(of),
        );
    }
    let scoped = Browse {
        library_id: Some("7".to_owned()),
        media_type: Some("movie".to_owned()),
        ..collection(false)
    };
    let source = ("source", "library_collection");
    let expected = from([source, id, kind, ("collection_id", "12"), ("limit", "60")]);
    asks(Source::Browse(scoped), TITLES, expected);
}

#[test]
fn a_filter_is_posted_as_typed_groups() {
    let values = |values: &[&str]| values.iter().map(|value| (*value).to_owned()).collect();
    let facets = BTreeMap::from([
        ("Genre".to_owned(), values(&["Sci-Fi & Fantasy", "Drama"])),
        ("Series".to_owned(), values(&["é\"<"])),
        ("Decade".to_owned(), values(&["2010", "1990", "x"])),
        ("DynamicRange".to_owned(), values(&["hdr", "dolby_vision"])),
        ("WatchStatus".to_owned(), values(&["unwatched"])),
    ]);
    let narrowed = Browse {
        name_prefix: Some("T".to_owned()),
        filter: Filter {
            match_all: false,
            facets,
            ..filter("title", false)
        },
        ..library()
    };
    let server = paged(vec![
        answer(&[item("a", "movie")], Some("p1")),
        answer(&[item("b", "movie")], None),
    ]);
    let cards = titles(Source::Browse(narrowed));
    let first = read(&server, &cards, None).unwrap();
    read(&server, &cards, first.next).unwrap();
    let requests = server.requests();
    for request in &requests {
        let asked = (&*request.method, request.path());
        assert_eq!(asked, ("POST", "/api/v2/catalog/query"));
        assert_eq!(parameters(request), BTreeMap::new());
        asks_for_the_pictures_widths(request);
    }
    let rule = |field, op, value: Value| json!({ "field": field, "op": op, "value": value });
    let group = |rules: &[Value]| json!({ "match": "any", "rules": rules });
    let mut expected = json!({
        "source": "query", "library_id": "7", "type": "movie", "limit": 100,
        "sort": "title", "order": "asc", "name_prefix": "T", "match": "any",
        "groups": [
            group(&[rule("genre", "contains", json!("Drama")), rule("genre", "contains", json!("Sci-Fi & Fantasy"))]),
            group(&[rule("series", "is", json!("é\"<"))]),
            group(&[rule("year", "between", json!(["1990", "1999"])), rule("year", "between", json!(["2010", "2019"]))]),
            group(&[rule("dolby_vision", "is", json!(true)), rule("hdr", "is", json!(true))]),
            { "match": "all", "rules": [rule("watched", "is", json!(false))] },
        ],
    });
    let posted =
        |request: &Request| serde_json::from_slice::<Value>(&request.body).expect("a JSON body");
    assert_eq!(posted(&requests[0]), expected);
    expected["cursor"] = json!("p1");
    assert_eq!(posted(&requests[1]), expected);
}

#[test]
fn a_watch_status_is_one_rule() {
    let statuses = [
        ("watched", "watched", true),
        ("unwatched", "watched", false),
        ("in_progress", "in_progress", true),
        ("favorited", "favorited", true),
        ("watchlist", "in_watchlist", true),
    ];
    for (status, field, value) in statuses {
        let groups = with_facet("WatchStatus", &[status]).groups();
        let rule = json!({ "field": field, "op": "is", "value": value });
        let expected = json!([{ "match": "all", "rules": [rule] }]);
        assert_eq!(serde_json::to_value(groups).unwrap(), expected);
    }
}

#[test]
fn a_cursor_goes_back_as_it_came_and_the_grid_ends_without_one() {
    const OPAQUE: &str = "opaque +/=?&%é";
    for source in every_kind() {
        let server = TestServer::start(|request| {
            ok(match cursor_of(request) {
                None => answer(&[item("a", "movie"), item("a", "movie")], Some(OPAQUE)),
                Some(_) => answer(&[item("b", "movie")], None),
            })
        });
        let cards = titles(source);
        let first = read(&server, &cards, None).unwrap();
        assert_eq!(ids(&first), ["a"], "{cards:?}");
        let last = read(&server, &cards, first.next).unwrap();
        assert_eq!(cursor_of(&server.requests()[1]).as_deref(), Some(OPAQUE));
        assert_eq!(ids(&last), ["b"]);
        assert!(last.next.is_none());
    }
}

#[test]
fn a_page_without_a_title_to_show_is_read_past() {
    for source in every_kind() {
        let server = paged(vec![
            answer(&[item("b", "ebook")], Some("p1")),
            answer(&[item("c", " Manga ")], Some("p2")),
            answer(&[item("m", "movie")], None),
        ]);
        let page = read(&server, &titles(source), None).unwrap();
        assert_eq!(ids(&page), ["m"]);
        assert_eq!(server.requests().len(), 3);
    }
}

/// Unlike Search, Explore all and a collection show audiobooks; reading media has no page here.
#[test]
fn a_grid_shows_what_its_page_can_open() {
    let kinds = ["movie", "audiobook", "ebook", "comic", "manga", "series"];
    let everything: Vec<Value> = kinds.iter().map(|kind| item(kind, kind)).collect();
    let server = always(answer(&everything, None));
    let audiobooks = Browse {
        media_type: Some("audiobook".to_owned()),
        ..library()
    };
    let with_audiobooks = [
        row(None, None),
        Source::Browse(collection(true)),
        Source::Browse(audiobooks),
    ];
    for source in with_audiobooks {
        let page = read(&server, &titles(source), None).unwrap();
        assert_eq!(ids(&page), ["movie", "audiobook", "series"]);
    }
    let without = [
        Source::History {},
        Source::Browse(library()),
        Source::Browse(saved(PersonalList::Watchlist)),
    ];
    for source in without {
        let page = read(&server, &titles(source), None).unwrap();
        assert_eq!(ids(&page), ["movie", "series"]);
    }
}

#[test]
fn a_mixed_librarys_row_shows_its_pages_kind_only() {
    let kinds = [
        "movie",
        " Movies ",
        "film",
        "series",
        "show",
        " SHOWS ",
        "tv",
        "episode",
        "audiobook",
    ];
    let everything: Vec<Value> = kinds.iter().map(|kind| item(kind, kind)).collect();
    let server = always(answer(&everything, None));
    let shown = |scope| {
        let page = read(&server, &titles(row(Some("12"), scope)), None).unwrap();
        ids(&page)
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    assert_eq!(shown(Some("movie")), kinds[..3]);
    assert_eq!(shown(Some("series")), kinds[3..8]);
    assert_eq!(shown(None), kinds);
}

#[test]
fn a_continuation_that_leads_nowhere_is_refused() {
    let nowhere = [
        json!({ "has_more": true }),
        json!({ "has_more": true, "next_cursor": "" }),
        json!({ "has_more": true, "next_cursor": " \t" }),
    ];
    for source in every_kind() {
        let words = match source {
            Source::History {} => "Invalid history continuation.",
            _ => "Invalid catalog continuation.",
        };
        for page in &nowhere {
            let server = always(json!({ "items": [item("a", "movie")], "page": page }));
            let failed = read(&server, &titles(source.clone()), None).unwrap_err();
            assert!(matches!(failed, ApiError::Invalid(said) if said == words));
        }
        // The page after the second would be the second again.
        let server = paged(vec![
            answer(&[item("a", "movie")], Some("p1")),
            answer(&[item("b", "movie")], Some("p2")),
            answer(&[item("c", "movie")], Some("p1")),
        ]);
        let cards = titles(source);
        let first = read(&server, &cards, None).unwrap();
        let second = read(&server, &cards, first.next).unwrap();
        let failed = read(&server, &cards, second.next).unwrap_err();
        assert!(matches!(failed, ApiError::Invalid(said) if said == words));
        // Also while it reads past pages without a title to show.
        let server = always(answer(&[item("e", "ebook")], Some("p1")));
        assert!(read(&server, &cards, None).is_err());
        assert_eq!(server.requests().len(), 2);
    }
}

/// History's pages may be empty, but its last one names no cursor. Any other list ends with an empty page.
#[test]
fn only_history_goes_on_after_an_empty_page() {
    for source in every_kind() {
        let is_history = matches!(source, Source::History {});
        let cards = titles(source);
        let server = paged(vec![
            answer(&[], Some("p1")),
            answer(&[item("a", "movie")], None),
        ]);
        let page = read(&server, &cards, None).unwrap();
        let expected: &[&str] = if is_history { &["a"] } else { &[] };
        assert_eq!(ids(&page), expected);
        assert!(page.next.is_none());
        let stray = json!({ "has_more": false, "next_cursor": "stray" });
        let server = always(json!({ "items": [item("a", "movie")], "page": stray }));
        assert_eq!(read(&server, &cards, None).is_err(), is_history);
    }
}

#[test]
fn an_empty_answer_is_an_empty_grid() {
    let empty = [
        json!({}),
        json!({ "items": null }),
        json!({ "items": [], "total": 0, "total_exact": true }),
    ];
    for source in every_kind() {
        for body in &empty {
            let page = read(&always(body.clone()), &titles(source.clone()), None).unwrap();
            assert!(ids(&page).is_empty() && page.next.is_none());
        }
    }
}

/// It has an entry for every watch. A card is the series, not the episode that was watched.
#[test]
fn history_lists_a_title_once() {
    let watched = json!({ "content_id": "a", "type": "series", "title": "Show",
        "watch": { "media_item_id": "episode-2", "completed": true } });
    let server = paged(vec![
        answer(&[watched.clone(), item("b", "movie")], Some("p1")),
        answer(&[watched, item("b", "movie")], Some("p2")),
        answer(&[], Some("p3")),
        answer(
            &[
                item("b", "movie"),
                item("c", "movie"),
                item("", "movie"),
                item(" ", "movie"),
            ],
            None,
        ),
    ]);
    let cards = titles(Source::History {});
    let first = read(&server, &cards, None).unwrap();
    assert_eq!(ids(&first), ["a", "b"]);
    let last = read(&server, &cards, first.next).unwrap();
    assert_eq!(ids(&last), ["c"]);
    assert_eq!(server.requests().len(), 4);
}

#[test]
fn a_librarys_empty_page_says_whether_a_filter_hides_its_titles() {
    let prefixed = Browse {
        name_prefix: Some("Z".to_owned()),
        ..library()
    };
    let narrowed = Browse {
        filter: with_facet("Genre", &["Drama"]),
        ..library()
    };
    for (items, expected) in [(vec![item("a", "movie")], true), (Vec::new(), false)] {
        for browse in [&prefixed, &narrowed] {
            let items = items.clone();
            let server = TestServer::start(move |request| {
                let probes = request.target.ends_with("&limit=1");
                let items: &[Value] = if probes { &items } else { &[] };
                ok(answer(items, None))
            });
            let page = read(&server, &titles(Source::Browse(browse.clone())), None).unwrap();
            assert_eq!(page.library_has_items, Some(expected));
            let probe = &server.requests()[1].target;
            let of_library = "/api/v2/catalog?source=query&library_id=7&type=movie&limit=1";
            assert_eq!(probe, of_library);
        }
    }
    // Only a filter, and only a library's: nobody else tells the two apart.
    for browse in [library(), saved(PersonalList::Favorites)] {
        let server = always(answer(&[], None));
        let page = read(&server, &titles(Source::Browse(browse)), None).unwrap();
        assert_eq!(page.library_has_items, Some(false));
        assert_eq!(server.requests().len(), 1);
    }
    let server = always(answer(&[item("e", "ebook")], None));
    let hidden = read(&server, &titles(Source::Browse(library())), None).unwrap();
    assert_eq!(hidden.library_has_items, Some(true));
}

#[test]
fn a_next_belongs_to_its_filter_and_scope() {
    let server = always(answer(&[item("a", "movie")], Some("p1")));
    let first = read(&server, &titles(Source::Browse(library())), None).unwrap();
    let others = [
        Browse {
            media_type: Some("series".to_owned()),
            ..library()
        },
        Browse {
            library_id: Some("8".to_owned()),
            ..library()
        },
        Browse {
            name_prefix: Some("T".to_owned()),
            ..library()
        },
        Browse {
            filter: filter("title", true),
            ..library()
        },
        Browse {
            filter: filter("added_at", false),
            ..library()
        },
        Browse {
            filter: with_facet("Genre", &["Drama"]),
            ..library()
        },
    ];
    for other in others {
        let answer = read(&server, &titles(Source::Browse(other)), first.next.clone());
        assert!(matches!(answer, Err(ApiError::OtherQuery)));
    }
    assert_eq!(server.requests().len(), 1);
}

#[test]
fn a_refusal_keeps_the_servers_words() {
    for source in every_kind() {
        let server = TestServer::start(|_| Reply::Full {
            status: 404,
            headers: vec![("Content-Type".into(), "application/problem+json".into())],
            body: br#"{"title":"Not found","detail":"Row removed","status":404}"#.to_vec(),
        });
        let failed = read(&server, &titles(source), None).unwrap_err();
        let ApiError::Refused(refusal) = failed else {
            panic!("not a refusal");
        };
        assert_eq!(refusal.status, 404);
        assert_eq!(refusal.problem.title.as_deref(), Some("Not found"));
        assert_eq!(refusal.problem.detail.as_deref(), Some("Row removed"));
    }
}

#[test]
fn a_librarys_collections_are_in_the_servers_order() {
    let server = always(json!({
        "groups": [
            { "name": "Later", "sort_order": 3, "kind": "user_collections", "collections": [{ "id": "2", "title": "User" }] },
            { "name": "Nothing", "sort_order": 0, "collections": [] },
            { "name": "Earlier", "sort_order": 1, "collections": [{ "id": "1", "title": "Library" }] },
        ],
        "ungrouped": { "sort_order": 2, "collections": [{ "id": "3", "title": "Ungrouped" }] },
    }));
    let cards = Cards::Collections {
        library_id: "a/7".to_owned(),
    };
    let page = read(&server, &cards, None).unwrap();
    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].path(), "/api/v2/library/a%2F7/collections");
    assert!(page.next.is_none());
    assert_eq!(page.total, Some(3));
    let rows = &page.page.as_ref().unwrap().rows;
    let shelves = rows.iter().map(|row| {
        let target = row.cards[0].collection.as_ref().unwrap();
        (&*row.title, &*target.id, target.user_collection)
    });
    let expected = [
        ("Earlier", "1", false),
        ("", "3", false),
        ("Later", "2", true),
    ];
    assert!(shelves.eq(expected));

    let again = Ask {
        shown: Some(page.digest),
        ..ask(None)
    };
    let again = grid_calls::read(api(&server, &Stop::default()), &cards, &again).unwrap();
    assert!(again.page.is_none());
}

#[test]
fn the_filters_values_come_from_the_lists_own_scope() {
    let answer = json!({ "genres": ["Drama"], "authors": null,
        "technical": { "resolutions": ["4K"], "audio_languages": ["en"] } });
    let of = |library_id: Option<&str>,
              collection_id: Option<&str>,
              user_collection,
              list: Option<&str>| {
        let server = always(answer.clone());
        let arguments = FacetArguments {
            library_id: library_id.map(str::to_owned),
            collection_id: collection_id.map(str::to_owned),
            user_collection,
            personal_list: list.map(str::to_owned),
        };
        let facets = facets(api(&server, &Stop::default()), &arguments).unwrap();
        let expected = Facets {
            genres: vec!["Drama".to_owned()],
            resolutions: vec!["4K".to_owned()],
            audio_languages: vec!["en".to_owned()],
            ..Facets::default()
        };
        assert_eq!(facets, expected);
        let request = server.requests().remove(0);
        assert_eq!(request.path(), "/api/v2/catalog/filters");
        let query = request.target.split_once('?').unwrap().1;
        query.to_owned()
    };
    // The technical ones only come when asked for.
    assert_eq!(
        of(Some("7"), None, false, None),
        "library_id=7&skip_technical=false"
    );
    assert_eq!(
        of(None, Some("12"), true, None),
        "collection_id=12&source=user_collection&skip_technical=false"
    );
    assert_eq!(
        of(None, Some("12"), false, None),
        "collection_id=12&source=library_collection&skip_technical=false"
    );
    assert_eq!(
        of(None, None, false, Some("watchlist")),
        "source=watchlist&skip_technical=false"
    );
}
