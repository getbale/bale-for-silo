//! Seeks that never land.

use super::bench::Bench;
use super::plans::Delivery;
use crate::player_face::facts::Media;
use crate::player_face::request::Request;
use crate::player_flow::films::FilmNews;
use crate::player_flow::order::Event;

const STUCK: &str =
    "player: seek did not land; remounting the same plan at the target route=ffmpeg-hardware";

fn stuck(place: f64) -> Bench {
    let mut bench = Bench::playing(Delivery::Original);
    seek_in_vain(&mut bench, place);
    bench
}

/// The debug server's own way: the seek never reaches the film.
fn seek_in_vain(bench: &mut Bench, place: f64) {
    bench.world.seek_hangs = true;
    bench.ask(Request::SeekTo(place));
}

#[test]
fn a_seek_that_does_not_land_opens_the_plan_at_its_place() {
    let mut bench = stuck(900.0);
    bench.assert_never("film 1 seek");
    assert!(bench.did("player: debug seek-watchdog hang: this seek never reaches the source"));
    bench.pass(14_900);
    bench.assert_never(STUCK);
    bench.pass(100);
    bench.assert_order(&[
        "player: skip not completed outcome=TimedOut",
        STUCK,
        "controls HideSkipFeedback",
        "film 1 pause",
        "HideVersionNotice",
        "film 1 close",
        "film 2 read 900",
        "film 2 play",
    ]);
    bench.assert_never("ask plan");
}

#[test]
fn the_second_one_of_an_attempt_is_a_failure() {
    let mut bench = stuck(900.0);
    bench.pass(16_000);
    bench.forget();
    seek_in_vain(&mut bench, 1_500.0);
    bench.pass(15_100);
    bench.assert_order(&[
        "player: seek did not land after the remount; failure recovery route=ffmpeg-hardware",
        "player: failed hr=0x00000000",
        "ask plan failure 1500 softwarePipelineFailed",
        "film 3 read 1500",
    ]);
}

#[test]
fn a_seek_that_lands_late_needs_nothing() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.hold("film seek").ask(Request::SeekTo(900.0));
    bench.pass(12_000);
    bench.let_go("film seek");
    bench.pass(10_000);
    bench.assert_never(STUCK);
}

/// The film says at once that it has landed, long before the picture is there: a film that then hangs is none of the
/// watchdog's.
#[test]
fn a_seek_has_landed_before_its_picture_as_it_was() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.ask(Request::SeekTo(900.0));
    bench.film().now.media = Media::Buffering;
    bench.hear(FilmNews::Runs);
    bench.pass(30_000);
    bench.assert_order(&["film 1 seek 900", "player: seek completed"]);
    bench.assert_never(STUCK);
}

#[test]
fn an_outage_holds_the_time_of_a_seek() {
    let mut bench = stuck(900.0);
    bench.is_offline = true;
    bench.pass(60_000);
    bench.assert_never(STUCK);
    bench.is_offline = false;
    bench.pass(15_100);
    assert!(bench.did(STUCK));
}

#[test]
fn a_stuck_seek_waits_for_whoever_has_the_film() {
    let mut bench = stuck(900.0);
    bench.pass(10_000);
    bench.hold("plan").ask(Request::PickAudio(1));
    bench.pass(10_000);
    bench.assert_never(STUCK);
    // The change went on from the place of the seek, and its film is another one.
    bench.let_go("plan");
    bench.pass(10_000);
    bench.assert_never(STUCK);
    assert!(bench.did("ask plan tracks 900"));
}

#[test]
fn the_film_stays_paused_if_it_was() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.ask(Request::Toggle("remote"));
    seek_in_vain(&mut bench, 900.0);
    bench.pass(15_100);
    bench.assert_order(&[STUCK, "route 2 at 900 paused", "player: opened"]);
    bench.assert_never("film 2 play");
}

#[test]
fn a_stuck_seek_can_be_left_at_every_step() {
    let go = |bench: &mut Bench| bench.pass(15_100);
    Bench::leave_at_every_step(&["close", "read", "open"], || stuck(900.0), go);
}

#[test]
fn a_film_that_breaks_meanwhile_is_only_recovered_from() {
    let mut bench = stuck(900.0);
    bench.pass(10_000);
    bench.hear(FilmNews::Broke);
    bench.pass(10_000);
    bench.assert_never(STUCK);
    assert!(bench.did("player: failed hr=0x80004005"));
}

#[test]
fn the_debug_server_reads_what_is_watched() {
    let mut bench = Bench::default();
    let describe = |bench: &Bench| bench.flow.describe_seek_watchdog(bench.ms);
    assert_eq!(describe(&bench), "seek: none remount_spent=False\n");
    bench.send(Event::Loaded);
    bench.pass(1_000);
    seek_in_vain(&mut bench, 900.5);
    bench.pass(1_000);
    assert_eq!(
        describe(&bench),
        "seek: remaining=14000 ms target=900.5 remount_spent=False\n"
    );
    bench.pass(14_100);
    assert_eq!(describe(&bench), "seek: none remount_spent=True\n");
}
