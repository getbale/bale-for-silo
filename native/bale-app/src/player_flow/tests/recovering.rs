//! What follows when a film fails.

use bale_core::film_order::Failure;
use serde_json::json;

use super::bench::{Bench, Says};
use super::plans::{Delivery, unavailable};
use crate::player_face::request::Request;
use crate::player_flow::errors::Trouble;
use crate::player_flow::films::{FilmNews, Reads};
use crate::player_flow::order::Event;

const FAILED: &str = "error Playback failed. Please try again.";

fn offline() -> Trouble {
    Trouble {
        is_network: true,
        ..Trouble::new("HttpRequestException", 0x8013_1500_u32.cast_signed())
    }
}

fn read_fails(bench: &mut Bench) {
    bench.film().reads = Reads {
        has_given_up: true,
        ..Reads::default()
    };
    bench.hear(FilmNews::Ended);
}

fn plans(bench: &Bench) -> Vec<&str> {
    let asked = bench.asked().into_iter();
    asked.filter(|asked| asked.starts_with("plan")).collect()
}

#[test]
fn a_film_that_breaks_gets_another_plan_at_its_place() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.hear(FilmNews::Broke);
    bench.assert_order(&[
        "film 1 pause",
        "player: failed hr=0x80004005",
        "controls HideSkipFeedback",
        "HideVersionNotice",
        "subtitles CloseMount",
        "film 1 close",
        "subtitles DropLayer but file",
        "ask restore",
        "player: replan",
        "ask plan failure 10",
        "player: replan outcome=playable reason=",
        "take plan",
        "controls TakePlan",
        "film 2 read 10",
        "player: opened",
        "film 2 play",
    ]);
}

#[test]
fn a_film_fails_once() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.hold("restore").hear(FilmNews::Broke);
    bench.hear(FilmNews::Broke);
    bench.hear(FilmNews::WrongPicture);
    bench.let_go("restore");
    assert_eq!(plans(&bench).len(), 1);
    assert!(bench.did("film 2 open"));
}

#[test]
fn an_attempt_has_one_new_plan_for_a_failure() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.hear(FilmNews::Broke);
    bench.pass(500);
    bench.forget();
    bench.hear(FilmNews::Broke);
    bench.assert_order(&["player: failed hr=0x80004005", "display off", FAILED]);
    assert!(plans(&bench).is_empty());
}

#[test]
fn another_films_picture_is_a_failure() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.hear(FilmNews::WrongPicture);
    bench.assert_order(&["player: failed hr=0x00000000", "ask plan failure 10 -"]);
}

#[test]
fn a_recovery_can_be_left_at_every_step() {
    Bench::leave_at_every_step(
        &["restore", "plan", "close", "read", "open"],
        || Bench::playing(Delivery::Original),
        |bench| {
            bench.film();
            bench.send(Event::Film(1, FilmNews::Broke));
        },
    );
}

#[test]
fn a_plan_that_never_comes_ends_in_the_error() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.fails("plan", offline());
    bench.hear(FilmNews::Broke);
    bench.assert_order(&[
        "player: replan type=HttpRequestException hr=0x80131500",
        FAILED,
    ]);
}

/// Only a start shows the server's own words.
#[test]
fn a_server_without_another_plan_ends_in_the_error() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.says("plan", Says::Decides(unavailable("Too many streams.")));
    bench.hear(FilmNews::Broke);
    bench.assert_order(&[
        "player: replan outcome=adaptation_unavailable reason=no_route",
        FAILED,
    ]);
}

#[test]
fn a_plan_in_another_session_stops_the_old_one_first() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.says("plan", Says::OtherSession);
    bench.hear(FilmNews::Broke);
    bench.assert_order(&[
        "ask plan failure 10",
        "ask stop session-1 10",
        "ask attach session-other 10",
        "ask watch",
        "take plan",
        "film 2 open",
    ]);
}

#[test]
fn a_change_of_session_can_be_left_at_every_step() {
    let make = || {
        let mut bench = Bench::playing(Delivery::Original);
        bench.says("plan", Says::OtherSession);
        bench
    };
    let go = |bench: &mut Bench| bench.send(Event::Film(1, FilmNews::Broke));
    Bench::leave_at_every_step(&["attach"], make, go);
    // The old session's stop is on its way already.
    let mut bench = make();
    bench.hold("stop");
    go(&mut bench);
    bench.send(Event::Back);
    bench.let_go("stop");
    bench.assert_order(&["ask stop session-1", "ask attach session-other"]);
    bench.assert_order(&["ask stop session-other"]);
    bench.assert_never("route 2");
}

/// The same thing would fail again: the server didn't hear what the console can't do.
#[test]
fn a_plan_that_promises_the_same_is_no_plan() {
    let mut bench = Bench::default();
    bench.offer.plan = json!({ "source": { "dolby_vision_profile": 7 } });
    let mut bench = bench.played();
    bench.hear(FilmNews::Broke);
    bench.assert_order(&["ask plan failure", "take plan", FAILED]);
    bench.assert_never("film 2");
}

#[test]
fn the_consoles_tone_map_is_not_promised_again() {
    let mut bench = Bench::default();
    bench.world.opens.route.console_tone_map = true;
    bench.offer.plan = json!({ "source": { "dynamic_range": "hdr10", "video_codec": "hevc" },
        "claims": { "video": { "dynamic_range": "hdr10" } } });
    let mut bench = bench.played();
    bench.hear(FilmNews::Broke);
    let is_same = bench.did(FAILED);
    let has_mount = bench.did("film 2 open");
    assert_ne!(is_same, has_mount);
}

#[test]
fn a_connection_that_gave_up_gets_the_same_plan_once_in_a_while() {
    let mut bench = Bench::playing(Delivery::Original);
    read_fails(&mut bench);
    bench.assert_order(&[
        "player: media ended after a failed range read; treating it as a transport stall",
        "player: failed hr=0x00000000",
        "film 1 close",
        "subtitles DropLayer but file",
        "ask restore",
        "player: range stream gave up; remounting the same plan",
        "film 2 read 10",
        "player: opened",
    ]);
    assert!(plans(&bench).is_empty());
    // It took up a place that isn't the film's end.
    bench.pass(60_000);
    bench.forget();
    read_fails(&mut bench);
    bench.assert_order(&["ask plan failure 70 transport_stall"]);

    let mut bench = Bench::playing(Delivery::Original);
    read_fails(&mut bench);
    bench.pass(120_100);
    bench.forget();
    read_fails(&mut bench);
    assert!(bench.did("player: range stream gave up; remounting the same plan"));
}

/// The place stays where the stream gave up: the player runs on to an end that isn't the film's.
#[test]
fn a_place_after_a_failed_read_is_not_the_players() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.film().reads.has_given_up = true;
    bench.film().now.position = 3_600.0;
    bench.hear(FilmNews::Ended);
    bench.assert_order(&["film 2 read 10"]);
}

#[test]
fn a_remount_that_fails_tells_the_server_the_first_failure() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.refuses("read", Failure::refused(5), false);
    read_fails(&mut bench);
    bench.assert_order(&[
        "player: range stream gave up; remounting the same plan",
        "player: open type=FilmFailedException hr=0x00000005",
        "player: failed hr=0x00000005",
        "ask plan failure 10 transport_stall",
    ]);
}

#[test]
fn the_consoles_downscale_is_left_out_once() {
    for (is_software, line) in [
        (
            false,
            "player: console downscale declined; remounting on the system decoder",
        ),
        (
            true,
            "player: console downscale declined; remounting the software route without the stage",
        ),
    ] {
        let mut bench = Bench::default();
        bench.world.opens.route.console_downscale = true;
        bench.world.opens.route.software_video = is_software;
        let mut bench = bench.played();
        bench.hear(FilmNews::Broke);
        bench.pass(500);
        bench.assert_order(&[line, "route 2 at 10 no downscale", "player: opened"]);
        assert!(plans(&bench).is_empty());
        bench.hear(FilmNews::Broke);
        bench.assert_order(&["ask plan failure 10.5"]);
    }
}

#[test]
fn rav1g_gives_way_to_dav1d_once_where_that_can_follow() {
    for (height, remounts) in [(1_080, true), (2_160, false)] {
        let mut bench = Bench::default();
        bench.world.opens.is_rav1g = true;
        bench.world.opens.route.video_height = Some(height);
        let mut bench = bench.played();
        bench.film().now.is_rav1g = true;
        bench.hear(FilmNews::Broke);
        let line = "player: rav1g failed; remounting the same plan on dav1d";
        assert_eq!(bench.did(line), remounts);
        assert_eq!(bench.did("route 2 at 10 no rav1g"), remounts);
        assert_eq!(plans(&bench).is_empty(), remounts);
    }
}

#[test]
fn a_film_of_packets_gives_way_to_ffmpegs_demuxer() {
    for is_theirs in [true, false] {
        let mut bench = Bench::playing(Delivery::Original);
        bench.film().now.packets_may_be_the_reason = is_theirs;
        bench.hear(FilmNews::Broke);
        let line = "player: film packets failed; remounting the same plan on FFmpeg's demuxer";
        assert_eq!(bench.did(line), is_theirs);
        assert_eq!(bench.did("RefusePackets"), is_theirs);
        assert_eq!(plans(&bench).is_empty(), is_theirs);
    }
}

/// None of them says anything about what the console can do.
#[test]
fn a_subtitle_or_a_connection_costs_no_route() {
    let mut bench = Bench::default();
    bench.world.opens.route.console_downscale = true;
    bench.world.subtitle_fails = true;
    bench.send(Event::Loaded);
    bench.assert_order(&["ask plan failure 0 subtitle_embedded_failed"]);
    bench.assert_never("player: console downscale");
}

#[test]
fn a_failure_waits_for_the_flow_that_has_the_film() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.hold("film seek").ask(Request::SeekTo(900.0));
    bench.hear(FilmNews::Broke);
    bench.assert_never("player: failed");
    // The seek is waited for in vain: its film has failed.
    bench.pass(10_000);
    bench.assert_order(&["player: skip not completed outcome=", "player: failed hr="]);
}

#[test]
fn a_failure_of_a_film_that_is_gone_is_none() {
    let mut bench = Bench::playing(Delivery::Remux);
    bench.hold("plan").ask(Request::SeekTo(900.0));
    bench.hear(FilmNews::Broke);
    bench.let_go("plan");
    bench.assert_never("player: failed hr");
    bench.assert_never("error");
}

/// Nobody pressed Play: the film mustn't begin to speak in an empty room.
#[test]
fn a_paused_film_that_fails_stays_paused() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.ask(Request::Toggle("remote"));
    bench.hear(FilmNews::Broke);
    bench.pass(500);
    assert!(bench.did("film 2 open"));
    bench.assert_never("film 2 play");
    // And the same after a connection that gave up, whose plan is mounted again.
    read_fails(&mut bench);
    bench.pass(500);
    assert!(bench.did("film 3 open"));
    bench.assert_never("film 3 play");
}
