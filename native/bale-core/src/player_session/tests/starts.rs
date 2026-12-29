//! Whether a play may start, and its start.

use std::time::Duration;

use serde_json::{Value, json};

use super::player::*;
use super::samples;
use crate::api::ApiError;
use crate::player_session::error::SessionError;
use crate::test_http::{Reply, Request, TestServer};

pub const NO_LIMITS: &str = r#"{"mode":"always","ignored":false}"#;

/// The server's answer to a start or a new plan.
pub fn decision(plan: Value) -> Value {
    json!({ "outcome": "playable", "session_id": "session", "playback_plan": plan,
        "server_features": ["seek_reanchor_v1", "playback_plan_summary_v1"] })
}

pub fn limits() -> Value {
    serde_json::from_str(NO_LIMITS).unwrap()
}

pub fn start_question() -> Value {
    json!({ "ask": "start", "arguments": samples::start_arguments(), "delivery": "auto",
        "installation": "installation", "server_features": ["sequenced_progress_v1"],
        "connection": { "sends_estimates": false, "estimate_kbps": null, "limits": limits() } })
}

fn admission(profile: &str) -> Value {
    let starting = json!({ "profile_id": profile, "installation": "installation" });
    json!({ "ask": "offer", "head_start": null, "starts": starting })
}

fn admitting(change: impl Fn(&mut Value) + Send + Sync + 'static) -> TestServer {
    TestServer::start(move |_| {
        let mut offered = capabilities();
        change(&mut offered);
        reply(200, offered)
    })
}

fn impossible(answer: Result<Value, SessionError>) -> &'static str {
    match answer {
        Err(SessionError::Impossible(what)) => what,
        Err(_) => panic!("another failure"),
        Ok(answer) => panic!("{answer}"),
    }
}

#[test]
fn a_play_starts_only_where_its_samples_are_counted() {
    let refused = "Sequenced video playback is unavailable for this profile.";
    let other = "The playback installation does not match the server capabilities.";
    for (field, value, answer) in [
        ("allowed", json!(false), refused),
        ("allowed", Value::Null, refused),
        ("state", json!("disabled"), refused),
        ("protocol_versions", json!([1, 2]), refused),
        ("protocol_versions", Value::Null, refused),
        ("features", json!([]), refused),
        ("features", Value::Null, refused),
        ("installation_id", json!("another"), other),
        ("installation_id", Value::Null, other),
    ] {
        let named = value.clone();
        let server = admitting(move |offered| offered[field] = value.clone());
        let player = Player::without_journal(&server, NEVER);
        assert_eq!(
            impossible(player.run(admission("profile"))),
            answer,
            "{field} {named}"
        );
    }
    let server = admitting(|_| {});
    let player = Player::without_journal(&server, NEVER);
    player.run(admission("profile")).unwrap();
}

/// Whoever only wants to know what the server offers is told, whatever it is.
#[test]
fn an_offer_without_a_start_admits_nobody() {
    let server = admitting(|offered| offered["allowed"] = json!(false));
    let player = Player::without_journal(&server, NEVER);
    let offer = json!({ "ask": "offer", "head_start": null, "starts": null });
    let offer = player.run(offer).unwrap();
    assert_eq!(offer["capabilities"]["allowed"], false);
}

#[test]
fn a_start_for_another_profile_asks_the_server_nothing() {
    let server = admitting(|_| {});
    let player = Player::without_journal(&server, NEVER);
    let answer = impossible(player.run(admission("another")));
    assert_eq!(answer, "The playback profile changed.");
    assert!(server.requests().is_empty());
}

#[test]
fn a_start_goes_out_with_what_was_agreed_on() {
    let server = TestServer::start(|_| reply(201, decision(samples::plan("plan-1"))));
    let player = Player::without_journal(&server, NEVER);
    let mut question = start_question();
    question["server_features"] = json!(["subrip_sidecar_v1"]);
    question["connection"]["sends_estimates"] = json!(true);
    question["connection"]["estimate_kbps"] = json!(48_000);
    let number = player.ask(question);
    let started = player.answer(number).unwrap();

    assert_eq!(started["decision"]["session_id"], "session");
    assert_eq!(started["attempt"], number);
    assert_eq!(started["estimate_kbps"], 48_000);
    assert_eq!(started["asked"]["file_id"], "42");
    assert_eq!(started["asked"]["quality_preference"], "auto");
    assert_eq!(started["asked"]["audio_track_index"], Value::Null);
    let request = &server.requests()[0];
    assert_eq!(
        (&*request.method, &*request.target),
        ("POST", "/api/v2/playback/start")
    );
    let sent = body(request);
    assert_eq!(sent["installation_id"], "installation");
    assert_eq!(sent["bandwidth_estimate_kbps"], 48_000);
    assert_eq!(sent["bandwidth_estimate_source"], "probe");
    let features = sent["client_features"].as_array().unwrap();
    for feature in ["subrip_sidecar_v1", "buffering_quality_v1"] {
        assert!(features.contains(&json!(feature)), "{feature}");
    }
}

fn is_enabled(request: &Request, delivery: &str) -> Value {
    body(request)["client_playback_context"]["deliveries"][delivery]["enabled"].clone()
}

#[test]
fn a_debug_start_offers_its_one_delivery_only() {
    let server = TestServer::start(|_| reply(201, decision(samples::plan("plan-1"))));
    let player = Player::without_journal(&server, NEVER);
    for delivery in ["auto", "progressive"] {
        let mut question = start_question();
        question["delivery"] = json!(delivery);
        player.run(question).unwrap();
    }
    let requests = server.requests();
    assert_eq!(is_enabled(&requests[0], "original_http"), true);
    assert_eq!(is_enabled(&requests[1], "original_http"), false);
}

#[test]
fn a_debug_start_over_hls_changes_nothing_but_what_it_offers() {
    let server = TestServer::start(|_| reply(201, decision(samples::plan("plan-1"))));
    let player = Player::without_journal(&server, NEVER);
    for delivery in ["auto", "hls", "hls-h264"] {
        let mut question = start_question();
        question["delivery"] = json!(delivery);
        player.run(question).unwrap();
    }
    let requests = server.requests();
    let [auto, hls, h264] = &requests[..] else {
        panic!("{} starts", requests.len());
    };

    let mut expected = body(auto);
    let deliveries = &mut expected["client_playback_context"]["deliveries"];
    assert_eq!(deliveries["hls"]["enabled"], true);
    for other in ["original_http", "progressive"] {
        deliveries[other]["enabled"] = json!(false);
        deliveries[other]["supported_on_device"] = json!(false);
    }
    assert_eq!(body(hls), expected);

    // Without a claim of HEVC anywhere, so that the server makes H.264 of such a film.
    assert!(expected.to_string().contains("hevc"));
    let is_hevc = |claim: &Value| claim == "hevc" || claim["codec"] == "hevc";
    let withdraw = |claims: &mut Value| {
        let claims = claims.as_array_mut().unwrap();
        claims.retain(|claim| !is_hevc(claim));
    };
    for claims in ["codecs_video", "codecs_video_hardware", "video_decode"] {
        withdraw(&mut expected["client_capabilities"][claims]);
    }
    let deliveries = &mut expected["client_playback_context"]["deliveries"];
    for delivery in deliveries.as_object_mut().unwrap().values_mut() {
        withdraw(&mut delivery["video_codecs"]);
    }
    assert_eq!(body(h264), expected);
}

/// The server may have started a play although its answer got lost: only the player may ask again.
#[test]
fn a_start_is_sent_once() {
    let answers: [fn() -> Reply; 3] = [
        || Reply::Drop,
        || Reply::status(503),
        || problem(401, "unauthorized", Value::Null),
    ];
    for answer in answers {
        let server = TestServer::start(move |_| answer());
        let player = Player::without_journal(&server, NEVER);
        assert!(matches!(
            player.run(start_question()),
            Err(SessionError::Api(_))
        ));
        assert_eq!(server.requests().len(), 1);
        assert!(player.renewed.lock().unwrap().is_empty());
    }
}

#[test]
fn a_start_that_plays_nothing_is_an_answer_without_a_play() {
    let mut refused = decision(Value::Null);
    refused["outcome"] = json!("adaptation_unavailable");
    refused["terminal"] = json!({ "message": "No route", "retryable": true });
    let mut nameless = decision(samples::plan("plan-1"));
    nameless["session_id"] = json!(" ");
    for answer in [refused, nameless] {
        let server = TestServer::start(move |_| reply(201, answer.clone()));
        let player = Player::without_journal(&server, NEVER);
        let started = player.run(start_question()).unwrap();
        assert_eq!(started["attempt"], Value::Null);
        assert_eq!(started["asked"], Value::Null);
        assert_ne!(started["decision"]["outcome"], Value::Null);
    }
}

#[test]
fn a_start_without_an_answer_says_so() {
    let server = TestServer::start(|_| Reply::status(200));
    let player = Player::without_journal(&server, NEVER);
    let answer = player.run(start_question()).unwrap_err();
    let expected = "The server returned no playback decision.";
    assert!(matches!(answer, SessionError::Api(ApiError::Invalid(what)) if what == expected));
}

#[test]
fn a_start_that_can_not_be_asked_for_is_not_sent() {
    let server = TestServer::start(|_| reply(201, decision(samples::plan("plan-1"))));
    let player = Player::without_journal(&server, NEVER);
    let mut question = start_question();
    question["arguments"]["file_id"] = json!("");
    assert_eq!(impossible(player.run(question)), "a start needs a file");
    let mut question = start_question();
    question["arguments"]["start_position"] = json!(-1);
    assert!(matches!(player.run(question), Err(SessionError::Position)));
    assert!(server.requests().is_empty());
}

#[test]
fn an_answer_for_a_viewer_who_left_starts_nothing() {
    let server = TestServer::start(|_| {
        std::thread::sleep(Duration::from_millis(100));
        reply(201, decision(samples::plan("plan-1")))
    });
    let player = Player::without_journal(&server, NEVER);
    let start = player.ask(start_question());
    player.change_viewer();
    assert!(matches!(
        player.answer(start),
        Err(SessionError::Api(ApiError::Stopped))
    ));
}

/// The reports' queue is busy with the last play's stop, or with a server that says nothing.
#[test]
fn a_start_does_not_wait_for_the_last_plays_stop() {
    let server = TestServer::start(|request| match request.method.as_str() {
        "DELETE" => {
            std::thread::sleep(Duration::from_millis(600));
            agreeable(request)
        }
        "POST" if request.target.ends_with("/start") => {
            reply(201, decision(samples::plan("plan-1")))
        }
        _ => agreeable(request),
    });
    let folder = Folder::new();
    let player = Player::open(&server, &folder, NEVER);
    player.at("attach", 1.0, false).unwrap();
    let stop = player.ask(place("stop", 2.0, false));
    let asked = std::time::Instant::now();
    player.run(start_question()).unwrap();
    assert!(asked.elapsed() < Duration::from_millis(500));
    player.answer(stop).unwrap();
}
