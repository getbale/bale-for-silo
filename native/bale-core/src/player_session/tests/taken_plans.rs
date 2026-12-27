//! What a play keeps of a new plan it goes on with. The seven places where the player takes one differ, and each has a
//! test of its own here; what the page does with the plan is in the .NET tests (PlayerTakenPlansTests.cs).

use serde_json::{Value, json};

use super::new_plans::*;
use super::player::*;
use super::samples;
use crate::test_http::{Reply, TestServer};

/// A plan whose tracks are left to the start, so that what a play keeps of its tracks shows in the next question.
fn trackless(id: &str) -> Value {
    let mut plan = samples::plan(id);
    plan["selected_tracks"] = Value::Null;
    plan
}

/// Takes the answer to one question, and asks once more, so that what the play kept can be read.
struct Taken {
    /// What C# hears.
    asked: Value,
    /// The question that was answered.
    first: Value,
    /// The one after it.
    next: Value,
}

fn take(kind: &str, more: Value) -> Taken {
    let answers = (1..=2).map(|id| planned(trackless(&format!("plan-{id}"))));
    let server = planning(answers.collect::<Vec<Reply>>());
    let (player, attempt) = play(&server);
    let number = player.ask(wanted(attempt, kind, more));
    player.answer(number).unwrap();
    let asked = taking(&player, attempt, number).unwrap();
    let after = json!({ "audio": null, "subtitle": null });
    player.run(wanted(attempt, "tracks", after)).unwrap();
    let [first, next] = <[Value; 2]>::try_from(sent(&server)).unwrap();
    assert_eq!(next["failed_plan_id"], "plan-1", "the plan always changes");
    Taken { asked, first, next }
}

fn taking(player: &Player, attempt: u64, answer: u64) -> Result<Value, ()> {
    let take = json!({ "ask": "take_plan", "attempt": attempt, "answer": answer });
    player.run(take).map_err(|_| ())
}

impl Taken {
    /// The plan is a new use of its route.
    fn is_new_use(&self) -> bool {
        self.first["plan_attempt_id"] != self.next["plan_attempt_id"]
    }

    fn keeps(&self, field: &str) -> bool {
        self.first[field] == self.next[field]
    }
}

#[test]
fn a_start_has_a_plan_attempt_of_its_own_and_nothing_failed() {
    let mut ids = Vec::new();
    for _ in 0..2 {
        let server = planning(vec![planned(samples::plan("plan-1"))]);
        let (player, attempt) = play(&server);
        player.run(wanted(attempt, "seek", json!({}))).unwrap();
        let sent = &sent(&server)[0];
        assert_eq!(sent["attempted_plan_keys"], json!([]));
        assert_eq!(sent["attempt_count"], 1);
        ids.push(sent["plan_attempt_id"].clone());
    }
    assert_ne!(ids[0], ids[1]);
}

#[test]
fn a_recovery_keeps_what_was_withdrawn_and_the_failed_plan_but_no_tracks() {
    let mut failed = failure();
    failed["route"] = json!({ "console_tone_map": false, "use_ffmpeg": true, "software_video": false,
        "software_audio": false, "video_codec": "hevc", "audio_codec": "aac", "dolby_vision_base_layer": false });
    let taken = take("failure", failed);
    assert!(taken.is_new_use());
    assert_eq!(taken.next["attempted_plan_keys"], json!(["key-of-plan-0"]));
    assert_eq!(taken.next["attempt_count"], 2);
    for field in [
        "client_features",
        "client_capabilities",
        "client_playback_context",
    ] {
        assert!(taken.keeps(field), "{field}");
    }
    assert_eq!(taken.asked["audio_track_index"], Value::Null);
}

#[test]
fn a_recovery_without_hdr_output_offers_none_anymore() {
    let taken = take("hdr_output", json!({}));
    assert!(taken.is_new_use());
    assert_eq!(taken.asked["has_hdr_output"], false);
    assert_eq!(taken.next["attempted_plan_keys"], json!(["key-of-plan-0"]));
    assert!(taken.keeps("client_capabilities"));
}

/// Also when a server that refused a range sends the player to the seek's place itself: that asks as a seek does.
#[test]
fn a_seek_goes_on_with_the_same_use_of_its_route() {
    let taken = take("seek", json!({}));
    assert!(!taken.is_new_use());
    assert_eq!(taken.next["attempted_plan_keys"], json!([]));
    assert_eq!(taken.next["attempt_count"], 1);
    assert_eq!(taken.asked["quality_preference"], "auto");
    assert_eq!(taken.asked["audio_track_index"], Value::Null);
}

/// The player opens the stream anew, or goes on with it: the play keeps the same.
#[test]
fn a_track_change_keeps_its_tracks() {
    let taken = take("tracks", json!({ "audio": 2, "subtitle": 3 }));
    assert!(taken.is_new_use());
    assert_eq!(taken.asked["audio_track_id"], "file:42:audio:2");
    assert_eq!(taken.asked["audio_track_index"], 2);
    assert_eq!(taken.asked["subtitle_track_index"], 3);
    assert!(taken.keeps("selected_tracks"));
    assert_eq!(taken.next["attempted_plan_keys"], json!([]));
}

#[test]
fn an_audio_report_keeps_its_track() {
    let taken = take("audio_report", json!({ "audio": 2 }));
    assert!(taken.is_new_use());
    assert_eq!(taken.asked["audio_track_index"], 2);
    // Only the report itself goes without a limit.
    assert_eq!(taken.next.get("learned_limit"), None);
}

#[test]
fn a_quality_change_keeps_the_quality_alone() {
    let taken = take("quality", json!({ "step": quality_step() }));
    assert!(taken.is_new_use());
    assert_eq!(taken.asked["quality_preference"], "720p");
    assert_eq!(taken.next["quality_preference"], "720p");
    assert_eq!(taken.asked["audio_track_index"], Value::Null);
    // The estimate was this change's.
    assert_eq!(taken.next.get("bandwidth_estimate_kbps"), None);
}

#[test]
fn a_plan_that_is_not_taken_changes_nothing() {
    let answers = vec![planned(trackless("plan-1")), planned(trackless("plan-2"))];
    let server = planning(answers);
    let (player, attempt) = play(&server);
    let tracks = json!({ "audio": 2, "subtitle": null });
    player.run(wanted(attempt, "tracks", tracks)).unwrap();
    player.run(wanted(attempt, "seek", json!({}))).unwrap();
    let sent = sent(&server);
    assert_eq!(sent[1]["failed_plan_id"], "plan-0");
    assert_eq!(sent[1]["plan_attempt_id"], sent[0]["plan_attempt_id"]);
    assert_ne!(sent[1]["selected_tracks"], sent[0]["selected_tracks"]);
}

/// A failure is counted when its question is made: the page recovers once, whatever comes of it.
#[test]
fn a_recovery_counts_although_its_plan_is_not_taken() {
    let answers = vec![
        problem(500, "internal_error", Value::Null),
        planned(samples::plan("plan-1")),
    ];
    let server = planning(answers);
    let (player, attempt) = play(&server);
    assert!(player.run(wanted(attempt, "failure", failure())).is_err());
    player.run(wanted(attempt, "seek", json!({}))).unwrap();
    let sent = sent(&server);
    assert_eq!(sent[0]["attempt_count"], 1);
    assert_eq!(sent[1]["attempt_count"], 2);
    assert_eq!(sent[1]["attempted_plan_keys"], json!([]));
}

#[test]
fn only_the_newest_answer_that_plays_can_be_taken_and_only_once() {
    let mut refused = json!({ "outcome": "adaptation_unavailable", "session_id": "session" });
    refused["terminal"] = json!({ "message": "No route" });
    let answers = vec![
        planned(samples::plan("plan-1")),
        planned(samples::plan("plan-2")),
        reply(200, refused),
    ];
    let server = planning(answers);
    let (player, attempt) = play(&server);
    let ask = || player.ask(wanted(attempt, "seek", json!({})));
    let old = ask();
    player.answer(old).unwrap();
    let new = ask();
    player.answer(new).unwrap();
    assert!(taking(&player, attempt, old).is_err());
    assert!(taking(&player, attempt, new).is_ok());
    assert!(taking(&player, attempt, new).is_err());
    let unplayable = ask();
    player.answer(unplayable).unwrap();
    assert!(taking(&player, attempt, unplayable).is_err());
}

#[test]
fn a_track_that_the_player_switched_itself_is_the_plans() {
    let server = planning(vec![planned(samples::plan("plan-1"))]);
    let (player, attempt) = play(&server);
    let switches = |audio: i32| {
        let ask = json!({ "ask": "switches_audio", "attempt": attempt, "audio": audio });
        player.run(ask).unwrap()
    };
    assert_eq!((switches(1), switches(2)), (json!(false), json!(true)));
    let switched = json!({ "ask": "switched_audio", "attempt": attempt, "audio": 2 });
    let asked = player.run(switched).unwrap();
    assert_eq!(asked["audio_track_id"], "file:42:audio:2");
    assert_eq!((switches(1), switches(2)), (json!(true), json!(false)));
    let nothing = json!({ "ask": "switched_audio", "attempt": attempt, "audio": -1 });
    assert!(player.run(nothing).is_err());
    player.run(wanted(attempt, "seek", json!({}))).unwrap();
    let audio = &sent(&server)[0]["selected_tracks"]["audio"];
    assert_eq!(*audio, json!({ "id": "file:42:audio:2", "index": 2 }));
}

fn figures(plan: &Value) -> Value {
    json!({ "ask": "summary", "plan": plan, "played_ms": 1000, "stall_count": 1, "stall_total_ms": 20,
        "stall_longest_ms": 20, "mode": "always", "action": "none", "delivered_kbps": null,
        "bandwidth_estimate_kbps": null, "throughput_kbps": null })
}

/// By the time its summary goes out the play has another plan.
#[test]
fn a_summary_names_the_plan_as_it_was_and_goes_out_once() {
    let server = TestServer::start(|request| match request.target.as_str() {
        "/api/v2/playback/start" => reply(201, super::starts::decision(samples::plan("plan-0"))),
        "/api/v2/playback/session/replan" => planned(samples::plan("plan-1")),
        _ => Reply::status(204),
    });
    let (player, attempt) = play(&server);
    let remembered = player
        .run(json!({ "ask": "remember_plan", "attempt": attempt }))
        .unwrap();
    assert_eq!(remembered["is_wanted"], true);
    let number = player.ask(wanted(
        attempt,
        "tracks",
        json!({ "audio": 2, "subtitle": null }),
    ));
    player.answer(number).unwrap();
    taking(&player, attempt, number).unwrap();
    player
        .run(json!({ "ask": "forget", "attempt": attempt }))
        .unwrap();

    let summary = figures(&remembered["plan"]);
    assert_eq!(player.run(summary.clone()).unwrap(), true);
    assert!(player.run(summary).is_err());
    let requests = server.requests();
    let told = body(requests.last().unwrap());
    assert_eq!(told["event"], "plan_summary");
    assert_eq!(told["plan_id"], "plan-0");
    assert_eq!(told["plan_attempt_id"], sent(&server)[0]["plan_attempt_id"]);
    assert_eq!(requests.len(), 3);
}

#[test]
fn a_summary_that_the_server_refuses_is_nobodys_failure() {
    let server = TestServer::start(|request| match request.target.as_str() {
        "/api/v2/playback/start" => reply(201, super::starts::decision(samples::plan("plan-0"))),
        _ => problem(422, "validation", Value::Null),
    });
    let (player, attempt) = play(&server);
    let remembered = player
        .run(json!({ "ask": "remember_plan", "attempt": attempt }))
        .unwrap();
    assert_eq!(player.run(figures(&remembered["plan"])).unwrap(), false);
}

/// The player's face shows the plan that plays, not one that the server has only answered.
#[test]
fn what_plays_is_the_plan_that_was_taken() {
    let server = planning(vec![planned(trackless("plan-1"))]);
    let (player, attempt) = play(&server);
    let playing = |player: &Player| {
        let (plan, asked) = player.playing(attempt).unwrap();
        (plan.unwrap(), asked.subtitle_track_index)
    };
    let number = player.ask(wanted(
        attempt,
        "tracks",
        json!({ "audio": null, "subtitle": 3 }),
    ));
    player.answer(number).unwrap();
    let before = playing(&player);
    assert_eq!(before.0, "plan-0");
    taking(&player, attempt, number).unwrap();
    assert_eq!(playing(&player), ("plan-1".to_owned(), Some(3)));

    player
        .run(json!({ "ask": "forget", "attempt": attempt }))
        .unwrap();
    assert!(player.playing(attempt).is_none());
}
