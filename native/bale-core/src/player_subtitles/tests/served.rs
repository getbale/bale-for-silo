//! A play on a real server of the test's own: whose login its files are fetched with, and what a failure says.

use std::time::Duration;

use serde_json::{Value, json};

use super::plans::{ASS, FONTS, SUP, ass, embedded_pgs};
use crate::pgs_schedule::range_at;
use crate::player_session::tests::player::reply;
use crate::player_session::tests::samples;
use crate::player_session::tests::{new_plans, starts::decision};
use crate::player_subtitles::drawn::{Drawn, TextFile};
use crate::player_subtitles::play::{Cancel, FetchError, Play};
use crate::player_subtitles::served_play::ServedPlay;
use crate::test_http::{Reply, Request, TestServer};

/// A server whose play draws `subtitle`, and which answers every other request so.
fn serving(
    subtitle: Value,
    answer: impl Fn(&Request) -> Reply + Send + Sync + 'static,
) -> TestServer {
    let mut plan = samples::plan("plan-0");
    plan["subtitle"] = subtitle;
    plan["source"] = json!({ "duration_seconds": 3600.0, "width": 3840, "height": 2160 });
    TestServer::start(move |request| {
        if request.target.ends_with("/start") {
            return reply(201, decision(plan.clone()));
        }
        answer(request)
    })
}

fn script(play: &ServedPlay) -> TextFile {
    match play.subtitle().map(|subtitle| subtitle.drawn) {
        Some(Drawn::Text(file)) => file,
        other => panic!("{other:?}"),
    }
}

/// What the server was asked for besides the start.
fn files(server: &TestServer) -> Vec<Request> {
    let requests = server.requests().into_iter();
    requests.filter(|request| request.method == "GET").collect()
}

fn header<'a>(request: &'a Request, name: &str) -> Option<&'a str> {
    let mut headers = request.headers.iter();
    let header = headers.find(|(header, _)| header.eq_ignore_ascii_case(name));
    header.map(|(_, value)| value.as_str())
}

const FONT: &str = r#"{"fonts":[{"name":"Font","data":"Zm9udA=="}]}"#;

fn ok(body: &str) -> Reply {
    Reply::ok(body.into())
}

#[test]
fn a_text_and_its_fonts_are_fetched_with_the_viewers_login_only() {
    let server = serving(ass(), |request| match request.target.contains("/fonts") {
        true => ok(FONT),
        false => ok("\u{feff}script"),
    });
    let (player, attempt) = new_plans::play(&server);
    let play = player.served_play(attempt);
    let file = script(&play);
    let fetched = play.fetch_text(&file, &Cancel::default());
    let staged = fetched.unwrap_or_else(|why| panic!("{why:?}")).staged;
    assert_eq!(staged.text(), b"script");

    let files = files(&server);
    let targets: Vec<_> = files.iter().map(|request| &request.target).collect();
    assert_eq!(targets, [ASS, FONTS]);
    for request in &files {
        let login = header(request, "authorization").unwrap();
        assert!(login.starts_with("Bearer "));
        assert_eq!(header(request, "x-profile-id"), Some("profile"));
        assert_eq!(header(request, "x-stream-grant"), None);
    }
}

#[test]
fn the_plan_says_the_films_length_and_size() {
    let server = serving(embedded_pgs(), |_| ok(""));
    let (player, attempt) = new_plans::play(&server);
    let subtitle = player.served_play(attempt).subtitle().unwrap();
    let address = format!("{}{SUP}", server.base);
    assert_eq!(subtitle.drawn, Drawn::Pictures(address));
    assert!(subtitle.is_embedded);
    assert_eq!(subtitle.duration, Some(3600.0));
    assert_eq!(subtitle.video, (3840, 2160));
}

#[test]
fn a_play_that_is_over_has_no_subtitle() {
    let server = serving(ass(), |_| ok(""));
    let (player, attempt) = new_plans::play(&server);
    let play = player.served_play(attempt);
    let forget = json!({ "ask": "forget", "attempt": attempt });
    player.run(forget).unwrap();
    assert_eq!(play.subtitle(), None);
}

#[test]
fn a_window_is_asked_for_by_its_place_in_the_film() {
    let server = serving(embedded_pgs(), |_| ok("pictures"));
    let (player, attempt) = new_plans::play(&server);
    let address = format!("{}{SUP}?file_id=42", server.base);
    let (play, range) = (player.served_play(attempt), range_at(1500.0));
    let window = play.fetch_window(&address, range, &Cancel::default());
    assert_eq!(window.unwrap().text(), b"pictures");
    let expected = format!("{SUP}?file_id=42&windowed=1&position=1470&duration=180");
    assert_eq!(files(&server)[0].target, expected);
}

/// Fetches the play's text and a window of it, and says why each failed.
fn failures(play: &ServedPlay, cancel: &Cancel) -> [Option<FetchError>; 2] {
    let file = script(play);
    [
        play.fetch_text(&file, cancel).err(),
        play.fetch_window(&file.address, range_at(0.0), cancel)
            .err(),
    ]
}

#[test]
fn a_refused_login_is_renewed_once() {
    for refusals in [1, 2] {
        let server = serving(ass(), move |request| {
            match header(request, "authorization") {
                Some("Bearer second") if refusals == 1 => ok("script"),
                _ => Reply::status(401),
            }
        });
        let (player, attempt) = new_plans::play(&server);
        let play = player.served_play(attempt);
        let mut file = script(&play);
        file.fonts = None;
        let why = play.fetch_text(&file, &Cancel::default()).err();
        assert_eq!(why, (refusals == 2).then_some(FetchError::FAILED));
        assert_eq!(files(&server).len(), 2);
        assert_eq!(player.renewed.lock().unwrap().len(), 1);
    }
}

#[test]
fn a_refusal_says_only_that_it_failed() {
    let server = serving(ass(), |_| reply(403, json!({ "detail": "sensitive" })));
    let (player, attempt) = new_plans::play(&server);
    let play = player.served_play(attempt);
    let failed = Some(FetchError::FAILED);
    assert_eq!(failures(&play, &Cancel::default()), [failed, failed]);
}

#[test]
fn another_viewer_gets_none_of_the_plays_files() {
    let server = serving(ass(), |_| ok("script"));
    let (player, attempt) = new_plans::play(&server);
    let play = player.served_play(attempt);
    player.change_viewer();
    let ended = Some(FetchError::ENDED);
    assert_eq!(failures(&play, &Cancel::default()), [ended, ended]);
    assert!(files(&server).is_empty());
}

#[test]
fn a_cancelled_fetch_ends_while_the_server_is_still_sending() {
    let (ready, is_ready) = std::sync::mpsc::channel();
    let (release, resume) = std::sync::mpsc::channel();
    let body = std::sync::Mutex::new(Some(Reply::PausedBody {
        body: b"script".to_vec(),
        ready,
        resume,
    }));
    let server = serving(ass(), move |_| body.lock().unwrap().take().unwrap());
    let (player, attempt) = new_plans::play(&server);
    let play = player.served_play(attempt);
    let mut file = script(&play);
    file.fonts = None;
    let cancel = Cancel::default();
    std::thread::scope(|scope| {
        let fetch = scope.spawn(|| play.fetch_text(&file, &cancel).err());
        is_ready.recv_timeout(Duration::from_secs(10)).unwrap();
        cancel.cancel();
        release.send(()).unwrap();
        assert_eq!(fetch.join().unwrap(), Some(FetchError::ENDED));
    });
    assert_eq!(
        failures(&play, &cancel)[1],
        Some(FetchError::ENDED),
        "and nothing more is asked"
    );
    assert_eq!(files(&server).len(), 1);
}
