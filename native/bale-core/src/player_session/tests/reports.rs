//! Where a play is, as the server and the journal hear it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::player::*;
use crate::api::ApiError;
use crate::player_session::error::SessionError;
use crate::test_http::{Reply, Request, TestServer};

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
    let posted = Instant::now();
    player.at("post", 2.0, false).unwrap();
    player.at("place", 3.0, false).unwrap();
    // The look after 400 ms finds the post too young, and the next one tells the newest place.
    wait_until(|| server.requests().len() >= 2);
    assert!(posted.elapsed() >= interval, "{:?}", posted.elapsed());
    assert_eq!(told(&server, "position")[..2], [2, 3]);
    player.call_off(watch);
}

#[test]
fn another_viewer_ends_everything_of_this_one() {
    let (server, folder) = (TestServer::start(agreeable), Folder::new());
    let player = playing(&server, &folder);
    player.change_viewer();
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

/// Only the player knows whether it still wants its stop: a refused login isn't renewed for it.
#[test]
fn a_refused_login_is_renewed_for_a_report_but_not_for_a_stop() {
    let is_second = |request: &Request| {
        request.headers.iter().any(|(name, value)| {
            name.eq_ignore_ascii_case("authorization") && value == "Bearer second"
        })
    };
    let refuses_all = Arc::new(AtomicBool::new(false));
    let refuses = refuses_all.clone();
    let server = TestServer::start(move |request| {
        match is_second(request) && !refuses.load(Ordering::Acquire) {
            true => agreeable(request),
            false => Reply::status(401),
        }
    });
    let folder = Folder::new();
    let player = playing(&server, &folder);
    player.at("post", 1.0, false).unwrap();
    assert_eq!(*player.renewed.lock().unwrap(), ["refresh"]);
    let sent = bodies(&server);
    assert!(sent.len() == 2 && sent[0] == sent[1]);
    refuses_all.store(true, Ordering::Release);
    let refused = player.at("stop", 1.0, false);
    assert!(
        matches!(refused, Err(SessionError::Api(ApiError::Refused(refusal))) if refusal.status == 401)
    );
    assert_eq!(server.requests().len(), 3);
    assert_eq!(player.renewed.lock().unwrap().len(), 1);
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
