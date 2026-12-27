use serde_json::json;

use crate::landing_calls::tests::{api, ok, widths};
use crate::landing_calls::{HomeArguments, home_for_a_page};
use crate::session_memory::Memory;
use crate::test_http::{Reply, TestServer};
use serde::Deserialize;

use crate::api::Stop;

fn home(memory: &Memory, server: &TestServer, stop: &Stop, shown: Option<&str>) -> String {
    let arguments = json!({ "widths": widths(), "known": { "title_art": null, "episode_images": "unknown" },
        "shown": shown });
    let arguments = HomeArguments::deserialize(arguments).unwrap();
    let answer = home_for_a_page(api(server, stop), memory, &arguments).unwrap();
    answer.facts.digest
}

fn with_rows() -> TestServer {
    TestServer::start(|request| match request.path() {
        "/api/v2/home/sections" => {
            let picture = |name: &str| format!("https://pictures.test/{name}");
            let item = |poster: &str, backdrop: Option<&str>| {
                json!({ "content_id": poster, "type": "movie", "title": "A", "poster_url": picture(poster),
                    "backdrop_url": backdrop.map(picture) })
            };
            ok(json!({ "sections": [
                { "id": "long", "section_type": "recently_added", "title": " Summer ", "total_count": 40, "items": [
                    item("p1", Some("b1")), item("p2", None), item("p3", Some("b3")), item("p4", None)] },
                { "id": "short", "section_type": "recently_added", "title": "Two", "items": [
                    item("p5", None), item("p6", None)] }] }))
        }
        path if path.starts_with("/api/v2/settings/") => Reply::status(400),
        _ => ok(json!({})),
    })
}

#[test]
fn homes_rows_say_their_titles_counts_and_first_pictures() {
    let (memory, server) = (Memory::default(), with_rows());
    let viewer = memory.settings.viewer();
    assert!(memory.home_previews.of(viewer).is_none());
    let digest = home(&memory, &server, &Stop::default(), None);
    let rows = memory.home_previews.of(viewer).unwrap();
    let said: Vec<_> = rows
        .iter()
        .map(|row| (row.id.as_str(), row.title.as_str(), row.count))
        .collect();
    assert_eq!(said, [("long", "Summer", 40), ("short", "Two", 2)]);
    let names = |row: usize| -> Vec<&str> {
        let pictures = rows[row].pictures.iter();
        pictures
            .filter_map(|picture| picture.key().rsplit('/').next())
            .collect()
    };
    assert_eq!(names(0), ["b1", "p2", "b3"]);
    assert_eq!(names(1), ["p5", "p6"]);
    // A page that is still the same is not read again, and keeps what it said.
    home(&memory, &server, &Stop::default(), Some(&digest));
    assert!(memory.home_previews.of(viewer).is_some());
}

#[test]
fn another_viewer_is_shown_none_of_them() {
    let (memory, server) = (Memory::default(), with_rows());
    home(&memory, &server, &Stop::default(), None);
    memory.settings.forget();
    assert!(memory.home_previews.of(memory.settings.viewer()).is_none());
}
