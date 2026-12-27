//! Where a play is and where it ended, as the server and the journal hear it.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::player::*;
use crate::api::ApiError;
use crate::player_session::error::SessionError;
use crate::test_http::{Reply, Request, TestServer};

/// A session that is attached at the film's beginning.
fn playing(server: &TestServer, folder: &Folder) -> Player {
    let player = Player::open(server, folder, NEVER);
    player.at("attach", 0.0, false).unwrap();
    player
}

fn bodies(server: &TestServer) -> Vec<Value> {
    server.requests().iter().map(body).collect()
}

fn told(server: &TestServer, field: &str) -> Vec<Value> {
    bodies(server)
        .iter()
        .map(|body| body[field].clone())
        .collect()
}

fn methods(server: &TestServer) -> Vec<String> {
    server
        .requests()
        .into_iter()
        .map(|request| request.method)
        .collect()
}

fn is_impossible(result: Result<Value, SessionError>, expected: &str) -> bool {
    matches!(result, Err(SessionError::Impossible(message)) if message == expected)
}

fn is_invalid(result: Result<Value, SessionError>, expected: &str) -> bool {
    matches!(result, Err(SessionError::Api(ApiError::Invalid(message))) if message == expected)
}

fn is_stopped(result: Result<Value, SessionError>) -> bool {
    matches!(result, Err(SessionError::Api(ApiError::Stopped)))
}

#[test]
fn the_numbers_of_a_sessions_reports_only_grow() {
    let (server, folder) = (TestServer::start(agreeable), Folder::new());
    let player = playing(&server, &folder);
    for position in 1..=20 {
        player.at("post", f64::from(position), false).unwrap();
    }
    assert_eq!(
        told(&server, "sequence"),
        (1..=20).map(Value::from).collect::<Vec<_>>()
    );
    for request in server.requests() {
        assert_eq!(
            (request.method.as_str(), request.path()),
            ("POST", "/api/v2/playback/session/progress")
        );
        let profile = request
            .headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("x-profile-id"));
        assert_eq!(profile.unwrap().1, "profile");
        assert_eq!(body(&request)["installation_id"], "installation");
    }
    let entry = folder.entry();
    assert_eq!(entry["sequence"], 20);
    assert_eq!(entry.get("progress"), None);
    assert_eq!(
        entry["last_position"],
        json!({ "position": 20, "is_paused": false })
    );
}

#[test]
fn a_report_is_written_as_it_always_was() {
    let (server, folder) = (TestServer::start(agreeable), Folder::new());
    let player = playing(&server, &folder);
    player.at("post", 10.0, false).unwrap();
    player.at("stop", 17.25, true).unwrap();
    let texts = server
        .requests()
        .into_iter()
        .map(|request| String::from_utf8(request.body).unwrap());
    let texts = texts.collect::<Vec<_>>();
    assert_eq!(
        texts[0],
        r#"{"installation_id":"installation","is_paused":false,"position":10,"sequence":1}"#
    );
    let id = &folder.entry()["stop"]["stop_id"];
    let start = r#"{"installation_id":"installation","is_paused":true,"position":17.25,"sequence":2,"stop_id":"#;
    assert_eq!(texts[1], format!("{start}{id}}}"));
}

#[test]
fn a_stop_ends_the_session_at_its_exact_place() {
    let (server, folder) = (TestServer::start(agreeable), Folder::new());
    let player = playing(&server, &folder);
    player.at("post", 10.0, false).unwrap();
    player.at("stop", 17.25, true).unwrap();
    assert_eq!(methods(&server), ["POST", "DELETE"]);
    assert_eq!(server.requests()[1].path(), "/api/v2/playback/session");
    let entry = folder.entry();
    assert_eq!(
        (&entry["terminal"], entry.get("progress")),
        (&json!(true), None)
    );
    assert_eq!(entry["last_position"]["position"], 17.25);
    assert!(is_impossible(
        player.at("post", 20.0, false),
        "Playback is stopping or no longer active."
    ));
    // Another stop, or the next start of the app, has nothing to add.
    player.at("stop", 99.0, false).unwrap();
    assert_eq!(player.run(json!({ "ask": "replay" })).unwrap(), 0);
    assert_eq!(server.requests().len(), 2);
}

/// Silo saves nothing for place 0. A stop without a place would save the one the session was started with.
#[test]
fn a_play_that_was_left_before_its_first_picture_says_place_zero() {
    let (server, folder) = (TestServer::start(agreeable), Folder::new());
    let player = playing(&server, &folder);
    player.at("stop", 0.0, true).unwrap();
    assert_eq!(methods(&server), ["DELETE"]);
    let stop = &bodies(&server)[0];
    assert_eq!(
        (&stop["position"], &stop["sequence"]),
        (&json!(0), &json!(1))
    );
    assert_eq!(folder.entry()["terminal"], true);
}

#[test]
fn a_report_without_an_answer_goes_out_again_before_the_next() {
    let asked = AtomicUsize::new(0);
    let server = TestServer::start(move |request| match asked.fetch_add(1, Ordering::AcqRel) {
        0 => Reply::Drop,
        _ => agreeable(request),
    });
    let folder = Folder::new();
    let player = playing(&server, &folder);
    let lost = player.at("post", 10.0, false);
    assert!(matches!(
        lost,
        Err(SessionError::Api(ApiError::NoAnswer(_)))
    ));
    assert_eq!(folder.entry()["progress"]["sequence"], 1);
    player.at("post", 23.0, true).unwrap();
    let sent = bodies(&server);
    assert_eq!(sent[0], sent[1]);
    assert_eq!(told(&server, "sequence"), [1, 1, 2]);
    assert_eq!(
        (&sent[2]["position"], &sent[2]["is_paused"]),
        (&json!(23), &json!(true))
    );
    assert_eq!(folder.entry().get("progress"), None);
}

#[test]
fn an_answer_that_doesnt_fit_the_report_leaves_it_unanswered() {
    let accepted = |outcome: &str, sequence: i64, position: i64, is_paused: bool| json!({ "outcome": outcome, "accepted": { "sequence": sequence, "position": position, "is_paused": is_paused } });
    for receipt in [
        json!({ "outcome": "applied" }),
        accepted("stopped", 1, 10, false),
        accepted("applied", 0, 10, false),
        accepted("replayed", 1, 11, false),
        accepted("applied", 1, 10, true),
    ] {
        let (server, folder) = (
            TestServer::start(move |_| reply(200, receipt.clone())),
            Folder::new(),
        );
        let player = playing(&server, &folder);
        let message = "Playback returned an inconsistent progress receipt.";
        assert!(is_invalid(player.at("post", 10.0, false), message));
        assert_eq!(folder.entry()["progress"]["sequence"], 1);
    }
}

#[test]
fn a_later_number_that_the_server_has_is_gone_on_from() {
    let asked = AtomicUsize::new(0);
    let server = TestServer::start(move |request| match asked.fetch_add(1, Ordering::AcqRel) {
        0 => reply(
            200,
            json!({ "outcome": "stale_sample",
            "accepted": { "sequence": 8, "position": 40, "is_paused": true } }),
        ),
        _ => agreeable(request),
    });
    let folder = Folder::new();
    let player = playing(&server, &folder);
    player.at("post", 10.0, false).unwrap();
    player.at("post", 12.0, false).unwrap();
    assert_eq!(told(&server, "sequence"), [1, 9]);
}

#[test]
fn the_journal_takes_a_place_every_ten_seconds_of_film_and_every_pause() {
    let (server, folder) = (TestServer::start(agreeable), Folder::new());
    let player = playing(&server, &folder);
    for (position, is_paused, kept) in [
        (4.0, false, 0.0),
        (9.99, false, 0.0),
        (10.0, false, 10.0),
        (19.99, false, 10.0),
        // Back counts too.
        (0.0, false, 0.0),
        (0.25, true, 0.25),
    ] {
        player.at("place", position, is_paused).unwrap();
        assert_eq!(
            folder.entry()["last_position"]["position"].as_f64(),
            Some(kept)
        );
    }
    assert_eq!(folder.entry()["last_position"]["is_paused"], true);
    assert_eq!(server.requests().len(), 0);
}

#[test]
fn a_skip_is_told_however_short_it_is() {
    let (server, folder) = (TestServer::start(agreeable), Folder::new());
    let player = Player::open(&server, &folder, NEVER);
    player.at("attach", 3.0, true).unwrap();
    player.at("post", 0.0, true).unwrap();
    assert_eq!(
        folder.entry()["last_position"],
        json!({ "position": 0, "is_paused": true })
    );
    player.at("stop", 0.0, true).unwrap();
    assert_eq!(told(&server, "position"), [0, 0]);
    assert_eq!(told(&server, "is_paused"), [true, true]);
}

#[test]
fn a_play_is_reported_again_and_again_also_while_it_is_paused() {
    let (server, folder) = (TestServer::start(agreeable), Folder::new());
    let player = Player::open(&server, &folder, Duration::from_millis(60));
    player.at("attach", 42.0, true).unwrap();
    let watch = player.ask(json!({ "ask": "watch", "session": "session", "renews": true }));
    wait_until(|| server.requests().len() >= 2);
    player.call_off(watch);
    assert!(is_stopped(player.answer(watch)));
    assert_eq!(told(&server, "sequence")[..2], [1, 2]);
    assert_eq!(told(&server, "position")[..2], [42, 42]);
    assert_eq!(told(&server, "is_paused")[..2], [true, true]);
}

#[test]
fn a_report_is_due_ten_seconds_after_the_last_one_whatever_that_was() {
    let (server, folder) = (TestServer::start(agreeable), Folder::new());
    let interval = Duration::from_millis(400);
    let player = Player::open(&server, &folder, interval);
    player.at("attach", 1.0, false).unwrap();
    let watch = player.ask(json!({ "ask": "watch", "session": "session", "renews": true }));
    std::thread::sleep(interval / 2);
    player.at("post", 2.0, false).unwrap();
    player.at("place", 3.0, false).unwrap();
    let posted = Instant::now();
    // The look after 400 ms finds the post too young, and the next one tells the newest place.
    wait_until(|| server.requests().len() >= 2);
    assert!(posted.elapsed() >= interval, "{:?}", posted.elapsed());
    assert_eq!(told(&server, "position")[..2], [2, 3]);
    player.call_off(watch);
}

#[test]
fn a_session_that_ended_with_the_app_is_stopped_at_its_last_known_place() {
    for is_acknowledged in [false, true] {
        let (server, folder) = (TestServer::start(agreeable), Folder::new());
        let before = playing(&server, &folder);
        let ask = if is_acknowledged { "post" } else { "place" };
        before.at(ask, 10.0, false).unwrap();
        before.at("place", 15.0, false).unwrap();
        drop(before);
        let already = server.requests().len();

        let player = Player::open(&server, &folder, NEVER);
        assert_eq!(player.run(json!({ "ask": "replay" })).unwrap(), 1);
        assert_eq!(methods(&server)[already..], ["GET", "DELETE"]);
        let stop = &bodies(&server)[already + 1];
        assert_eq!(stop["position"], 10);
        assert_eq!(stop["sequence"], if is_acknowledged { 2 } else { 1 });
        assert_eq!(folder.entry()["terminal"], true);
        assert_eq!(player.run(json!({ "ask": "replay" })).unwrap(), 0);
        assert_eq!(server.requests().len(), already + 2);
    }
}

#[test]
fn a_stop_that_failed_goes_out_again_unchanged_after_the_next_start() {
    let wrong = Mutex::new(true);
    let server = TestServer::start(move |request| {
        match request.method == "DELETE" && std::mem::take(&mut *wrong.lock().unwrap()) {
            true => reply(
                200,
                json!({ "outcome": "stopped", "stop_id": "wrong-stop" }),
            ),
            false => agreeable(request),
        }
    });
    let folder = Folder::new();
    let before = playing(&server, &folder);
    let message = "The playback stop receipt did not match the request.";
    assert!(is_invalid(before.at("stop", 37.75, true), message));
    assert_eq!(folder.entry()["terminal"], false);
    assert!(is_impossible(
        before.at("post", 50.0, false),
        "Playback is stopping or no longer active."
    ));
    drop(before);

    let player = Player::open(&server, &folder, NEVER);
    assert_eq!(player.run(json!({ "ask": "replay" })).unwrap(), 1);
    assert_eq!(bodies(&server)[0], bodies(&server)[2]);
    assert_eq!(folder.entry()["terminal"], true);
}

#[test]
fn nothing_is_sent_for_another_owner() {
    for changed in [
        "origin",
        "login_id",
        "account_id",
        "profile_id",
        "installation_id",
    ] {
        let (server, folder) = (TestServer::start(agreeable), Folder::new());
        let mut other = owner(&server.base);
        other[changed] = json!("other");
        let entry = json!([{ "owner": other, "session_id": "session", "sequence": 0,
            "last_position": { "position": 10, "is_paused": false }, "terminal": false }]);
        std::fs::create_dir_all(&folder.0).unwrap();
        std::fs::write(folder.journal(), entry.to_string()).unwrap();
        let player = Player::open(&server, &folder, NEVER);
        assert_eq!(player.run(json!({ "ask": "replay" })).unwrap(), 0);
        assert_eq!(server.requests().len(), 0, "{changed}");
        assert_eq!(folder.entry()["terminal"], false);
    }
}

#[test]
fn a_session_that_plays_isnt_replayed_nor_one_of_another_installation() {
    let server = TestServer::start(|_| {
        let mut offer = capabilities();
        offer["installation_id"] = json!("new-installation");
        reply(200, offer)
    });
    let folder = Folder::new();
    let player = playing(&server, &folder);
    assert_eq!(player.run(json!({ "ask": "replay" })).unwrap(), 0);
    assert_eq!(server.requests().len(), 0);
    let restarted = Player::open(&server, &folder, NEVER);
    assert_eq!(restarted.run(json!({ "ask": "replay" })).unwrap(), 0);
    assert_eq!(methods(&server), ["GET"]);
}

#[test]
fn another_viewer_ends_everything_of_this_one() {
    let (server, folder) = (TestServer::start(agreeable), Folder::new());
    let player = playing(&server, &folder);
    player.is_current.store(false, Ordering::Release);
    for ask in ["attach", "place", "post", "stop"] {
        assert!(is_stopped(player.at(ask, 10.0, false)), "{ask}");
    }
    assert!(is_stopped(
        player.run(json!({ "ask": "abandon", "session": "session" }))
    ));
    assert!(is_stopped(player.run(json!({ "ask": "replay" }))));
    assert_eq!(server.requests().len(), 0);
    assert_eq!(folder.entry().get("stop"), None);
}

#[test]
fn what_the_journal_cant_take_isnt_sent() {
    let (server, folder) = (TestServer::start(agreeable), Folder::new());
    let player = playing(&server, &folder);
    let kept = std::fs::read(folder.journal()).unwrap();
    // A file where the journal's folder was.
    std::fs::remove_dir_all(&folder.0).unwrap();
    std::fs::write(&folder.0, "in the way").unwrap();
    assert!(matches!(
        player.at("post", 0.0, false),
        Err(SessionError::Journal(_))
    ));
    assert_eq!(server.requests().len(), 0);
    std::fs::remove_file(&folder.0).unwrap();
    std::fs::create_dir_all(&folder.0).unwrap();
    std::fs::write(folder.journal(), kept).unwrap();
    // The number wasn't used up.
    player.at("post", 0.0, false).unwrap();
    assert_eq!(told(&server, "sequence"), [1]);
}

#[test]
fn a_busy_server_gets_the_same_stop_three_times_at_most() {
    for refusals in [2, 3] {
        let asked = AtomicUsize::new(0);
        let server = TestServer::start(move |request| {
            match asked.fetch_add(1, Ordering::AcqRel) < refusals {
                true => reply(503, json!({ "title": "Unavailable", "status": 503 })),
                false => agreeable(request),
            }
        });
        let folder = Folder::new();
        let player = playing(&server, &folder);
        let began = Instant::now();
        let result = player.at("stop", 1.0, false);
        assert!(began.elapsed() >= Duration::from_millis(750));
        assert_eq!(result.is_ok(), refusals == 2);
        let sent = bodies(&server);
        assert!(sent.len() == 3 && sent.iter().all(|body| *body == sent[0]));
        assert_eq!(folder.entry()["terminal"], refusals == 2);
    }
}

/// Only the player knows whether it still wants its stop: a refused login isn't renewed for it.
#[test]
fn a_refused_login_is_renewed_for_a_report_but_not_for_a_stop() {
    let is_second = |request: &Request| {
        request.headers.iter().any(|(name, value)| {
            name.eq_ignore_ascii_case("authorization") && value == "Bearer second"
        })
    };
    let server = TestServer::start(move |request| match is_second(request) {
        true => agreeable(request),
        false => Reply::status(401),
    });
    let folder = Folder::new();
    let player = playing(&server, &folder);
    player.at("post", 1.0, false).unwrap();
    assert_eq!(*player.refused.lock().unwrap(), ["first"]);
    let sent = bodies(&server);
    assert!(sent.len() == 2 && sent[0] == sent[1]);
    let refused = player.at("stop", 1.0, false);
    assert!(
        matches!(refused, Err(SessionError::Api(ApiError::Refused(refusal))) if refusal.status == 401)
    );
    assert_eq!(server.requests().len(), 3);
    assert_eq!(player.refused.lock().unwrap().len(), 1);
}

#[test]
fn a_stop_that_another_one_beat_or_that_nobody_knows_is_settled() {
    let won = json!({ "outcome": "replayed", "stop_id": "another-winning-stop" });
    for (status, answer) in [
        (200, won),
        (404, json!({ "title": "Not found", "status": 404 })),
    ] {
        let (server, folder) = (
            TestServer::start(move |_| reply(status, answer.clone())),
            Folder::new(),
        );
        let player = playing(&server, &folder);
        player.at("stop", 12.0, false).unwrap();
        assert_eq!(folder.entry()["terminal"], true);
        assert_eq!(server.requests().len(), 1);
    }
}

#[test]
fn no_place_in_a_film_reaches_neither_the_journal_nor_the_server() {
    let (server, folder) = (TestServer::start(agreeable), Folder::new());
    let player = playing(&server, &folder);
    for ask in ["attach", "place", "post", "stop"] {
        assert!(
            matches!(player.at(ask, -1.0, false), Err(SessionError::Position)),
            "{ask}"
        );
    }
    assert_eq!(server.requests().len(), 0);
    assert_eq!(folder.entry()["sequence"], 0);
}

#[test]
fn a_session_is_taken_on_once_and_an_unknown_one_not_at_all() {
    let (server, folder) = (TestServer::start(agreeable), Folder::new());
    let player = playing(&server, &folder);
    assert!(is_impossible(
        player.at("attach", 0.0, false),
        "This playback session is already journaled."
    ));
    let unknown = json!({ "ask": "stop", "session": "other", "position": 0, "is_paused": true });
    assert!(is_impossible(
        player.run(unknown),
        "This playback session has no journal authority."
    ));
}

#[test]
fn a_lost_session_is_settled_without_a_word_to_the_server() {
    let (server, folder) = (TestServer::start(agreeable), Folder::new());
    let player = playing(&server, &folder);
    player
        .run(json!({ "ask": "abandon", "session": "session" }))
        .unwrap();
    assert_eq!(folder.entry()["terminal"], true);
    assert!(is_impossible(
        player.at("post", 10.0, false),
        "Playback is stopping or no longer active."
    ));
    player
        .run(json!({ "ask": "abandon", "session": "session" }))
        .unwrap();
    assert_eq!(server.requests().len(), 0);
}

#[test]
fn reports_go_on_until_the_server_ends_or_loses_the_session() {
    let ended = ("playback_session_ended", 410, json!("no_progress"));
    let lost = ("playback_session_not_found", 404, Value::Null);
    for ((code, status, reason), renews, expected) in [
        (ended.clone(), true, json!({ "end": "no_progress" })),
        (ended, false, json!({ "end": "no_progress" })),
        (lost, true, json!({ "end": null })),
    ] {
        let asked = AtomicUsize::new(0);
        // A server that restarts: no answer, a proxy's page, a busy server.
        let server = TestServer::start(move |_| match asked.fetch_add(1, Ordering::AcqRel) {
            0 => Reply::Drop,
            1 => Reply::ok(b"<html>".to_vec()),
            2 => reply(503, json!({ "title": "Unavailable" })),
            _ => problem(status, code, reason.clone()),
        });
        let folder = Folder::new();
        let player = Player::open(&server, &folder, Duration::from_millis(20));
        player.at("attach", 5.0, false).unwrap();
        let watch = json!({ "ask": "watch", "session": "session", "renews": renews });
        assert_eq!(player.run(watch).unwrap(), expected);
        let sent = bodies(&server);
        assert!(sent.len() == 4 && sent.iter().all(|body| *body == sent[0]));
    }
}

/// Right after a renewal the player starts no other session: only the server's own end is heard then.
#[test]
fn a_loss_that_isnt_renewed_doesnt_end_the_reports() {
    let asked = AtomicUsize::new(0);
    let server = TestServer::start(move |_| match asked.fetch_add(1, Ordering::AcqRel) {
        0..=2 => problem(404, "playback_session_not_found", Value::Null),
        _ => problem(410, "playback_session_paused_timeout", Value::Null),
    });
    let folder = Folder::new();
    let player = Player::open(&server, &folder, Duration::from_millis(20));
    player.at("attach", 5.0, false).unwrap();
    let watch = json!({ "ask": "watch", "session": "session", "renews": false });
    assert_eq!(
        player.run(watch).unwrap(),
        json!({ "end": "paused_timeout" })
    );
    assert_eq!(server.requests().len(), 4);
}

#[test]
fn the_reports_end_when_the_journal_cant_be_written() {
    let (server, folder) = (TestServer::start(agreeable), Folder::new());
    let player = Player::open(&server, &folder, Duration::from_millis(20));
    player.at("attach", 5.0, false).unwrap();
    std::fs::remove_dir_all(&folder.0).unwrap();
    std::fs::write(&folder.0, "in the way").unwrap();
    let watch = player.run(json!({ "ask": "watch", "session": "session", "renews": true }));
    assert!(matches!(watch, Err(SessionError::Journal(_))));
    assert_eq!(server.requests().len(), 0);
    std::fs::remove_file(&folder.0).unwrap();
}

/// The server holds back its answer to a report until the test ends.
fn silent_to_reports() -> (TestServer, std::sync::mpsc::Sender<()>) {
    let (release, held) = channel::<()>();
    let held = Mutex::new(held);
    let server = TestServer::start(move |request| {
        if request.method == "POST" && body(request)["sequence"] == 1 {
            let _ = held.lock().unwrap().recv_timeout(Duration::from_secs(8));
        }
        agreeable(request)
    });
    (server, release)
}

#[test]
fn a_stop_doesnt_wait_for_a_report_that_was_called_off() {
    let (server, release) = silent_to_reports();
    let folder = Folder::new();
    let player = playing(&server, &folder);
    let post = player.ask(place("post", 10.0, false));
    wait_until(|| server.requests().len() == 1);
    player.call_off(post);
    let began = Instant::now();
    player.at("stop", 11.0, true).unwrap();
    assert!(
        began.elapsed() < Duration::from_secs(2),
        "{:?}",
        began.elapsed()
    );
    assert!(is_stopped(player.answer(post)));
    assert_eq!(told(&server, "sequence"), [1, 2]);
    drop(release);
}

#[test]
fn of_the_posts_that_wait_only_the_newest_is_sent() {
    let (server, release) = silent_to_reports();
    let folder = Folder::new();
    let player = playing(&server, &folder);
    let first = player.ask(place("post", 10.0, false));
    wait_until(|| server.requests().len() == 1);
    let waiting = [20.0, 30.0, 40.0].map(|position| player.ask(place("post", position, false)));
    release.send(()).unwrap();
    for number in [first, waiting[0], waiting[1], waiting[2]] {
        player.answer(number).unwrap();
    }
    assert_eq!(told(&server, "position"), [10, 40]);
}

#[test]
fn a_post_gives_up_after_two_seconds_and_goes_out_again_with_the_next() {
    let (server, release) = silent_to_reports();
    let folder = Folder::new();
    let player = playing(&server, &folder);
    let began = Instant::now();
    assert!(is_stopped(player.at("post", 10.0, false)));
    assert!((2.0..5.0).contains(&began.elapsed().as_secs_f64()));
    assert_eq!(folder.entry()["progress"]["position"], 10);
    drop(release);
    player.at("post", 20.0, false).unwrap();
    assert_eq!(told(&server, "position"), [10, 10, 20]);
}

/// The caller waited its four seconds behind something else: the next start of the app sends what the journal has.
#[test]
fn a_stop_that_was_called_off_before_its_turn_is_in_the_journal() {
    let (server, release) = silent_to_reports();
    let folder = Folder::new();
    let player = playing(&server, &folder);
    player.ask(place("post", 10.0, false));
    wait_until(|| server.requests().len() == 1);
    let stop = player.ask(place("stop", 12.0, true));
    player.call_off(stop);
    release.send(()).unwrap();
    assert!(is_stopped(player.answer(stop)));
    let entry = folder.entry();
    assert_eq!(
        (&entry["stop"]["position"], &entry["terminal"]),
        (&json!(12), &json!(false))
    );
    assert_eq!(methods(&server), ["POST"]);
    assert_eq!(player.run(json!({ "ask": "replay" })).unwrap(), 1);
    assert_eq!(bodies(&server).last().unwrap()["position"], 12);
}

#[test]
fn a_question_that_cant_be_read_is_answered_too() {
    let (server, folder) = (TestServer::start(agreeable), Folder::new());
    let player = Player::open(&server, &folder, NEVER);
    for question in [
        json!({ "ask": "unknown" }),
        json!({ "ask": "post", "session": "session" }),
    ] {
        assert!(matches!(player.run(question), Err(SessionError::Broken(_))));
    }
}

fn wait_until(is_so: impl Fn() -> bool) {
    let began = Instant::now();
    while !is_so() {
        assert!(began.elapsed() < Duration::from_secs(10), "it never came");
        std::thread::sleep(Duration::from_millis(5));
    }
}
