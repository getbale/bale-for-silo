//! Search's people: the scopes they are looked for in, their order, and when there are none.

use super::*;

/// The scope a request looks in; none for the question what the server can do.
fn scope_of(request: &Request) -> Option<&str> {
    let mut parts = request.target.split(['?', '&']);
    parts.find_map(|part| part.strip_prefix("media_scope="))
}

fn scoped() -> Reply {
    ok(json!({ "people_media_scope": true }))
}

/// A server that scopes people, with what it answers for each scope.
fn server(people: impl Fn(&str) -> Reply + Send + Sync + 'static) -> TestServer {
    TestServer::start(move |request| match scope_of(request) {
        None => scoped(),
        Some(scope) => people(scope),
    })
}

fn find(
    server: &TestServer,
    query: &str,
    media_type: Option<&str>,
    show_audiobooks: bool,
) -> Vec<FoundPerson> {
    let arguments = SearchArguments {
        query: query.to_owned(),
        media_type: media_type.map(str::to_owned),
        show_audiobooks,
    };
    search(api(server, &Stop::default()), &arguments).unwrap()
}

/// The ids found in both scopes.
fn ids(server: &TestServer, query: &str) -> Vec<String> {
    let people = find(server, query, None, true).into_iter();
    people.map(|person| person.id).collect()
}

fn person(id: &str, name: &str) -> Value {
    json!({ "id": id, "name": name })
}

fn listed(people: &[Value]) -> Reply {
    ok(json!({ "items": people }))
}

fn two() -> Reply {
    listed(&[person("9", "Zed"), person("2", "Alpha")])
}

#[test]
fn people_are_asked_for_in_their_scopes() {
    let cases: [(Option<&str>, bool, &[&str]); 6] = [
        (None, false, &["video"]),
        (None, true, &["audiobook", "video"]),
        (Some("movie"), true, &["movie"]),
        (Some("series"), false, &["series"]),
        (Some("audiobook"), false, &["audiobook"]),
        (Some("music"), false, &["video"]),
    ];
    for (media_type, show_audiobooks, scopes) in cases {
        let server = server(|_| {
            listed(&[
                json!({ "id": "7", "name": "Nolan", "photo_url": "/art/p.jpg?sig=1" }),
                json!({ "id": "", "name": "No id" }),
                json!({ "name": "None" }),
                json!({ "id": "8" }),
            ])
        });
        let found = find(&server, " nolan  é&", media_type, show_audiobooks);
        let photo = found[usize::from(show_audiobooks && media_type.is_none())]
            .photo
            .as_ref();
        assert_eq!(
            photo.unwrap().url(),
            format!("{}/art/p.jpg?sig=1", server.base)
        );
        let mut names: Vec<_> = found
            .iter()
            .map(|found| (&*found.id, &*found.name))
            .collect();
        names.sort_unstable();
        assert_eq!(names, [("7", "Nolan"), ("8", "")]);

        let requests = server.requests();
        assert!(requests[0].target.ends_with("/catalog/search/capabilities"));
        let mut asked: Vec<_> = requests.iter().filter_map(scope_of).collect();
        asked.sort_unstable();
        assert_eq!(asked, scopes, "{media_type:?}");
        for request in &requests[1..] {
            assert_eq!(request.path(), "/api/v2/catalog/people");
            assert!(request.target.contains("q=nolan%20%20%C3%A9%26&"));
            assert!(request.target.ends_with("&limit=20"));
        }
    }
}

#[test]
fn people_of_two_scopes_are_ranked_and_listed_once() {
    let zeds = || (20..50).map(|id| person(&id.to_string(), "Zed"));
    let server = server(move |scope| {
        let mut people = vec![
            person("10", "Nolan"),
            person("2", "nolan"),
            person("3", "alpha"),
            person("x2", "Beta"),
            person("x1", "beta"),
            person("99999999999999999999", "Beta"),
            person("-5", "Beta"),
            person("4", "Beta"),
        ];
        if scope == "audiobook" {
            people = vec![person("2", "Other"), person("1", " NOLAN ")];
            people.extend(zeds());
        }
        listed(&people)
    });
    // Exact names first, then the name, then the number of the id; what is no number comes last.
    let found = ids(&server, " nolan ");
    let first = [
        "1",
        "2",
        "10",
        "3",
        "4",
        "-5",
        "99999999999999999999",
        "x1",
        "x2",
    ];
    assert_eq!(found[..first.len()], first);
    assert_eq!((found.len(), &*found[first.len()]), (20, "20"));

    // One scope keeps the server's order, cut to the row.
    let single = find(&server, "nolan", Some("audiobook"), true);
    assert_eq!(
        (single.len(), &*single[0].id, &*single[1].id),
        (20, "2", "1")
    );
}

#[test]
fn a_blank_query_asks_nothing() {
    let server = server(|_| two());
    for query in ["", " \t "] {
        assert!(ids(&server, query).is_empty());
    }
    assert!(server.requests().is_empty());
}

#[test]
fn a_server_that_does_not_scope_people_is_not_asked_for_them() {
    for capabilities in [
        "{}",
        r#"{"people_media_scope":false}"#,
        r#"{"people_media_scope":"yes"}"#,
        "null",
        "",
    ] {
        let server = TestServer::start(|_| Reply::ok(capabilities.as_bytes().to_vec()));
        assert!(ids(&server, "x").is_empty(), "{capabilities}");
        assert_eq!(server.requests().len(), 1, "{capabilities}");
    }
    let refused = TestServer::start(|_| Reply::status(403));
    assert!(ids(&refused, "x").is_empty());
}

#[test]
fn what_the_server_can_do_is_asked_every_time() {
    let answers = Mutex::new(vec![false, true]);
    let server = TestServer::start(move |request| match scope_of(request) {
        None => ok(json!({ "people_media_scope": answers.lock().unwrap().pop() })),
        Some(_) => two(),
    });
    assert_eq!(ids(&server, "x").len(), 2);
    assert!(ids(&server, "x").is_empty());
    assert_eq!(server.requests().len(), 4);
}

#[test]
fn a_scope_that_cannot_be_shown_leaves_the_other_in_its_order() {
    fn partial(page: &Value) -> Reply {
        ok(json!({ "items": [person("1", "Hidden")], "page": page }))
    }
    let videos: [fn() -> Reply; 3] = [
        || partial(&json!({ "has_more": true })),
        || partial(&json!({ "next_cursor": "n" })),
        || Reply::status(403),
    ];
    for video in videos {
        let other = server(move |scope| if scope == "video" { video() } else { two() });
        assert_eq!(ids(&other, "x"), ["9", "2"]);
        let both = server(move |_| video());
        assert!(ids(&both, "x").is_empty());
    }
    let whole = server(|_| {
        ok(json!({ "items": [person("1", ""), person("2", "")],
            "page": { "has_more": false, "next_cursor": " " } }))
    });
    assert_eq!(ids(&whole, "x").len(), 2);
}

#[test]
fn a_stopped_search_sends_nothing() {
    let arguments = people_of_both_scopes();
    let server = server(|_| two());
    let stop = Stop::default();
    stop.stop();
    let stopped = search(api(&server, &stop), &arguments);
    assert!(matches!(stopped, Err(ApiError::Stopped)));
    assert!(server.requests().is_empty());
}

/// The person of a credit without an id, from what the server answers.
fn named(reply: impl Fn() -> Reply + Send + Sync + 'static) -> Option<String> {
    let server = TestServer::start(move |_| reply());
    let found = person_named(api(&server, &Stop::default()), "Näme O'x").unwrap();
    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].path(), "/api/v2/catalog/people");
    let query = "?q=N%C3%A4me%20O%27x&limit=20";
    assert!(
        requests[0].target.ends_with(query),
        "{}",
        requests[0].target
    );
    found
}

#[test]
fn a_credit_finds_its_person_by_the_exact_name_else_the_first_one() {
    for (answer, id) in [
        (
            json!({ "items": [person("first", "Similar"), person("exact", "NÄME o'x")] }),
            Some("exact"),
        ),
        (
            json!({ "items": [person("first", "Similar"), { "id": "second" }] }),
            Some("first"),
        ),
        // The one with the name has no id.
        (
            json!({ "items": [{ "id": "first" }, { "name": "näme O'X" }] }),
            None,
        ),
        (json!({ "items": [] }), None),
        (json!({}), None),
        // Not all of them: the right one may be missing.
        (
            json!({ "items": [person("a", "näme o'x")], "page": { "has_more": true } }),
            None,
        ),
        (
            json!({ "items": [person("a", "näme o'x")], "page": { "next_cursor": "n" } }),
            None,
        ),
    ] {
        let found = named({
            let answer = answer.clone();
            move || ok(answer.clone())
        });
        assert_eq!(found.as_deref(), id, "{answer}");
    }
}

#[test]
fn a_refused_lookup_finds_nobody() {
    for status in [403, 500] {
        assert_eq!(named(move || Reply::status(status)), None);
    }
}
