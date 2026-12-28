//! From the page on screen to the first picture.

use bale_core::film_order::Failure;
use serde_json::json;

use super::bench::{Bench, Says};
use super::plans::{self, Delivery, unavailable};
use crate::player_face::request::Request;
use crate::player_flow::PlayerFlow;
use crate::player_flow::errors::Trouble;
use crate::player_flow::order::{Answer, Event, Leave};

const UNREACHABLE: &str = "error Can't reach server — check your connection.";
const TRY_AGAIN: &str = "error Failed to start playback: Please try again.";

fn offline() -> Trouble {
    Trouble {
        is_network: true,
        ..Trouble::new("HttpRequestException", 0x8013_1500_u32.cast_signed())
    }
}

#[test]
fn a_film_starts_in_this_order() {
    let mut bench = Bench::default();
    bench.send(Event::Loaded);
    bench.pass(1_100);
    bench.assert_order(&[
        "BeginHeadStart(1)",
        "take resources",
        "take gc",
        "ask settled",
        "display on",
        "media starts",
        "BeginAttempt(1)",
        "subtitles BeginPlay",
        "controls BeginAttempt 1",
        "ask look",
        "ask prepare",
        "ask claims",
        "ask start",
        "controls TakePlan",
        "ask attach session-1 0",
        "ask watch",
        "film 1 read 0",
        "ask restore",
        "subtitles Clear",
        "route 1 at 0",
        "subtitles Start",
        "subtitles OpenCaptions",
        "film 1 open",
        "subtitles Opened",
        "film 1 play",
        "controls FilmBegan",
        "note 1",
    ]);
    assert_eq!(
        bench.log(),
        [
            "player: start | prepare=0ms",
            "player: room | fade=0ms release=0ms",
            "player: admitted | capabilities=0ms (early=no) start=0ms",
            "player: start timeline request= source=0 player=0 offset=0",
            "player: plan delivery=original_http reason=fits effective=42",
            "player: playable delivery=original_http",
            "player: opened",
        ]
    );
}

#[test]
fn nothing_starts_once_the_page_was_left() {
    let mut bench = Bench::default();
    bench.send(Event::Suspend(Leave::Suspended));
    bench.send(Event::Loaded);
    assert_eq!(bench.asked(), ["restore", "restore"]);
}

#[test]
fn a_resumed_film_goes_a_step_back_and_may_open_beside_its_place() {
    let mut bench = Bench::of(plans::title(Some(500.0)), plans::request());
    bench.send(Event::Loaded);
    bench.assert_order(&["ask start 493", "film 1 read 493", "route 1 at 493 resumes"]);
}

#[test]
fn a_film_near_its_beginning_resumes_where_it_was() {
    let mut bench = Bench::of(plans::title(Some(29.0)), plans::request());
    bench.send(Event::Loaded);
    bench.assert_order(&["ask start 29", "route 1 at 29"]);
    bench.assert_never("route 1 at 29 resumes");
}

#[test]
fn play_from_the_beginning_leaves_the_stored_place() {
    let mut request = plans::request();
    request.place = Some(0.0);
    let mut bench = Bench::of(plans::title(Some(500.0)), request);
    bench.send(Event::Loaded);
    bench.assert_order(&["ask start 0", "film 1 read 0"]);
}

/// A film that is left during its start would else move a step back with every such visit.
#[test]
fn the_server_hears_no_place_before_the_first_picture() {
    let mut bench = Bench::of(plans::title(Some(500.0)), plans::request());
    bench.hold("open").send(Event::Loaded);
    bench.send(Event::Back);
    bench.assert_order(&["ask attach session-1 0", "ask stop session-1 0"]);

    let mut bench = Bench::of(plans::title(Some(500.0)), plans::request());
    bench.play_on();
    bench.send(Event::Back);
    bench.assert_order(&["ask stop session-1 503"]);
}

/// Its reader begins while the page behind still fades out.
#[test]
fn an_original_is_opened_before_there_is_room_for_it() {
    let mut bench = Bench::default();
    bench.hold("settled").send(Event::Loaded);
    assert!(bench.did("film 1 read 0"));
    bench.assert_never("route");
    bench.pass(200);
    bench.let_go("settled");
    bench.assert_order(&["player: room | fade=200ms release=0ms", "film 1 open"]);
    assert_eq!(bench.last_film(), 1);
}

#[test]
fn a_remux_and_hls_open_with_their_mount() {
    for delivery in [Delivery::Remux, Delivery::Hls] {
        let mut bench = Bench::delivering(delivery);
        bench.hold("settled").send(Event::Loaded);
        bench.assert_never("film");
        bench.let_go("settled");
        bench.assert_order(&["route 1", "film 1 read", "film 1 open"]);
    }
}

#[test]
fn the_films_memory_is_waited_for_and_no_longer_than_the_owner_waits() {
    let mut bench = Bench::default();
    bench.hold("memory").send(Event::Loaded);
    bench.says("memory", Says::Answer(Answer::Is(false)));
    bench.pass(3_000);
    bench.assert_never("route");
    bench.let_go("memory");
    bench.assert_order(&[
        "player: previous playback memory release still running",
        "player: room | fade=0ms release=3000ms",
        "route 1",
    ]);
}

#[test]
fn nobody_is_signed_in() {
    let request = plans::request();
    let mut bench = Bench::default();
    bench.flow = PlayerFlow::new(plans::title(None), None, request, 0);
    bench.send(Event::Loaded);
    bench.assert_order(&["error Failed to start playback: No active playback viewer."]);
    bench.assert_never("ask prepare");
    bench.assert_never("BeginHeadStart");
}

#[test]
fn a_server_that_refuses_says_why() {
    let mut bench = Bench::default();
    bench.says("start", Says::Decides(unavailable("Too many streams.")));
    bench.send(Event::Loaded);
    bench.assert_order(&["display off", "error Too many streams."]);
    bench.assert_never("ask attach");

    let mut bench = Bench::default();
    bench.says("start", Says::Decides(unavailable("  ")));
    bench.send(Event::Loaded);
    assert!(bench.did("error Playback is unavailable right now."));
}

#[test]
fn a_playable_answer_without_a_session_is_an_error() {
    let mut bench = Bench::default();
    let mut decision = bench.offer.plan_at(0.0, 0);
    decision.session_id = Some(" ".to_owned());
    bench.says("start", Says::Decides(Box::new(decision)));
    bench.send(Event::Loaded);
    assert!(bench.did("error Playback start returned no session."));
}

#[test]
fn each_question_of_a_start_can_fail() {
    for (question, line) in [
        ("prepare", "player: start type="),
        ("claims", "player: start type="),
        ("start", "player: start type="),
        ("attach", "player: start type="),
    ] {
        for (trouble, says) in [
            (offline(), UNREACHABLE),
            (Trouble::cancelled(), UNREACHABLE),
            (Trouble::impossible("No."), TRY_AGAIN),
        ] {
            let mut bench = Bench::default();
            bench.fails(question, trouble);
            bench.send(Event::Loaded);
            bench.assert_order(&[line, says]);
            bench.assert_never("route");
        }
    }
}

#[test]
fn how_long_the_preparation_took_is_said_also_when_it_fails() {
    let mut bench = Bench::default();
    bench.hold("prepare").send(Event::Loaded);
    bench.fails("prepare", offline());
    bench.pass(400);
    bench.let_go("prepare");
    bench.assert_order(&["player: start | prepare=400ms", "player: start type="]);
}

#[test]
fn a_start_can_be_left_at_every_step() {
    let steps = [
        "settled", "memory", "look", "prepare", "claims", "start", "attach", "read", "open",
        "restore",
    ];
    Bench::leave_at_every_step(&steps, Bench::default, |bench| bench.send(Event::Loaded));
}

#[test]
fn a_start_that_is_left_before_the_server_answers_has_no_session_to_stop() {
    for step in ["prepare", "claims"] {
        let mut bench = Bench::default();
        bench.hold(step).send(Event::Loaded);
        bench.send(Event::Back);
        bench.let_go(step);
        bench.assert_never("ask start");
        bench.assert_never("ask stop");
    }
}

/// The server made it for a start that nobody waits for any more.
#[test]
fn a_session_that_comes_too_late_is_stopped() {
    let mut bench = Bench::default();
    bench.hold("start").send(Event::Loaded);
    bench.send(Event::Back);
    bench.forget();
    bench.let_go("start");
    assert_eq!(bench.asked(), ["attach session-1 0", "stop session-1 0"]);
    assert_eq!(bench.session().stops, 1);
}

/// Only an attached session is stopped for certain: so it is attached before anybody looks whether the viewer left.
#[test]
fn a_session_is_attached_even_if_back_came_with_it() {
    let mut bench = Bench::default();
    bench.hold("attach").send(Event::Loaded);
    bench.send(Event::Back);
    bench.assert_never("ask stop");
    bench.let_go("attach");
    bench.assert_order(&["ask attach session-1 0", "ask stop session-1 0"]);
    bench.assert_never("route");
}

#[test]
fn a_film_that_does_not_open_is_recovered_from_in_the_same_start() {
    let mut bench = Bench::default();
    bench.refuses(
        "read",
        Failure::refused(0x8007_0002_u32.cast_signed()),
        false,
    );
    bench.send(Event::Loaded);
    bench.assert_order(&[
        "player: open type=FilmFailedException hr=0x80070002",
        "player: failed hr=0x80070002",
        "film 1 close",
        "ask plan failure 0 -",
        "film 2 open",
        "player: opened",
    ]);
}

#[test]
fn a_plan_without_a_stream_is_a_failed_film() {
    let mut bench = Bench::default();
    bench.offer.plan = json!({ "stream": { "url": "https://elsewhere.test/film" } });
    bench.send(Event::Loaded);
    let line = "player: open type=InvalidDataException hr=0x80131501 \
        reason=\"The playback plan has no playable stream.\"";
    bench.assert_order(&[
        line,
        "ask plan failure",
        "error Playback failed. Please try again.",
    ]);
}

#[test]
fn a_second_start_while_one_runs_is_none() {
    let mut bench = Bench::default();
    bench.hold("start").send(Event::Loaded);
    bench.ask(Request::Retry);
    bench.let_go("start");
    assert_eq!(bench.asked().iter().filter(|a| **a == "start").count(), 1);
}

#[test]
fn the_head_start_of_the_page_before_is_used_once() {
    let mut request = plans::request();
    request.head_start = Some(7);
    let mut bench = Bench::of(plans::title(None), request);
    bench.fails("start", offline());
    bench.send(Event::Loaded);
    bench.assert_never("BeginHeadStart");
    // Whatever becomes of a start, nothing is asked for it afterwards.
    assert!(bench.world.called_off.contains(&7));
    bench.ask(Request::Retry);
    bench.assert_order(&[UNREACHABLE, "BeginHeadStart(", "HideError", "ask start"]);
}

#[test]
fn a_retry_goes_on_exactly_where_the_film_failed() {
    let mut bench = Bench::of(plans::title(Some(500.0)), plans::request()).played();
    bench.fails("plan", offline());
    bench.hear(crate::player_flow::films::FilmNews::Broke);
    assert!(bench.did("error Playback failed. Please try again."));
    bench.forget();
    bench.ask(Request::Retry);
    bench.pass(200);
    bench.assert_order(&[
        "ask start 503",
        "ask attach session-2 503",
        "player: opened",
    ]);
    // The start screen is the visit's, not the attempt's.
    bench.assert_never("controls FilmBegan");
}

#[test]
fn a_retry_without_a_picture_starts_as_before() {
    let mut bench = Bench::of(plans::title(Some(500.0)), plans::request());
    bench.fails("start", offline());
    bench.send(Event::Loaded);
    bench.forget();
    bench.ask(Request::Retry);
    bench.assert_order(&["ask start 493", "ask attach session-1 0"]);
}

/// Text rarely waits for it, and never a film.
#[test]
fn the_look_of_the_subtitles_is_read_beside_the_plan() {
    let mut bench = Bench::default();
    bench.hold("look").send(Event::Loaded);
    assert!(bench.did("player: opened"));
    bench.assert_never("subtitles Style");
    bench.fails("look", offline());
    bench.let_go("look");
    bench.assert_order(&["player: subtitle appearance read type=", "subtitles Style"]);
}
