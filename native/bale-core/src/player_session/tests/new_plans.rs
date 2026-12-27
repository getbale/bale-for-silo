//! The questions for another plan: what each one sends, that it is sent once, and what its answer says.

use std::collections::VecDeque;
use std::sync::Mutex;

use serde_json::{Value, json};

use super::player::*;
use super::samples;
use super::starts::{decision, limits, start_question};
use crate::api::ApiError;
use crate::player_session::error::SessionError;
use crate::test_http::{Reply, TestServer};

/// A server that answers the start with `plan-0` and each new plan with the next answer.
pub fn planning(answers: Vec<Reply>) -> TestServer {
    let answers = Mutex::new(VecDeque::from(answers));
    TestServer::start(move |request| {
        if request.target.ends_with("/start") {
            return reply(201, decision(samples::plan("plan-0")));
        }
        answers
            .lock()
            .unwrap()
            .pop_front()
            .expect("one more answer")
    })
}

pub fn planned(plan: Value) -> Reply {
    reply(200, decision(plan))
}

/// A play of `plan-0`, and its number.
pub fn play(server: &TestServer) -> (Player, u64) {
    let player = Player::without_journal(server, NEVER);
    let started = player.run(start_question()).unwrap();
    let attempt = started["attempt"].as_u64().unwrap();
    (player, attempt)
}

pub fn wanted(attempt: u64, kind: &str, more: Value) -> Value {
    let mut question = json!({ "ask": "new_plan", "attempt": attempt, "kind": kind, "position": 900.5,
        "lowered": null, "limits": limits() });
    for (name, value) in more.as_object().unwrap() {
        question[name] = value.clone();
    }
    question
}

pub fn failure() -> Value {
    json!({ "failure": null, "hresult": -2147467259, "is_decoder": false, "is_network": true, "route": null })
}

pub fn quality_step() -> Value {
    json!({ "operation": "quality_change", "quality_preference": "720p", "bandwidth_estimate_kbps": 4000,
        "bandwidth_estimate_source": "observed_rebuffer", "learned_limit": null, "observed_throughput_kbps": 5000 })
}

/// The bodies of the new plans that were asked for.
pub fn sent(server: &TestServer) -> Vec<Value> {
    let requests = server.requests();
    let asked = requests.iter();
    asked
        .filter(|request| request.target == "/api/v2/playback/session/replan")
        .map(body)
        .collect()
}

#[test]
fn every_kind_of_new_plan_asks_in_its_own_words() {
    let kinds = [
        ("seek", json!({}), "seek_reanchor"),
        (
            "tracks",
            json!({ "audio": 2, "subtitle": -1 }),
            "track_change",
        ),
        ("audio_report", json!({ "audio": 2 }), "track_change"),
        (
            "quality",
            json!({ "step": quality_step() }),
            "quality_change",
        ),
        ("failure", failure(), "failure_recovery"),
        ("hdr_output", json!({}), "failure_recovery"),
    ];
    for (kind, more, operation) in kinds {
        let server = planning(vec![planned(samples::plan("plan-1"))]);
        let (player, attempt) = play(&server);
        let number = player.ask(wanted(attempt, kind, more));
        let answer = player.answer(number).unwrap();
        assert_eq!(answer["number"], number);
        assert_eq!(answer["decision"]["playback_plan"]["plan_id"], "plan-1");
        let sent = &sent(&server)[0];
        assert_eq!(sent["operation"], operation, "{kind}");
        assert_eq!(sent["failed_plan_id"], "plan-0");
        assert_eq!(sent["position_seconds"], 900.5);
        assert_eq!(sent["installation_id"], "installation");
        assert_eq!(answer["attempt_count"], 1);
        assert_eq!(sent["attempt_count"], 1);
    }
}

#[test]
fn what_the_player_says_of_a_failure_comes_before_windows_report() {
    let server = planning(vec![
        planned(samples::plan("plan-1")),
        planned(samples::plan("plan-2")),
    ]);
    let (player, attempt) = play(&server);
    player.run(wanted(attempt, "failure", failure())).unwrap();
    let mut known = failure();
    known["failure"] = json!({ "classification": "transport_stall", "message": "Stalled",
        "audio_decoder_unsupported": false });
    player.run(wanted(attempt, "failure", known)).unwrap();
    let failures: Vec<_> = sent(&server)
        .iter()
        .map(|body| body["failure"].clone())
        .collect();
    assert_eq!(failures[0]["classification"], "http_failure");
    assert_eq!(failures[0]["message"], "MediaFailed 0x80004005");
    assert_eq!(failures[1]["classification"], "transport_stall");
    assert_eq!(failures[1]["message"], "Stalled");
}

/// An audio report applies no limit; everything else keeps the quality that the play was lowered to.
#[test]
fn a_new_plan_keeps_a_lowered_quality() {
    let lowered = json!({ "lowered": quality_step() });
    for (kind, mut more) in [
        ("seek", json!({})),
        ("tracks", json!({ "audio": 2, "subtitle": null })),
        ("failure", failure()),
        ("hdr_output", json!({})),
        ("audio_report", json!({ "audio": 2 })),
    ] {
        more["lowered"] = lowered["lowered"].clone();
        let server = planning(vec![planned(samples::plan("plan-1"))]);
        let (player, attempt) = play(&server);
        player.run(wanted(attempt, kind, more)).unwrap();
        let sent = &sent(&server)[0];
        assert_eq!(sent["quality_preference"], "720p", "{kind}");
        let estimate = if kind == "audio_report" {
            Value::Null
        } else {
            json!(4000)
        };
        assert_eq!(sent["bandwidth_estimate_kbps"], estimate, "{kind}");
        assert_eq!(sent.get("bandwidth_estimate_source"), None, "{kind}");
    }
}

/// The server answers a request id it has seen with what it said then.
#[test]
fn a_question_goes_out_again_word_for_word_only_when_the_player_says_so() {
    let server = planning(vec![Reply::Drop, planned(samples::plan("plan-1"))]);
    let (player, attempt) = play(&server);
    let lost = player.run(wanted(attempt, "failure", failure()));
    assert!(matches!(
        lost,
        Err(SessionError::Api(ApiError::NoAnswer(_)))
    ));
    assert_eq!(sent(&server).len(), 1);

    let again =
        json!({ "ask": "new_plan", "attempt": attempt, "kind": "again", "limits": limits() });
    let number = player.ask(again);
    assert_eq!(player.answer(number).unwrap()["number"], number);
    let sent = sent(&server);
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0], sent[1]);
    player
        .run(json!({ "ask": "take_plan", "attempt": attempt, "answer": number }))
        .unwrap();
}

#[test]
fn a_refused_login_does_not_send_a_new_plan_again() {
    let server = planning(vec![problem(401, "unauthorized", Value::Null)]);
    let (player, attempt) = play(&server);
    let refused = player.run(wanted(attempt, "seek", json!({})));
    assert!(matches!(
        refused,
        Err(SessionError::Api(ApiError::Refused(_)))
    ));
    assert_eq!(sent(&server).len(), 1);
    assert!(player.renewed.lock().unwrap().is_empty());
}

/// Its play is over, and nothing is known of it anymore.
#[test]
fn a_play_that_is_over_asks_for_nothing() {
    let server = planning(Vec::new());
    let (player, attempt) = play(&server);
    player
        .run(json!({ "ask": "forget", "attempt": attempt }))
        .unwrap();
    assert!(player.run(wanted(attempt, "seek", json!({}))).is_err());
    assert!(sent(&server).is_empty());
}

/// A next episode's start doesn't take the last play's features away (the first version kept only the newest).
#[test]
fn each_play_keeps_the_features_it_agreed_on() {
    let server = planning(vec![
        planned(samples::plan("plan-1")),
        planned(samples::plan("plan-1")),
    ]);
    let player = Player::without_journal(&server, NEVER);
    let mut first = start_question();
    first["connection"]["sends_estimates"] = json!(true);
    let first = player.run(first).unwrap()["attempt"].as_u64().unwrap();
    let second = player.run(start_question()).unwrap()["attempt"]
        .as_u64()
        .unwrap();
    for (attempt, names) in [(first, true), (second, false)] {
        player.run(wanted(attempt, "seek", json!({}))).unwrap();
        let features = sent(&server).pop().unwrap()["client_features"].clone();
        let is_named = features
            .as_array()
            .unwrap()
            .contains(&json!("buffering_quality_v1"));
        assert_eq!(is_named, names);
    }
}

#[test]
fn an_answer_says_what_it_changes_about_the_stream() {
    let mut other = samples::plan("plan-1");
    other["stream"]["url"] = json!("/stream/another");
    let mut signed_anew = samples::plan("plan-1");
    signed_anew["stream"]["url"] = json!("/stream/original?st=new");
    for (plan, change) in [(other, json!("stream.url")), (signed_anew, Value::Null)] {
        let server = planning(vec![planned(plan)]);
        let (player, attempt) = play(&server);
        let tracks = json!({ "audio": null, "subtitle": 1 });
        let answer = player.run(wanted(attempt, "tracks", tracks)).unwrap();
        assert_eq!(answer["change"], change);
    }
}

/// The player already plays the reported track, so only a report may come back with other audio in its recipe.
#[test]
fn only_an_audio_report_takes_another_audio_recipe() {
    let mut mixed = samples::plan("plan-1");
    mixed["effective_recipe"] = json!({ "audio_codec": "eac3" });
    let mut playing = samples::plan("plan-0");
    playing["effective_recipe"] = json!({ "audio_codec": "aac" });
    let server = TestServer::start(move |request| match request.target.ends_with("/start") {
        true => reply(201, decision(playing.clone())),
        false => planned(mixed.clone()),
    });
    let (player, attempt) = play(&server);
    let tracks = json!({ "audio": 1, "subtitle": null });
    let picked = player.run(wanted(attempt, "tracks", tracks)).unwrap();
    assert_eq!(picked["change"], "effective_recipe.audio");
    let report = wanted(attempt, "audio_report", json!({ "audio": 1 }));
    assert_eq!(player.run(report).unwrap()["change"], Value::Null);
}

/// FFmpeg must know of pictures in the film as it opens it, and only then.
#[test]
fn an_answer_says_whether_its_subtitle_can_come_to_the_open_stream() {
    let mut in_file = samples::plan("plan-1");
    let render =
        json!({ "mode": "render", "track_id": "track", "embedded": { "stream_index": 3 } });
    in_file["subtitle"] = render;
    let mut windows = in_file.clone();
    windows["subtitle"]["inventory"] = json!([{ "track_id": "track", "codec": "hdmv_pgs_subtitle", "url": "/api/v2/stream/session/subtitles/1.sup" }]);
    for (plan, opens_source) in [
        (samples::plan("plan-1"), false),
        (windows, false),
        (in_file, true),
    ] {
        let server = planning(vec![planned(plan)]);
        let (player, attempt) = play(&server);
        let tracks = json!({ "audio": null, "subtitle": 1 });
        let answer = player.run(wanted(attempt, "tracks", tracks)).unwrap();
        assert_eq!(answer["change"], Value::Null);
        assert_eq!(answer["subtitle_opens_source"], opens_source);
    }
}

#[test]
fn a_seek_uses_only_a_plan_of_the_same_route() {
    let same = samples::plan("plan-0");
    let mut other = same.clone();
    other["effective_media_file_id"] = json!("43");
    for (plan, keeps) in [(other, false), (same, true)] {
        let server = planning(vec![planned(plan)]);
        let (player, attempt) = play(&server);
        let answer = player.run(wanted(attempt, "seek", json!({}))).unwrap();
        assert_eq!(answer["keeps_route"], keeps);
    }
}

#[test]
fn a_position_that_is_no_number_is_the_films_beginning_but_not_for_a_seek() {
    let server = planning(vec![planned(samples::plan("plan-1"))]);
    let (player, attempt) = play(&server);
    let mut nowhere = wanted(attempt, "hdr_output", json!({}));
    nowhere["position"] = Value::Null;
    player.run(nowhere).unwrap();
    assert_eq!(sent(&server)[0]["position_seconds"], 0.0);
    let mut nowhere = wanted(attempt, "seek", json!({}));
    nowhere["position"] = Value::Null;
    assert!(matches!(player.run(nowhere), Err(SessionError::Position)));
    assert_eq!(sent(&server).len(), 1);
}
