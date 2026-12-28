//! A film that shows nothing in time.

use bale_core::buffering::Mode;
use serde_json::json;

use super::bench::{Bench, Says};
use super::plans::{Delivery, unavailable};
use crate::player_face::request::Request;
use crate::player_flow::debug::Hang;
use crate::player_flow::films::{ForwardReads, Reads};
use crate::player_flow::order::Event;

const RAN_OUT: &str = "player: start budget ran out route=ffmpeg-hardware";

/// Its reader never answers.
fn stuck() -> Bench {
    let mut bench = Bench::default();
    bench.hold("read").send(Event::Loaded);
    bench
}

/// The film's bytes come, but far slower than it plays. The debug server's shorter time is over before the wait alone lowers
/// the quality.
fn slow(kind: &'static str) -> Bench {
    let mut bench = Bench::default();
    bench.world.mode = Mode::Always;
    bench.world.switches.start_budget_ms = 14_000;
    bench.offer.plan = json!({ "available_qualities": [
        { "label": "720p", "bitrate_kbps": 4_000 }, { "label": "480p", "bitrate_kbps": 1_500 }] });
    bench.world.hang = Some(Hang::Ready);
    bench.hold(kind).send(Event::Loaded);
    for second in 1..=13 {
        bench.film().reads.downloaded = Some(second * 125_000);
        bench.pass(1_000);
    }
    bench
}

#[test]
fn a_mount_has_45_seconds_from_its_beginning_to_its_picture() {
    let mut bench = stuck();
    bench.pass(44_900);
    bench.assert_never(RAN_OUT);
    bench.pass(100);
    bench.assert_order(&[
        "player: start budget ran out route=ffmpeg-hardware opened=False mounting=True",
        "film 1 interrupt",
        "player: open type=TaskCanceledException hr=0x8013153B",
        "player: failed hr=0x8013153B",
        "ask plan failure 0 noPlayableTrackWithinBudget",
    ]);
}

#[test]
fn a_replacement_has_its_own_budget() {
    let mut bench = Bench::playing(Delivery::Remux);
    bench.pass(60_000);
    bench.world.hang = Some(Hang::Ready);
    bench.ask(Request::SeekTo(900.0));
    bench.pass(44_900);
    bench.assert_never(RAN_OUT);
    bench.pass(200);
    assert!(
        bench.did("player: start budget ran out route=ffmpeg-hardware opened=False mounting=False")
    );
    assert!(bench.did("ask plan failure"));
}

#[test]
fn a_film_that_opened_and_shows_nothing_has_failed_too() {
    let mut bench = Bench::default();
    bench.world.obeys = false;
    bench.send(Event::Loaded);
    bench.pass(45_100);
    bench.assert_order(&[
        "player: opened",
        "player: start budget ran out route=ffmpeg-hardware opened=True mounting=False",
        "player: failed hr=0x00000000",
        "ask plan failure 0 noPlayableTrackWithinBudget",
    ]);
}

/// An outage never ends a playback by itself.
#[test]
fn the_time_without_a_network_does_not_count() {
    let mut bench = stuck();
    bench.pass(20_000);
    bench.is_offline = true;
    bench.pass(60_000);
    bench.assert_never(RAN_OUT);
    bench.is_offline = false;
    bench.pass(24_800);
    bench.assert_never(RAN_OUT);
    bench.pass(400);
    assert!(bench.did(RAN_OUT));
}

/// Another flow decides what replaces the film. The film's own opening holds up nothing.
#[test]
fn a_budget_waits_for_another_flow() {
    let mut bench = Bench::default();
    bench.world.obeys = false;
    bench.send(Event::Loaded);
    bench.hold("plan").ask(Request::PickAudio(1));
    bench.pass(14_900);
    bench.ask(Request::PickAudio(1));
    bench.pass(20_000);
    bench.assert_never(RAN_OUT);
    bench.ask(Request::PickAudio(1));
    bench.pass(14_000);
    bench.assert_never(RAN_OUT);
    bench.pass(1_100);
    assert!(bench.did(RAN_OUT));
}

#[test]
fn the_quality_is_lowered_where_the_line_can_be_the_reason() {
    let mut bench = slow("plan");
    bench.pass(1_100);
    bench.assert_order(&[
        RAN_OUT,
        "player: buffering replan lower estimate=5600 source=observed_rebuffer observed=1000",
        "ask plan quality 0",
        "player: start budget: lowering instead of failure recovery",
    ]);
    bench.assert_never("player: failed");
    bench.let_go("plan");
    bench.assert_order(&["take plan", "film 2 open", "player: opened"]);
    bench.pass(1_000);
    bench.assert_never("player: failed");
}

#[test]
fn a_lowering_that_comes_to_nothing_hands_the_failure_back() {
    let mut bench = slow("plan");
    bench.says("plan", Says::Decides(unavailable("No.")));
    bench.pass(1_100);
    bench.let_go("plan");
    bench.assert_order(&[
        "player: buffering replan refused; playback continues unchanged",
        "player: start budget lowering not adopted; failure recovery",
        "player: failed hr=0x00000000",
        "ask plan failure 0 noPlayableTrackWithinBudget",
    ]);
}

/// The opening that is called off leaves the recovery to the lowering, which waits for its turn.
#[test]
fn a_lowering_replaces_an_opening_that_is_still_at_work() {
    let mut bench = slow("open");
    bench.pass(1_100);
    bench.assert_order(&[
        "player: start budget ran out route=ffmpeg-hardware opened=False mounting=True",
        "film 1 interrupt",
        "player: start budget: lowering instead of failure recovery",
        "player: open type=TaskCanceledException",
        "player: failed open left to the start budget's lowering",
        "ask plan quality 0",
    ]);
}

/// Before the clock's time is up: nothing in it will ever start.
#[test]
fn a_stream_with_nothing_in_it_ends() {
    let mut bench = Bench::delivering(Delivery::Hls);
    bench.world.obeys = false;
    bench.send(Event::Loaded);
    bench.film().reads = Reads {
        forward: Some(ForwardReads {
            is_complete: true,
            has_no_media: true,
            ..ForwardReads::default()
        }),
        ..Reads::default()
    };
    bench.pass(100);
    bench.assert_order(&[
        "player: HLS mount opened past the media's end",
        "controls FilmEnds",
    ]);
    bench.assert_never("error");
}

#[test]
fn a_debug_build_can_hang_an_opening_and_shorten_the_budget() {
    let mut bench = Bench::default();
    bench.world.hang = Some(Hang::Open);
    bench.world.switches.start_budget_ms = 2_000;
    bench.send(Event::Loaded);
    assert!(bench.did("player: debug start-budget hang: open waits"));
    assert_eq!(
        bench.flow.describe_start_budget(bench.ms),
        "mount: remaining=2000 ms started=False ran_out=False mounting=True\n"
    );
    bench.pass(2_000);
    bench.assert_order(&[RAN_OUT, "ask plan failure 0 noPlayableTrackWithinBudget"]);

    let mut bench = Bench::default();
    assert_eq!(bench.flow.describe_start_budget(bench.ms), "mount: none\n");
    bench.world.hang = Some(Hang::Ready);
    bench.send(Event::Loaded);
    assert!(bench.did("player: debug start-budget hang: MediaOpened ignored"));
}

#[test]
fn a_lowering_for_a_start_can_be_left_at_every_step() {
    let go = |bench: &mut Bench| bench.pass(1_100);
    Bench::leave_at_every_step(&["plan"], || slow("plan"), go);
}
