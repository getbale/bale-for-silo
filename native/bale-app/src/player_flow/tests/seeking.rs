//! Seeks and the queue of skips.

use bale_core::film_order::Failure;

use super::bench::{Bench, Says};
use super::plans::Delivery;
use crate::player_face::facts::Media;
use crate::player_face::request::Request;
use crate::player_flow::debug::Command;
use crate::player_flow::errors::Trouble;
use crate::player_flow::films::FilmNews;
use crate::player_flow::order::Event;

fn offline() -> Trouble {
    Trouble {
        is_network: true,
        ..Trouble::new("HttpRequestException", 0x8013_1500_u32.cast_signed())
    }
}

fn seek(bench: &mut Bench, place: f64) {
    bench.ask(Request::SeekTo(place));
}

#[test]
fn an_original_seeks_by_itself() {
    let mut bench = Bench::playing(Delivery::Original);
    seek(&mut bench, 900.0);
    assert_eq!(bench.steps(), ["film 1 seek 900", "ask post 900"]);
    assert_eq!(
        bench.log(),
        [
            "player: seek target=900 player=10 offset=0 ranges=1 action=native",
            "player: seek completed source=900 player=900",
        ]
    );
}

#[test]
fn a_seek_leaves_the_film_as_it_was_or_paused_if_the_scrubber_wants_it() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.debug(Command::Seek {
        seconds: 900.0,
        pauses: true,
    });
    bench.assert_order(&["film 1 pause", "film 1 seek 900", "ask post 900 paused"]);
    bench.assert_order(&["reply 200 OK Position: source=900s player=900s state=Paused"]);
    bench.forget();
    seek(&mut bench, 1_000.0);
    bench.assert_order(&["film 1 pause", "ask post 1000 paused"]);
    bench.assert_never("film 1 play");
}

#[test]
fn a_seek_of_no_distance_needs_none() {
    let mut bench = Bench::playing(Delivery::Original);
    let place = bench.film().now.position;
    seek(&mut bench, place);
    bench.assert_never("film 1 seek");
    bench.assert_order(&["player: seek completed source=10", "ask post 10"]);
}

/// The newest target wins, and nothing in between is sought.
#[test]
fn presses_during_a_seek_leave_one_that_follows() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.hold("film seek");
    for place in [100.0, 200.0, 300.0, 400.0] {
        seek(&mut bench, place);
    }
    bench.tell(Event::Tick);
    assert_eq!(bench.world.facts.unwrap().skip_target, 400.0);
    bench.let_go("film seek");
    assert_eq!(
        bench.steps(),
        [
            "film 1 seek 100",
            "ask post 100",
            "film 1 seek 400",
            "ask post 400"
        ]
    );
    bench.pass(100);
    assert!(bench.world.facts.unwrap().skip_target.is_nan());
}

#[test]
fn a_seek_does_not_wait_for_the_servers_ear() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.hold("post");
    seek(&mut bench, 900.0);
    seek(&mut bench, 1_000.0);
    assert_eq!(
        bench.steps(),
        [
            "film 1 seek 900",
            "ask post 900",
            "film 1 seek 1000",
            "ask post 1000"
        ]
    );
}

#[test]
fn a_remux_begins_anew_at_the_keyframe_before_the_place() {
    let mut bench = Bench::playing(Delivery::Remux);
    seek(&mut bench, 906.0);
    bench.assert_order(&[
        "player: seek target=906 player=10 offset=0 ranges=0 action=reanchor",
        "WarmConnection",
        "ask plan seek 906",
        "film 1 pause",
        "film 1 close",
        "take plan",
        "controls TakePlan",
        "film 2 read 0",
        "film 2 open from 904",
        "film 2 play",
        "player: seek completed source=904 player=0",
        "ask post 904",
        "subtitles Clock",
    ]);
}

#[test]
fn every_seek_of_a_remux_reanchors_and_presses_meanwhile_leave_one() {
    let mut bench = Bench::playing(Delivery::Remux);
    bench.hold("plan");
    for place in [100.0, 200.0, 300.0] {
        seek(&mut bench, place);
    }
    bench.let_go("plan");
    let plans: Vec<_> = (bench.asked().into_iter())
        .filter(|asked| asked.starts_with("plan"))
        .collect();
    assert_eq!(plans, ["plan seek 100", "plan seek 300"]);
    assert_eq!(bench.last_film(), 3);
}

#[test]
fn hls_inside_its_window_is_the_same_plan_at_the_place() {
    let mut bench = Bench::playing(Delivery::Hls);
    seek(&mut bench, 905.0);
    bench.assert_order(&[
        "player: seek target=905 player=10 offset=0 ranges=0 action=remount",
        "film 1 close",
        "film 2 read 905",
        "film 2 open from 904",
        "player: seek completed source=905 player=1",
    ]);
    bench.assert_never("ask plan");
    // Back to the beginning is a mount too.
    bench.pass(1_000);
    bench.forget();
    seek(&mut bench, 0.0);
    bench.assert_order(&["film 3 read 0", "player: seek completed source=0 player=0"]);
}

#[test]
fn hls_outside_its_window_reanchors() {
    let mut bench = Bench::playing(Delivery::Hls);
    seek(&mut bench, 2_000.0);
    bench.assert_order(&["ask plan seek 2000", "film 2 read 2000"]);
}

#[test]
fn a_server_that_cannot_reanchor_leaves_the_film_alone() {
    let mut bench = Bench::delivering(Delivery::Remux);
    bench.offer.can_reanchor = false;
    let mut bench = bench.played();
    seek(&mut bench, 900.0);
    bench.assert_order(&[
        "player: skip not completed outcome=Unavailable",
        "controls HideSkipFeedback",
    ]);
    bench.assert_never("film");
}

#[test]
fn a_reanchor_by_another_route_leaves_the_film_playing() {
    let mut bench = Bench::playing(Delivery::Remux);
    bench.says("plan", Says::OtherRoute);
    seek(&mut bench, 900.0);
    bench.assert_order(&[
        "player: seek reanchor rejected",
        "player: skip not completed outcome=Unavailable",
    ]);
    bench.assert_never("film 1");
    assert_eq!(bench.film().now.media, Media::Playing);
}

#[test]
fn a_reanchor_that_fails_or_never_comes_leaves_the_film_playing() {
    let mut bench = Bench::playing(Delivery::Remux);
    bench.fails("plan", offline());
    seek(&mut bench, 900.0);
    bench.assert_order(&[
        "player: seek type=HttpRequestException hr=0x80131500",
        "player: skip not completed outcome=Failed",
    ]);
    bench.forget();
    bench.hold("plan");
    seek(&mut bench, 900.0);
    bench.pass(9_900);
    bench.assert_never("player: skip not completed");
    bench.pass(100);
    bench.assert_order(&["call off", "player: skip not completed outcome=Stopped"]);
    bench.let_go("plan");
    bench.assert_never("film 1 close");
}

#[test]
fn a_replacement_has_so_long_to_open() {
    let mut bench = Bench::playing(Delivery::Remux);
    bench.world.hang = Some(crate::player_flow::debug::Hang::Ready);
    seek(&mut bench, 900.0);
    bench.pass(14_900);
    bench.assert_never("player: skip not completed");
    bench.pass(100);
    assert!(bench.did("player: skip not completed outcome=Unavailable"));
}

#[test]
fn a_replacement_that_does_not_open_fails_the_seek_and_is_recovered_from() {
    let mut bench = Bench::playing(Delivery::Remux);
    let engine = Failure::Engine { hresult: 5 };
    bench.refuses("open", engine, true);
    seek(&mut bench, 900.0);
    bench.assert_order(&[
        "player: engine could not open this stream",
        "player: skip not completed outcome=Unavailable",
        "player: failed hr=0x00000005",
        "ask plan failure 900",
    ]);
}

#[test]
fn a_seek_the_player_refuses_is_a_failed_seek() {
    let mut bench = Bench::playing(Delivery::Original);
    let refused = FilmNews::SeekRefused(0x8000_4005_u32.cast_signed());
    bench.says("film seek", Says::News(refused));
    seek(&mut bench, 900.0);
    bench.assert_order(&[
        "player: seek type=COMException hr=0x80004005",
        "player: skip not completed outcome=Failed",
    ]);
}

#[test]
fn a_seek_that_does_not_land_lets_the_next_one_go() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.hold("film seek");
    seek(&mut bench, 900.0);
    bench.pass(10_000);
    assert!(bench.did("player: skip not completed outcome=TimedOut"));
    bench.let_go("film seek");
    seek(&mut bench, 1_000.0);
    assert!(bench.did("player: seek completed source=1000"));
}

#[test]
fn places_outside_the_film_are_none() {
    let mut bench = Bench::playing(Delivery::Original);
    for place in [-1.0, 3_601.0, f64::NAN] {
        bench.forget();
        bench.debug(Command::Seek {
            seconds: place,
            pauses: false,
        });
        assert_eq!(
            bench.world.trace,
            [
                "subtitles Clock",
                "reply 400 Bad Request position is outside the current source timeline\n"
            ]
        );
    }
}

#[test]
fn nothing_is_sought_before_the_first_picture() {
    let mut bench = Bench::default();
    bench.hold("open").send(Event::Loaded);
    bench.forget();
    seek(&mut bench, 900.0);
    assert!(bench.world.trace.is_empty());
    bench.debug(Command::Seek {
        seconds: 900.0,
        pauses: false,
    });
    assert_eq!(
        bench.world.trace,
        ["reply 409 Conflict player is changing its playback pipeline\n"]
    );
}

#[test]
fn a_seek_can_be_left_at_every_step() {
    let go = |bench: &mut Bench| bench.ask(Request::SeekTo(900.0));
    Bench::leave_at_every_step(&["film seek"], || Bench::playing(Delivery::Original), go);
    let steps = ["plan", "close", "read", "open"];
    Bench::leave_at_every_step(&steps, || Bench::playing(Delivery::Remux), go);
    Bench::leave_at_every_step(&steps[1..], || Bench::playing(Delivery::Hls), go);
}

#[test]
fn the_films_own_news_of_a_seek_does_not_pause_it() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.hold("film seek");
    seek(&mut bench, 900.0);
    bench.film().now.media = Media::Buffering;
    bench.hear(FilmNews::Runs);
    bench.assert_never("film 1 pause");
    assert!(bench.world.facts.unwrap().is_seeking());
}

/// A seek goes back into a film that a skip had ended.
#[test]
fn a_seek_takes_back_the_end() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.ask(Request::EndAt(3_600.0));
    bench.forget();
    seek(&mut bench, 900.0);
    bench.assert_order(&["ask post 900 paused"]);
    bench.pass(100);
    assert_eq!(bench.world.facts.unwrap().position, 900.0);
}
