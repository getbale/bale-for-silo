//! What the comparison with C# (LandingFeedTests.cs) does not see: the order of the requests, and the digest's parts.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use serde_json::json;

use super::*;
use crate::api::Stop;
use crate::test_http::{Reply, TestServer};

const WAIT: Duration = Duration::from_secs(10);

pub fn api<'a>(server: &'a TestServer, stop: &'a Stop) -> Api<'a> {
    Api {
        server: &server.base,
        headers: &[],
        stop,
    }
}

pub fn widths() -> Value {
    json!({ "poster": 1, "backdrop": 2, "logo": 3, "still": 4 })
}

pub fn ok(body: Value) -> Reply {
    Reply::ok(body.to_string().into_bytes())
}

fn read_home(server: &TestServer, known: Value, shown: Option<&str>) -> LandingAnswer {
    let arguments = json!({ "widths": widths(), "known": known, "shown": shown });
    home(
        api(server, &Stop::default()),
        &KnownContract::default(),
        &KnownItemLimit::default(),
        &HomeArguments::deserialize(arguments).unwrap(),
    )
    .unwrap()
}

fn unknown() -> Value {
    json!({ "title_art": null, "episode_images": "unknown" })
}

#[test]
fn homes_settings_are_read_beside_its_sections() {
    type End = Mutex<(Sender<()>, Receiver<()>)>;
    let (to_sections, from_settings) = channel();
    let (to_settings, from_sections) = channel();
    let ends: [End; 2] = [
        Mutex::new((to_sections, from_sections)),
        Mutex::new((to_settings, from_settings)),
    ];
    // Each is answered only once the other has arrived.
    let meet = move |end: usize| {
        let end = ends[end].lock().unwrap();
        end.0.send(()).unwrap();
        end.1.recv_timeout(WAIT).is_ok()
    };
    let server = TestServer::start(move |request| {
        let end = match request.path() {
            "/api/v2/settings/contract/capabilities" => 0,
            "/api/v2/home/sections" => 1,
            _ => return ok(json!({})),
        };
        if meet(end) {
            ok(json!({}))
        } else {
            Reply::status(400)
        }
    });
    assert!(read_home(&server, unknown(), None).page.is_some());
}

#[test]
fn the_same_answers_make_no_second_page() {
    let server = TestServer::start(|request| match request.path() {
        "/api/v2/home/sections" => ok(json!({ "sections": [{ "id": "a", "items": [{}] }] })),
        path if path.starts_with("/api/v2/settings/") => Reply::status(400),
        _ => ok(json!({})),
    });
    let first = read_home(&server, unknown(), None);
    assert!(!first.facts.unchanged && first.page.is_some());
    let digest = Some(first.facts.digest.as_str());
    let again = read_home(&server, unknown(), digest);
    assert!(again.facts.unchanged && again.page.is_none());
    assert_eq!(again.facts.digest, first.facts.digest);
    // On is what an unknown title art is drawn with, so learning it changes nothing; protected images do.
    let art = json!({ "title_art": true, "episode_images": "unknown" });
    assert!(read_home(&server, art, digest).facts.unchanged);
    let hidden = json!({ "title_art": null, "episode_images": "hide_unwatched" });
    assert!(!read_home(&server, hidden, digest).facts.unchanged);
}

#[test]
fn a_page_of_other_widths_or_another_call_is_another_page() {
    let server = TestServer::start(|_| ok(json!({})));
    let stop = Stop::default();
    let read = |poster: i32, shown: Option<&str>| {
        let mut widths = widths();
        widths["poster"] = json!(poster);
        let arguments = json!({ "widths": widths, "shown": shown });
        let arguments = ForYouArguments::deserialize(arguments).unwrap();
        for_you(api(&server, &stop), &arguments).unwrap()
    };
    let digest = read(1, None).facts.digest;
    assert!(read(1, Some(&digest)).facts.unchanged);
    assert!(!read(2, Some(&digest)).facts.unchanged);
    assert!(!read_home(&server, unknown(), Some(&digest)).facts.unchanged);
}

#[test]
fn a_dismissal_says_what_the_viewer_saw() {
    let server = TestServer::start(|_| Reply::status(204));
    let body = json!({ "series_id": "s \"1\"" });
    let arguments = json!({ "surface": "next_up", "id": "e/1 é", "body": body });
    let arguments = DismissArguments::deserialize(arguments).unwrap();
    dismiss(api(&server, &Stop::default()), &arguments).unwrap();
    let requests = server.requests();
    let [request] = &requests[..] else {
        panic!("{} requests", requests.len());
    };
    assert_eq!(request.method, "PUT");
    assert_eq!(
        request.target,
        "/api/v2/home/dismissals/next_up/e%2F1%20%C3%A9"
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&request.body).unwrap(),
        body
    );
}
