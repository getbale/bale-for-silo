//! What each place does with a new plan (docs/player-flows.md, "Going on with a plan"). The first three columns of that table are
//! the session's, and its own tests have them.

use bale_core::buffering::Mode;
use bale_core::playback_plan::PlaybackDecision;
use serde_json::{Value, json};

use super::bench::{Bench, Says};
use super::plans::{Delivery, Offer, asked};
use crate::player_face::facts::Media;
use crate::player_face::request::{PillAnswer, Request};
use crate::player_flow::adoption::check_playable;
use crate::player_flow::films::FilmNews;
use crate::player_flow::order::{Answer, Event, Started};
use crate::player_flow::{PlayerFlow, Turn};

/// Its quality was lowered, which can still be taken back.
fn lowered(delivery: Delivery) -> Bench {
    let mut bench = Bench::delivering(delivery);
    bench.world.mode = Mode::Always;
    bench.offer.plan = json!({ "available_qualities": [
        { "label": "720p", "bitrate_kbps": 4_000 }, { "label": "480p", "bitrate_kbps": 1_500 }] });
    let mut bench = bench.played();
    bench.pass(1_000);
    bench.offer.plan["effective_recipe"] = json!({ "bitrate_kbps": 4_000 });
    bench.film().now.media = Media::Buffering;
    bench.hear(FilmNews::Runs);
    for waited in 1..=13 {
        if bench.last_film() == 1 {
            bench.film().reads.downloaded = Some(waited * 100_000);
            bench.pass(500);
        }
    }
    assert_eq!(bench.last_film(), 2);
    bench.pass(1_000);
    bench.forget();
    bench
}

fn plan_of_the_controller(bench: &mut Bench) -> String {
    let mut turn = Turn {
        ms: bench.ms,
        is_offline: false,
        world: &mut bench.world,
    };
    let words = PlayerFlow::describe_quality(&mut bench.flow, &mut turn);
    words.lines().nth(1).unwrap_or_default().to_owned()
}

/// The estimate that the controller hears with the plan that `go` asks for, if the viewer takes the lower quality back while
/// the server answers.
fn told(mut bench: Bench, go: fn(&mut Bench)) -> String {
    bench.hold("plan");
    go(&mut bench);
    assert!(bench.is_due("plan"));
    bench.ask(Request::AnswerPill(PillAnswer::Primary));
    // The restored quality waits behind the film that opens now.
    bench.hold("read").let_go("plan");
    let plan = plan_of_the_controller(&mut bench);
    bench.let_go("read");
    plan
}

#[test]
fn a_start_tells_the_controller_what_it_sent() {
    let mut bench = Bench::default();
    let started = Started {
        decision: Offer::default().plan_at(0.0, 0),
        play: Some((1, asked())),
        estimate_kbps: Some(7_000),
        times: String::new(),
    };
    bench.says("start", Says::Answer(Answer::Started(Box::new(started))));
    bench.send(Event::Loaded);
    assert_eq!(
        plan_of_the_controller(&mut bench),
        "Plan: 1 delivered=8000 estimate=7000"
    );
}

#[test]
fn a_recovery_and_other_tracks_keep_the_estimate_that_they_asked_with() {
    let broke = |bench: &mut Bench| bench.hear(FilmNews::Broke);
    let tracks = |bench: &mut Bench| bench.ask(Request::PickAudio(1));
    let wanted = "Plan: 3 delivered=4000 estimate=5600";
    assert_eq!(told(lowered(Delivery::Original), broke), wanted);
    assert_eq!(told(lowered(Delivery::Remux), tracks), wanted);
}

/// The answer to what was asked with an estimate counts as one without.
#[test]
fn a_reanchor_takes_the_estimate_of_after_the_answer_as_it_was() {
    let seek = |bench: &mut Bench| bench.ask(Request::SeekTo(900.0));
    let wanted = "Plan: 3 delivered=4000 estimate=-";
    assert_eq!(told(lowered(Delivery::Remux), seek), wanted);
}

#[test]
fn a_plan_taken_in_place_is_not_told_to_the_controller_as_it_was() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.ask(Request::PickSubtitle(3));
    assert!(bench.did("take plan"));
    assert!(plan_of_the_controller(&mut bench).starts_with("Plan: 1 "));

    let mut bench = Bench::playing(Delivery::Original);
    bench.world.switches_audio = true;
    bench.ask(Request::PickAudio(1));
    bench.pass(5_000);
    bench.assert_order(&["ask plan audio report", "take plan"]);
    assert!(plan_of_the_controller(&mut bench).starts_with("Plan: 1 "));
}

#[test]
fn a_new_film_for_the_same_plan_is_no_new_plan() {
    let mut bench = Bench::playing(Delivery::Hls);
    bench.ask(Request::SeekTo(900.0));
    assert!(bench.did("film 2 open"));
    assert!(plan_of_the_controller(&mut bench).starts_with("Plan: 1 "));
}

#[test]
fn the_subtitles_go_where_another_film_plays_and_their_file_stays_for_a_recovery() {
    for (go, wanted, never) in [
        (
            (|bench| bench.hear(FilmNews::Broke)) as fn(&mut Bench),
            "subtitles DropLayer but file",
            "-",
        ),
        (
            |bench| bench.ask(Request::PickAudio(1)),
            "subtitles DropLayer",
            "subtitles DropLayer but file",
        ),
        // What is drawn stays until the new film says otherwise.
        (
            |bench| bench.ask(Request::SeekTo(900.0)),
            "subtitles CloseMount",
            "subtitles DropLayer",
        ),
    ] {
        let mut bench = Bench::playing(Delivery::Remux);
        go(&mut bench);
        assert!(bench.did(wanted));
        bench.assert_never(never);
    }
}

#[test]
fn only_other_tracks_and_another_quality_take_a_kept_seek() {
    let mut bench = Bench::playing(Delivery::Hls);
    bench.hold("plan").ask(Request::PickAudio(1));
    bench.ask(Request::SeekTo(900.0));
    bench.let_go("plan");
    assert!(bench.did("route 2 at 900"));

    // A recovery goes on where the film was, and drops what was asked for meanwhile.
    let mut bench = Bench::playing(Delivery::Hls);
    bench.hold("plan").hear(FilmNews::Broke);
    bench.ask(Request::SeekTo(900.0));
    bench.let_go("plan");
    assert!(bench.did("route 2 at 10"));
    bench.assert_never("route 3");
}

#[test]
fn the_controls_hear_of_every_plan() {
    for (delivery, go) in [
        (
            Delivery::Original,
            (|bench| bench.hear(FilmNews::Broke)) as fn(&mut Bench),
        ),
        (Delivery::Remux, |bench| bench.ask(Request::SeekTo(900.0))),
        (Delivery::Remux, |bench| bench.ask(Request::PickAudio(1))),
        (Delivery::Original, |bench| {
            bench.ask(Request::PickSubtitle(3))
        }),
    ] {
        let mut bench = Bench::playing(delivery);
        go(&mut bench);
        let taken = bench
            .world
            .trace
            .iter()
            .position(|line| line == "take plan");
        let told = taken.map(|at| bench.world.trace[at + 1].as_str());
        assert_eq!(told, Some("controls TakePlan"), "{delivery:?}");
    }
}

/// Another question meanwhile took the place of this one, or the session is gone.
#[test]
fn an_answer_that_the_session_refuses_is_a_failure() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.world.refuses_plans = true;
    bench.hear(FilmNews::Broke);
    bench.assert_order(&["take plan", "error Playback failed. Please try again."]);
}

#[test]
fn what_can_be_played_and_what_the_viewer_reads_else() {
    let check = |answer: Value| {
        let decision: PlaybackDecision = serde_json::from_value(answer).unwrap();
        check_playable(&decision)
    };
    let refused = |message: Value| {
        check(json!({ "outcome": "adaptation_unavailable", "terminal": { "message": message } }))
    };
    assert_eq!(check_playable(&Offer::default().plan_at(0.0, 0)), Ok(()));
    let none = Err("Playback is unavailable right now.".to_owned());
    assert_eq!(refused(json!(" No room. ")), Err("No room.".to_owned()));
    assert_eq!(refused(json!("  ")), none);
    assert_eq!(refused(Value::Null), none);
    assert_eq!(check(json!({ "outcome": "adaptation_unavailable" })), none);
    let nothing = Err("Playback start returned no session.".to_owned());
    for answer in [
        json!({}),
        json!({ "outcome": "playable" }),
        json!({ "outcome": "playable", "session_id": " ", "playback_plan": {} }),
        json!({ "outcome": "playable", "session_id": "session-1" }),
        json!({ "outcome": "something else", "session_id": "session-1", "playback_plan": {} }),
    ] {
        assert_eq!(check(answer.clone()), nothing, "{answer}");
    }
}
