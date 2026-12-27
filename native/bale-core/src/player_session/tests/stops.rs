//! Where a play ended, and the stops that go out again after the next start.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use serde_json::json;

use super::player::*;
use crate::test_http::TestServer;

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
