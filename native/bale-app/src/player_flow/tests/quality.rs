//! Lowering the quality when the film keeps waiting, and restoring it.

use bale_core::buffering::Mode;
use serde_json::json;

use super::bench::{Bench, Says};
use super::plans::{self, Delivery, unavailable};
use crate::player_face::facts::Media;
use crate::player_face::request::{PillAnswer, Request};
use crate::player_flow::debug::Command;
use crate::player_flow::errors::Trouble;
use crate::player_flow::films::FilmNews;
use crate::player_flow::order::{Event, Question};
use crate::player_flow::quality::quality_plan;

fn offline() -> Trouble {
    Trouble {
        is_network: true,
        ..Trouble::new("HttpRequestException", 0x8013_1500_u32.cast_signed())
    }
}

/// A film that plays, and whose quality can be lowered twice.
fn with_rungs(delivery: Delivery, mode: Mode) -> Bench {
    let mut bench = Bench::delivering(delivery);
    bench.world.mode = mode;
    bench.offer.plan = json!({ "available_qualities": [
        { "label": "720p", "bitrate_kbps": 4_000 }, { "label": "480p", "bitrate_kbps": 1_500 }] });
    let mut bench = bench.played();
    bench.pass(1_000);
    bench.forget();
    // The next plans are the lower ones.
    bench.offer.plan["effective_recipe"] = json!({ "bitrate_kbps": 4_000 });
    bench
}

fn playing() -> Bench {
    with_rungs(Delivery::Remux, Mode::Always)
}

/// The film waits for its bytes for this long. They come, but slowly: none at all would be an outage.
fn waits(bench: &mut Bench, ms: i64) {
    let waiting = bench.last_film();
    bench.film().now.media = Media::Buffering;
    bench.hear(FilmNews::Runs);
    for _ in 0..ms / 500 {
        if bench.last_film() != waiting {
            return;
        }
        let film = bench.film();
        film.reads.downloaded = Some(film.reads.downloaded.unwrap_or(0) + 100_000);
        bench.pass(500);
    }
}

fn stalls(bench: &mut Bench) {
    waits(bench, 6_500);
}

#[test]
fn a_long_wait_lowers_the_quality() {
    let mut bench = playing();
    stalls(&mut bench);
    bench.assert_order(&[
        "player: buffering replan lower estimate=5600",
        "ask plan quality 11 Some(5600)",
        "player: buffering replan outcome=playable",
        "film 1 pause",
        "film 1 close",
        "take plan",
        "controls TakePlan",
        "player: plan summary played=",
        "film 2 open from 8",
        "player: opened",
        "film 2 play",
    ]);
    // The start of the new plan is no wait.
    bench.forget();
    bench.pass(9_000);
    bench.assert_never("player: buffering");
}

#[test]
fn the_quality_stays_where_it_may_not_be_lowered() {
    let mut bench = with_rungs(Delivery::Remux, Mode::Never);
    waits(&mut bench, 30_000);
    bench.assert_never("ask plan");
}

#[test]
fn the_viewer_is_asked_first_if_the_setting_says_so() {
    let mut bench = with_rungs(Delivery::Remux, Mode::Ask);
    stalls(&mut bench);
    bench.assert_never("ask plan");
    bench.ask(Request::AnswerPill(PillAnswer::Primary));
    bench.assert_order(&[
        "player: buffering replan lower",
        "ask plan quality 11",
        "film 2 open",
    ]);

    let mut bench = with_rungs(Delivery::Remux, Mode::Ask);
    stalls(&mut bench);
    bench.ask(Request::AnswerPill(PillAnswer::Keep));
    waits(&mut bench, 30_000);
    bench.assert_never("ask plan");
}

#[test]
fn a_lowering_can_be_taken_back() {
    let mut bench = playing();
    stalls(&mut bench);
    bench.forget();
    bench.ask(Request::AnswerPill(PillAnswer::Primary));
    bench.assert_order(&[
        "player: buffering replan restore estimate=- source=- observed=-",
        "ask plan quality",
        "film 2 close",
        "film 3 open",
    ]);
}

/// The controller tries again later.
#[test]
fn a_lowering_never_waits_behind_another_flow() {
    let mut bench = playing();
    bench.hold("plan").ask(Request::PickAudio(1));
    stalls(&mut bench);
    bench.assert_order(&["ask plan tracks", "player: buffering replan busy"]);
    bench.assert_never("ask plan quality");
}

#[test]
fn restoring_waits_its_turn() {
    let mut bench = playing();
    stalls(&mut bench);
    bench.pass(3_000);
    bench.forget();
    bench.hold("plan").ask(Request::PickAudio(1));
    bench.ask(Request::AnswerPill(PillAnswer::Primary));
    bench.assert_never("player: buffering replan");
    bench.let_go("plan");
    bench.assert_order(&[
        "ask plan tracks",
        "film 3 open",
        "player: buffering replan restore",
        "film 4 open",
    ]);
}

#[test]
fn every_later_plan_goes_on_asking_for_the_lower_quality() {
    let mut bench = playing();
    stalls(&mut bench);
    bench.forget();
    bench.ask(Request::SeekTo(900.0));
    bench.ask(Request::PickAudio(1));
    bench.hear(FilmNews::Broke);
    let asked: Vec<_> = bench
        .asked()
        .into_iter()
        .filter(|a| a.starts_with("plan"))
        .collect();
    assert!(asked.len() >= 3, "{asked:?}");
    assert!(
        asked.iter().all(|a| a.ends_with("lowered 5600")),
        "{asked:?}"
    );
}

#[test]
fn a_question_without_an_answer_is_asked_once_more() {
    let mut bench = playing();
    bench.fails("plan", offline());
    stalls(&mut bench);
    bench.assert_order(&[
        "ask plan quality",
        "player: buffering replan got no response; resending",
        "ask plan again",
        "film 2 open",
    ]);

    let mut bench = playing();
    bench.hold("plan");
    stalls(&mut bench);
    bench.pass(15_000);
    bench.assert_order(&[
        "call off",
        "player: buffering replan got no response; resending",
    ]);
    bench.pass(15_000);
    assert!(bench.did("player: buffering replan type=TaskCanceledException"));
    bench.assert_never("film 1 pause");
    bench.assert_never("error");
}

#[test]
fn a_lowering_that_comes_to_nothing_leaves_the_film_alone() {
    let refused = "player: buffering replan refused; playback continues unchanged";
    for (says, line) in [
        (Says::Decides(unavailable("No.")), refused),
        (
            Says::Answer(crate::player_flow::order::Answer::Failed(Trouble::new(
                "IOException",
                5,
            ))),
            "player: buffering replan type=IOException",
        ),
    ] {
        let mut bench = playing();
        bench.says("plan", says);
        stalls(&mut bench);
        assert!(bench.did(line), "{:#?}", bench.world.trace);
        bench.assert_never("film 1 pause");
        bench.assert_never("take plan");
        bench.assert_never("player: failed");
    }
}

/// Nothing stops the session that nobody plays.
#[test]
fn a_lowering_in_another_session_is_refused_as_it_was() {
    let mut bench = playing();
    bench.says("plan", Says::OtherSession);
    stalls(&mut bench);
    bench.assert_order(&["player: buffering replan refused; playback continues unchanged"]);
    bench.assert_never("ask stop");
    bench.assert_never("ask attach");
}

#[test]
fn a_lower_plan_that_does_not_open_is_recovered_from() {
    let mut bench = playing();
    bench.refuses(
        "open",
        bale_core::film_order::Failure::Engine { hresult: 5 },
        false,
    );
    stalls(&mut bench);
    bench.assert_order(&[
        "take plan",
        "player: engine could not open this stream",
        "player: failed",
        "ask plan failure 8",
    ]);
}

#[test]
fn a_change_of_quality_can_be_left_at_every_step() {
    Bench::leave_at_every_step(&["plan", "close", "read", "open"], playing, stalls);
}

#[test]
fn a_film_that_fails_meanwhile_is_recovered_from_after_the_refusal() {
    let mut bench = playing();
    bench.hold("plan");
    stalls(&mut bench);
    bench.hear(FilmNews::Broke);
    bench.assert_never("player: failed");
    bench.let_go("plan");
    bench.assert_order(&[
        "player: buffering replan refused; playback continues unchanged",
        "player: failed",
        "ask plan failure 11",
        "film 2 open",
    ]);
}

#[test]
fn a_seek_during_the_change_is_the_new_films_place() {
    let mut bench = playing();
    bench.hold("plan");
    stalls(&mut bench);
    bench.ask(Request::SeekTo(900.0));
    bench.let_go("plan");
    bench.assert_order(&[
        "player: buffering replan outcome=playable",
        "take plan",
        "ask plan seek 900",
    ]);
    bench.assert_never("ask plan seek 11");

    let mut bench = with_rungs(Delivery::Hls, Mode::Always);
    bench.hold("plan");
    stalls(&mut bench);
    bench.ask(Request::SeekTo(900.0));
    bench.let_go("plan");
    bench.assert_order(&["take plan", "route 2 at 900"]);
    bench.assert_never("ask plan seek");
}

#[test]
fn a_plans_summary_goes_out_once() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.send(Event::Back);
    let sent = bench.asked().iter().filter(|a| **a == "summary").count();
    assert_eq!(sent, 1);
    let line = "player: plan summary played=9900 stalls=0 stall_ms=0 longest=0 action=none throughput=- sent=yes";
    assert!(bench.did(line), "{:#?}", bench.log());

    let mut bench = Bench::playing(Delivery::Original);
    bench.world.wants_summaries = false;
    bench.send(Event::Back);
    // The answer is the first plan's: the server takes one.
    assert!(bench.did("player: plan summary"));
}

/// Nobody waits for a summary, but it isn't left on its way for ever either.
#[test]
fn a_summary_has_five_seconds() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.hold("summary").send(Event::Back);
    assert!(bench.did("LeaveWindow"));
    bench.forget();
    bench.pass(5_000);
    assert!(bench.did("call off"));
}

#[test]
fn a_reading_from_another_network_is_no_evidence() {
    let mut bench = playing();
    bench.film().reads.downloaded = Some(1);
    bench.pass(1_000);
    bench.world.network_changes += 1;
    bench.forget();
    bench.send(Event::Back);
    assert!(bench.did("player: plan summary"));
    let summary = bench
        .log()
        .into_iter()
        .find(|l| l.starts_with("player: plan summary"));
    assert!(summary.is_some_and(|line| line.contains("throughput=-")));
}

#[test]
fn a_display_of_the_menus_outranks_the_pill() {
    let mut bench = with_rungs(Delivery::Remux, Mode::Ask);
    stalls(&mut bench);
    let mut turn = crate::player_flow::Turn {
        ms: bench.ms,
        is_offline: false,
        world: &mut bench.world,
    };
    let words = bench.flow.describe_quality(&mut turn);
    assert!(words.contains("Pill: Prompt"), "{words}");
    assert!(
        words.starts_with("Mode: ask\nPlan: 1 delivered=8000 estimate=-\n"),
        "{words}"
    );
}

#[test]
fn the_debug_server_can_pretend_a_wait() {
    let mut bench = Bench::default();
    bench.debug(Command::Stall(8_000));
    assert!(bench.did("reply 409 Conflict no playing plan"));

    let mut bench = playing();
    bench.debug(Command::Stall(8_000));
    bench.assert_order(&[
        "player: debug buffering stall ms=8000",
        "reply 200 OK stall injected for 8000 ms\nMode: always\n",
    ]);
    // What follows from it is real.
    bench.pass(6_100);
    assert!(bench.did("ask plan quality"));
}

#[test]
fn a_quality_belongs_to_its_attempt() {
    let mut bench = playing();
    stalls(&mut bench);
    bench.end_session(None);
    bench.pass(1_000);
    bench.forget();
    bench.ask(Request::SeekTo(900.0));
    assert_eq!(bench.asked()[0], "plan seek 900");
    assert_eq!(plans::LENGTH, 3_600.0);
}

/// A plan taken into the open film is no new plan for the controller: the summary comes with the plan after it.
#[test]
fn a_plan_taken_in_place_is_none_for_the_controller_as_it_was() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.ask(Request::PickSubtitle(3));
    assert!(bench.did("take plan"));
    bench.assert_never("player: plan summary");
    let is_summary = |due: &super::pretended::Due| {
        let super::pretended::Due::Question(_, question) = due else {
            return false;
        };
        matches!(**question, Question::Summary(_))
    };
    assert!(!bench.world.due.iter().any(is_summary));
}

#[test]
fn the_controller_reads_a_plans_rate_its_rungs_and_its_warning() {
    let reads = |plan: serde_json::Value, asked: &str, features: &[&str]| {
        let plan = serde_json::from_value(plan).unwrap();
        let features: Vec<String> = features.iter().map(|&f| f.to_owned()).collect();
        quality_plan(&plan, asked, &features)
    };
    let full = json!({ "source": { "bitrate_kbps": 63_000 }, "effective_recipe": { "bitrate_kbps": 9_800 },
        "active_quality": "1080p-high",
        "available_qualities": [
            { "label": "original", "bitrate_kbps": 63_000 }, { "label": "1080p-high", "bitrate_kbps": 10_000 },
            { "label": "broken" }, { "label": "720p-high", "bitrate_kbps": 4_000 }],
        "degradation_warnings": [{ "code": "quality_reduction_unavailable" }] });
    let plan = reads(full, "auto", &["plan_active_quality_v1"]);
    assert_eq!(plan.delivered_kbps, Some(9_800));
    assert!(plan.is_auto() && plan.quality_reduction_unavailable);
    let rungs: Vec<&str> = (plan.available_qualities.iter())
        .map(|rung| rung.label.as_str())
        .collect();
    assert_eq!(rungs, ["original", "1080p-high", "720p-high"]);
    assert_eq!(plan.active_quality.as_deref(), Some("1080p-high"));

    // A server that doesn't report its quality means nothing by the field. The original plays where nothing is made of it.
    let bare = json!({ "source": { "bitrate_kbps": 63_000 }, "active_quality": "x" });
    let plan = reads(bare, "", &[]);
    assert_eq!(
        (plan.active_quality, plan.delivered_kbps),
        (None, Some(63_000))
    );
    assert_eq!(plan.quality, "auto");
    assert!(plan.available_qualities.is_empty());
    assert_eq!(reads(json!({}), "auto", &[]).delivered_kbps, None);
}
