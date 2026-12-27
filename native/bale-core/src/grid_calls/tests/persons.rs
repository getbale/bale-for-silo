//! A person's facts and the media types of their page.

use super::*;
use crate::catalog::wire::Date;

const TODAY: Date = day(2026, 10, 31);

const fn day(year: i64, month: u8, day: u8) -> Date {
    Date { year, month, day }
}

fn person_on(today: Date, answer: &Value) -> (Profile, TestServer) {
    let answer = answer.clone();
    let server = TestServer::start(move |_| ok(answer.clone()));
    let person = profile(api(&server, &Stop::default()), "person/7", today).unwrap();
    (person, server)
}

fn person(answer: Value) -> Profile {
    person_on(TODAY, &answer).0
}

#[test]
fn a_person_is_read_by_the_id_and_worded() {
    let answer = json!({ "id": "person/7", "name": "A Person", "photo_url": "/art/person.jpg?exp=1",
        "bio": " A biography... ", "birth_date": "1940-04-25", "death_date": "2020-03-24", "birthplace": "New York" });
    let (person, server) = person_on(TODAY, &answer);
    assert_eq!(
        server.requests()[0].target,
        "/api/v2/catalog/people/person%2F7"
    );
    assert_eq!(person.name, "A Person");
    let photo = person.photo.unwrap();
    assert_eq!(photo.url(), format!("{}/art/person.jpg?exp=1", server.base));
    assert_eq!(person.bio.as_deref(), Some("A biography."));
    assert_eq!(
        person.metadata,
        [
            "Born Apr 25, 1940",
            "Died Mar 24, 2020 (age 79)",
            "New York"
        ]
    );
}

#[test]
fn a_server_that_knows_nothing_of_a_person_leaves_everything_empty() {
    let empty = Profile {
        name: String::new(),
        photo: None,
        bio: None,
        metadata: Vec::new(),
    };
    assert_eq!(person(json!({})), empty);
}

#[test]
fn the_age_counts_birthdays() {
    let born = json!({ "birth_date": "1940-04-25", "birthplace": " New York " });
    let facts = |today| person_on(today, &born).0.metadata;
    let badges = |age| ["Born Apr 25, 1940", age, "New York"];
    assert_eq!(facts(day(2026, 4, 24)), badges("85 years old"));
    assert_eq!(facts(day(2026, 4, 25)), badges("86 years old"));
    let not_yet = person(json!({ "birth_date": "2030-01-01" }));
    assert_eq!(not_yet.metadata, ["Born Jan 1, 2030"]);
    let death = person(json!({ "death_date": "2020-03-24" }));
    assert_eq!(death.metadata, ["Died Mar 24, 2020"]);
}

#[test]
fn a_bio_loses_its_attribution_and_the_marks_of_a_cut() {
    for (raw, expected) in [
        (json!(null), None),
        (json!(" \n "), None),
        (json!(" A biography. "), Some("A biography.")),
        (json!("A biography..."), Some("A biography.")),
        (json!("A biography\u{2026}"), Some("A biography.")),
        (
            json!("A biography. \u{2026} \u{2028}..."),
            Some("A biography."),
        ),
        (json!("A biography?\u{2026}"), Some("A biography?")),
        (json!("..."), None),
        (
            json!(
                "Biography.\n\nDescription above from the Wikipedia article, licensed under CC-BY-SA."
            ),
            Some("Biography."),
        ),
    ] {
        let bio = person(json!({ "bio": raw })).bio;
        assert_eq!(bio.as_deref(), expected, "{raw}");
    }
}

/// The types offered when the libraries and each type's titles are answered so.
fn types(libraries: Reply, titles: fn(&str) -> Reply, show_audiobooks: bool) -> Vec<&'static str> {
    let libraries = Mutex::new(Some(libraries));
    let server = TestServer::start(move |request| {
        if request.path() == LIBRARIES {
            return libraries.lock().unwrap().take().expect("asked once");
        }
        for part in ["source=person", "person_id=p", "limit=1"] {
            assert!(request.target.contains(part), "{part}");
        }
        let kind = request.target.split(['?', '&']);
        let kind = kind.filter_map(|part| part.strip_prefix("type=")).next();
        titles(kind.unwrap())
    });
    let types = media_types(api(&server, &Stop::default()), "p", show_audiobooks).unwrap();
    assert_eq!(types[0], None);
    types.into_iter().flatten().collect()
}

fn some(_: &str) -> Reply {
    ok(json!({ "total": 1 }))
}

#[test]
fn a_type_needs_titles_and_an_optional_one_a_library_too() {
    let audiobooks = ok(json!({ "items": [{ "type": "audiobooks" }] }));
    let no_series = |kind: &str| ok(json!({ "total": i32::from(kind != "series") }));
    assert_eq!(types(audiobooks, no_series, true), ["movie", "audiobook"]);
    let no_libraries = ok(json!({ "items": [] }));
    assert_eq!(types(no_libraries, some, true), ["movie", "series"]);
    let music = ok(json!({ "items": [{ "type": "music" }, { "type": "audiobook" }] }));
    assert_eq!(types(music, some, false), ["movie", "series", "music"]);
}

#[test]
fn what_cannot_be_read_hides_no_type() {
    let answers = |kind: &str| match kind {
        "movie" => Reply::status(500),
        kind => ok(json!({ "total": i32::from(kind != "series") })),
    };
    assert_eq!(
        types(Reply::status(500), answers, true),
        ["movie", "audiobook", "music"]
    );
}
