//! Streams that go only forward, when their connection breaks or the server lets go of it.

use super::bench::{Bench, Says};
use super::plans::Delivery;
use crate::player_face::request::Request;
use crate::player_flow::films::{FilmNews, ForwardReads, Reads};
use crate::player_flow::order::Event;

/// The connection of the film's one response is cut off.
fn breaks(bench: &mut Bench) {
    bench.film().reads = Reads {
        forward: Some(ForwardReads {
            has_broken: true,
            ..ForwardReads::default()
        }),
        ..Reads::default()
    };
    bench.hear(FilmNews::Broke);
}

#[test]
fn a_broken_stream_goes_on_from_its_place() {
    let mut bench = Bench::playing(Delivery::Remux);
    breaks(&mut bench);
    bench.assert_order(&[
        "player: progressive reconnect reason=transport count=1",
        "ask plan seek 10",
        "film 1 close",
        "film 2 open from 8",
        "film 2 play",
        "ask post 8",
        "subtitles Clock",
    ]);
    bench.assert_never("player: failed");
}

/// The server never hears of a decoder that failed.
#[test]
fn a_remux_whose_packets_fail_goes_on_from_its_place_with_ffmpegs_demuxer() {
    let mut bench = Bench::playing(Delivery::Remux);
    let film = bench.film();
    film.now.packets_may_be_the_reason = true;
    film.reads.forward = Some(ForwardReads::default());
    bench.hear(FilmNews::Broke);
    bench.assert_order(&[
        "RefusePackets",
        "player: progressive reconnect reason=packets count=1",
        "ask plan seek 10",
        "film 2 open from 8",
        "film 2 play",
    ]);
    bench.assert_never("ask plan failure");
}

#[test]
fn a_playlist_whose_packets_fail_goes_on_with_ffmpegs_demuxer() {
    let mut bench = Bench::playing(Delivery::Hls);
    let film = bench.film();
    film.now.packets_may_be_the_reason = true;
    film.reads.forward = Some(ForwardReads::default());
    bench.hear(FilmNews::Broke);
    bench.assert_order(&[
        "RefusePackets",
        "player: progressive reconnect reason=packets count=1",
        "film 2 read 10",
    ]);
    bench.assert_never("ask plan failure");
}

/// It has no place yet to go on from: the plan that it has is as good.
#[test]
fn a_remux_whose_packets_fail_before_its_picture_opens_with_ffmpegs_demuxer() {
    let mut bench = Bench::delivering(Delivery::Remux);
    bench.world.obeys = false;
    bench.send(Event::Loaded);
    let film = bench.film();
    film.now.packets_may_be_the_reason = true;
    film.reads.forward = Some(ForwardReads::default());
    bench.hear(FilmNews::Broke);
    let line = "player: film packets failed; remounting the same plan on FFmpeg's demuxer";
    bench.assert_order(&["RefusePackets", line, "film 2 read"]);
    bench.assert_never("ask plan");
}

#[test]
fn hls_goes_on_with_the_plan_that_plays() {
    let mut bench = Bench::playing(Delivery::Hls);
    breaks(&mut bench);
    bench.assert_order(&[
        "player: progressive reconnect",
        "film 2 read 10",
        "ask post 10",
    ]);
    bench.assert_never("ask plan");
}

#[test]
fn an_end_that_came_too_early_is_a_broken_stream() {
    let mut bench = Bench::playing(Delivery::Remux);
    bench.film().reads.forward = Some(ForwardReads::default());
    bench.hear(FilmNews::Ended);
    assert!(bench.did("player: progressive reconnect reason=incomplete count=1"));
    bench.assert_never("controls FilmEnds");
}

#[test]
fn an_end_that_the_packets_made_goes_on_with_ffmpegs_demuxer() {
    let mut bench = Bench::playing(Delivery::Remux);
    let film = bench.film();
    film.now.packets_may_be_the_reason = true;
    film.reads.forward = Some(ForwardReads::default());
    bench.hear(FilmNews::Ended);
    bench.assert_order(&[
        "RefusePackets",
        "player: progressive reconnect reason=incomplete count=1",
        "film 2 play",
    ]);
}

/// The engine's clock jumps to the film's length when the packets end, wherever that is.
#[test]
fn a_stream_that_broke_off_goes_on_from_where_it_was_not_from_the_films_end() {
    for delivery in [Delivery::Remux, Delivery::Hls] {
        let mut bench = Bench::playing(delivery);
        let film = bench.film();
        film.now.duration = 5_400.0;
        film.now.position = 5_400.0;
        film.reads.forward = Some(ForwardReads {
            has_broken: true,
            ..ForwardReads::default()
        });
        // The clock is read before the news of the end comes.
        bench.pass(100);
        bench.hear(FilmNews::Ended);
        bench.assert_order(&["player: progressive reconnect reason=incomplete count=1"]);
        assert!(bench.did(if delivery == Delivery::Hls {
            "film 2 read 10"
        } else {
            "ask plan seek 10"
        }));
    }
}

/// Its clock is right as long as it plays what came before the connection broke.
#[test]
fn a_stream_that_broke_off_plays_what_it_has() {
    let mut bench = Bench::playing(Delivery::Remux);
    let film = bench.film();
    film.now.duration = 5_400.0;
    film.now.position = 17.0;
    film.reads.forward = Some(ForwardReads {
        has_broken: true,
        ..ForwardReads::default()
    });
    bench.hear(FilmNews::Ended);
    assert!(bench.did("ask plan seek 17"));
}

#[test]
fn playing_after_a_minutes_pause_opens_the_stream_anew() {
    for (pause, reopens) in [(59_000, false), (60_000, true)] {
        let mut bench = Bench::playing(Delivery::Remux);
        bench.ask(Request::Toggle("remote"));
        bench.pass(pause);
        bench.ask(Request::Toggle("remote"));
        let line = "player: progressive reconnect reason=idle count=1";
        assert_eq!(bench.did(line), reopens);
    }
}

#[test]
fn three_times_and_anew_after_two_quiet_minutes() {
    let mut bench = Bench::playing(Delivery::Remux);
    for count in 1..=3 {
        breaks(&mut bench);
        bench.pass(1_000);
        assert!(bench.did(&format!(
            "player: progressive reconnect reason=transport count={count}"
        )));
    }
    bench.pass(120_000);
    bench.forget();
    breaks(&mut bench);
    bench.pass(1_000);
    assert!(bench.did("player: progressive reconnect reason=transport count=1"));
    for _ in 0..3 {
        breaks(&mut bench);
        bench.pass(1_000);
    }
    assert!(bench.did("ask plan failure"));
}

#[test]
fn a_stream_without_a_picture_or_a_server_that_can_is_a_failed_film() {
    let mut bench = Bench::delivering(Delivery::Remux);
    bench.world.obeys = false;
    bench.send(Event::Loaded);
    breaks(&mut bench);
    bench.assert_never("player: progressive reconnect");
    assert!(bench.did("ask plan failure 0"));

    let mut bench = Bench::delivering(Delivery::Remux);
    bench.offer.can_reanchor = false;
    let mut bench = bench.played();
    breaks(&mut bench);
    bench.assert_never("player: progressive reconnect");
    assert!(bench.did("ask plan failure 10"));
}

#[test]
fn a_reconnect_that_fails_is_recovered_from() {
    let mut bench = Bench::playing(Delivery::Remux);
    bench.says("plan", Says::OtherRoute);
    breaks(&mut bench);
    bench.assert_order(&[
        "player: seek reanchor rejected",
        "film 1 pause",
        "player: failed hr=0x00000000",
        "ask plan failure 10",
    ]);
}

#[test]
fn a_reconnect_can_be_left_at_every_step() {
    let steps = ["plan", "close", "read", "open"];
    Bench::leave_at_every_step(&steps, || Bench::playing(Delivery::Remux), breaks);
}
