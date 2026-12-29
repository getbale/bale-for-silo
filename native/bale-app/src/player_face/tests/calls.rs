//! What the face fetches, from a server.

use std::sync::{Arc, Mutex};

use bale_core::api::{Api, ApiError, Stop};
use bale_core::session_memory::Memory;
use bale_core::skip_markers::MarkerKind;
use bale_core::test_http::{Reply, TestServer};
use bale_core::viewer_settings::NextEpisodeMode;
use serde_json::{Value, json};

use crate::page::Call as _;
use crate::player_face::calls::{Answer, Call, NextEpisode};

fn ok(body: &Value) -> Reply {
    Reply::Full {
        status: 200,
        headers: vec![("Content-Type".to_owned(), "application/json".to_owned())],
        body: body.to_string().into_bytes(),
    }
}

struct Server {
    http: TestServer,
    memory: Memory,
}

impl Server {
    /// It answers an address that has this in it.
    fn with(answers: &[(&'static str, Value)]) -> Self {
        let answers = answers.to_vec();
        let http = TestServer::start(move |request| {
            let mut answers = answers.iter();
            let answer = answers.find(|(part, _)| request.target.contains(part));
            answer.map_or(Reply::status(404), |(_, body)| ok(body))
        });
        Self {
            http,
            memory: Memory::default(),
        }
    }

    fn make(&self, call: &Call) -> Result<Answer, ApiError> {
        let stop = Stop::default();
        call.prepare(&self.memory);
        call.make(self.api(&stop), &self.memory)
    }

    fn api<'a>(&'a self, stop: &'a Stop) -> Api<'a> {
        Api {
            server: &self.http.base,
            headers: &[],
            stop,
        }
    }

    /// Method and address of what it was asked.
    fn asked(&self) -> Vec<String> {
        let requests = self.http.requests();
        let word = |request: &bale_core::test_http::Request| {
            format!("{} {}", request.method, request.target)
        };
        requests.iter().map(word).collect()
    }
}

fn rows(season: i64, numbers: &[i64]) -> Value {
    let row = |number: &i64| {
        json!({ "content_id": format!("e{season}-{number}"), "season_number": season,
            "episode_number": number, "title": format!("Episode {number}") })
    };
    json!({ "items": numbers.iter().map(row).collect::<Vec<_>>() })
}

fn after(season: i64, episode: i64) -> Call {
    Call::NextEpisode(NextEpisode {
        attempt: 1,
        series: "show".to_owned(),
        season,
        episode,
        id: format!("e{season}-{episode}"),
        library: Some("9".to_owned()),
    })
}

fn found(server: &Server, call: &Call) -> Option<String> {
    match server.make(call).unwrap() {
        Answer::NextEpisode(next) => next.map(|next| next.content_id),
        answer => panic!("{answer:?}"),
    }
}

#[test]
fn the_next_episode_is_the_next_number_of_the_season() {
    let server = Server::with(&[("/episodes", rows(1, &[5, 3, 4]))]);
    assert_eq!(found(&server, &after(1, 4)).unwrap(), "e1-5");
    let asked = server.asked();
    assert_eq!(asked.len(), 1);
    assert!(asked[0].contains("show") && asked[0].contains("library_id=9"));
}

#[test]
fn after_a_file_of_two_episodes_comes_the_one_after_both() {
    let mut rows = rows(1, &[4, 5, 6]);
    rows["items"][0]["episode_number_end"] = json!(5);
    let server = Server::with(&[("/episodes", rows)]);
    assert_eq!(found(&server, &after(1, 4)).unwrap(), "e1-6");
    // An episode that isn't in the list goes by its own number.
    assert_eq!(found(&server, &after(1, 3)).unwrap(), "e1-4");
}

#[test]
fn after_a_seasons_last_one_comes_the_first_of_the_next_with_any() {
    let season =
        |number: i64, count: i64| json!({ "season_number": number, "episode_count": count });
    let seasons = json!({ "items": [season(0, 3), season(1, 4), season(2, 0), season(3, 2)] });
    let server = Server::with(&[
        ("/seasons/1/episodes", rows(1, &[3, 4])),
        ("/seasons/3/episodes", rows(3, &[2, 1])),
        ("/seasons", seasons.clone()),
    ]);
    assert_eq!(found(&server, &after(1, 4)).unwrap(), "e3-1");
    assert_eq!(server.asked().len(), 3);

    // After the last season comes nothing, and never a special.
    let server = Server::with(&[
        ("/seasons/3/episodes", rows(3, &[1, 2])),
        ("/seasons", seasons),
    ]);
    assert_eq!(found(&server, &after(3, 2)), None);
}

#[test]
fn a_series_logo_is_its_own_titles() {
    let show =
        json!({ "content_id": "show", "type": "series", "logo_url": "https://a.example/l.png" });
    let server = Server::with(&[("show", show)]);
    let call = Call::SeriesLogo {
        start: 1,
        series: "show".to_owned(),
        library: None,
    };
    let stop = Stop::default();
    assert!(call.at_hand(server.api(&stop), &server.memory).is_none());
    let logo = |answer| match answer {
        Answer::Logo(Some(logo)) => logo.url().to_owned(),
        answer => panic!("{answer:?}"),
    };
    assert_eq!(logo(server.make(&call).unwrap()), "https://a.example/l.png");
    // The session has the title now.
    let known = call.at_hand(server.api(&stop), &server.memory);
    assert_eq!(logo(known.unwrap()), "https://a.example/l.png");
}

#[test]
fn the_marks_are_those_of_the_file() {
    let marks =
        json!({ "marker_segments": [{ "kind": "intro", "start_seconds": 1, "end_seconds": 9 }] });
    let server = Server::with(&[("/markers/files/42", marks)]);
    let call = Call::Markers {
        attempt: 1,
        file: "42".to_owned(),
    };
    let Answer::Markers(Some(marks)) = server.make(&call).unwrap() else {
        panic!("no marks");
    };
    assert_eq!(marks.count(MarkerKind::Intro), 1);
}

#[test]
fn the_settings_are_read_and_changed_in_the_sessions_memory() {
    let bodies = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&bodies);
    let http = TestServer::start(move |request| {
        if request.method == "GET" {
            let row = json!({ "key": "playback.next_up_prompt_seconds", "value": 45, "scope": "profile" });
            return ok(&json!({ "items": [row], "revision": 1 }));
        }
        let place = request.target.split('?').next().unwrap().to_owned();
        seen.lock().unwrap().push(place);
        Reply::status(204)
    });
    let server = Server {
        http,
        memory: Memory::default(),
    };
    let read = Call::ReadSettings {
        attempt: 1,
        viewer: 0,
    };
    server.make(&read).unwrap();
    let settings = || server.memory.settings.known().playback;
    assert_eq!(settings().next_up_prompt_seconds.value, 45);
    let save = Call::SaveMode {
        attempt: 1,
        viewer: 0,
        mode: NextEpisodeMode::Ask,
    };
    server.make(&save).unwrap();
    assert!(!settings().auto_play_next.value);
    let stored = bodies.lock().unwrap().join(" ");
    assert!(stored.contains("playback.auto_play_next"), "{stored}");
    // They count for every later player, whatever becomes of this one.
    assert!(read.outlives_the_visit() && save.outlives_the_visit());
}

#[test]
fn the_log_names_them_as_it_always_has() {
    let names = [
        (after(1, 4), "up next"),
        (
            Call::NextTitle {
                advance: 1,
                id: "e".to_owned(),
                library: None,
            },
            "up next advance",
        ),
        (
            Call::Auto {
                advance: 1,
                audio_language: None,
            },
            "up next track policy",
        ),
    ];
    for (call, name) in names {
        assert_eq!(call.name(), name);
        assert!(!call.outlives_the_visit());
    }
}
