//! One film from the room for it to its picture, and each way in which it doesn't open.

use bale_core::film_order::Failure;
use serde_json::json;

use super::bench::{Bench, Says};
use super::plans::Delivery;
use crate::player_face::request::Request;
use crate::player_flow::order::{Answer, Event};

const REFUSED: Failure = Failure::RangeRefused;

fn engine() -> Failure {
    Failure::Engine {
        hresult: 0xC00D_36C4_u32.cast_signed(),
    }
}

fn hdr(bench: &mut Bench) {
    bench.offer.plan = json!({ "source": { "dynamic_range": "hdr10" } });
    bench.world.asked.has_hdr_output = true;
}

#[test]
fn the_last_film_is_gone_before_the_next_one_opens() {
    let mut bench = Bench::playing(Delivery::Remux);
    bench.hold("close");
    bench.ask(Request::SeekTo(900.0));
    bench.assert_order(&["film 1 close", "player: plan delivery"]);
    bench.pass(4_900);
    bench.assert_never("route");
    bench.let_go("close");
    assert!(bench.did("film 2 open"));
    bench.assert_never("player: previous mount");
}

#[test]
fn a_close_that_hangs_does_not_keep_the_next_film() {
    let mut bench = Bench::playing(Delivery::Remux);
    bench.hold("close");
    bench.ask(Request::SeekTo(900.0));
    bench.pass(5_000);
    bench.assert_order(&[
        "player: previous mount still closing after 5000 ms; continuing (mount)",
        "film 2 open",
    ]);
}

#[test]
fn hdmi_goes_to_hdr_before_the_film_opens_and_back_after_it_closed() {
    let mut bench = Bench::default();
    hdr(&mut bench);
    bench.send(Event::Loaded);
    bench.assert_order(&["ask restore", "ask hdr", "route 1", "film 1 open"]);
    bench.forget();
    bench.send(Event::Back);
    bench.assert_order(&["film 1 close", "ask restore", "player: stop", "ask stop"]);
}

/// A server that takes its time must not leave the menus in HDR.
#[test]
fn hdmi_goes_back_before_the_server_hears_of_the_stop() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.hold("restore").send(Event::Back);
    bench.assert_never("ask stop");
    bench.let_go("restore");
    bench.assert_order(&["ask restore", "ask stop", "ask restore"]);
}

#[test]
fn a_debug_build_can_leave_hdmi_or_have_it_follow_the_film() {
    let mut bench = Bench::default();
    hdr(&mut bench);
    bench.world.switches.pretends_hdr = true;
    bench.send(Event::Loaded);
    bench.assert_order(&["LogPretendedHdr", "film 1 open"]);
    bench.assert_never("ask hdr");

    let mut bench = Bench::default();
    bench.world.switches.matches_frame_rate = true;
    bench.send(Event::Loaded);
    bench.assert_order(&["ask match", "film 1 open"]);
}

#[test]
fn a_display_that_refuses_hdr_gets_another_plan() {
    let mut bench = Bench::default();
    hdr(&mut bench);
    bench.says("hdr", Says::Answer(Answer::Is(false)));
    bench.hold("plan").send(Event::Loaded);
    bench.assert_order(&[
        "player: failed hr=0x00000000",
        "ask restore",
        "ask plan hdr output 0",
    ]);
    bench.offer.plan = json!({ "source": { "dynamic_range": "sdr" } });
    bench.let_go("plan");
    assert!(bench.did("player: opened"));
}

/// The recovery ends the change's own mount, so that the change takes it for a success.
#[test]
fn a_change_of_tracks_goes_on_after_a_refused_hdr_as_it_was() {
    let mut bench = Bench::delivering(Delivery::Remux);
    hdr(&mut bench);
    let mut bench = bench.played();
    bench.says("hdr", Says::Answer(Answer::Is(false)));
    bench.ask(Request::PickAudio(1));
    bench.assert_order(&[
        "ask plan tracks 10 Some(1)",
        "ask hdr",
        "ask plan hdr output 8",
        "error ",
        "controls ShowTracks",
        "controls PickEnded",
    ]);
    bench.assert_never("player: track change type=");
}

#[test]
fn a_film_can_be_left_while_hdmi_switches() {
    let make = || {
        let mut bench = Bench::default();
        hdr(&mut bench);
        bench
    };
    Bench::leave_at_every_step(&["hdr"], make, |bench| bench.send(Event::Loaded));
}

/// "Reopen the stream at its current position": nothing has played of it, so this is the plan's own source start.
#[test]
fn a_refused_range_is_asked_for_anew_once_as_it_was() {
    let mut bench = Bench::playing(Delivery::Remux);
    bench.refuses("read", REFUSED, false);
    bench.ask(Request::SeekTo(906.0));
    bench.assert_order(&[
        "ask plan seek 906",
        "film 2 read 0",
        "player: progressive range refused; reanchoring",
        "ask plan seek 906",
        "HideVersionNotice",
        "film 2 close",
        "take plan",
        "film 3 read 0",
        "film 3 open from 904",
        "player: opened",
        "player: seek completed source=904 player=0",
    ]);
}

#[test]
fn a_range_that_is_refused_twice_is_a_failed_film() {
    let mut bench = Bench::delivering(Delivery::Remux);
    bench.refuses("read", REFUSED, false);
    bench.refuses("read", REFUSED, false);
    bench.send(Event::Loaded);
    bench.assert_order(&[
        "ask plan seek",
        "player: open type=FilmFailedException",
        "ask plan failure",
        "player: opened",
    ]);
}

#[test]
fn a_server_that_cannot_reanchor_is_not_asked_to() {
    let mut bench = Bench::delivering(Delivery::Remux);
    bench.offer.can_reanchor = false;
    bench.refuses("read", REFUSED, false);
    bench.send(Event::Loaded);
    bench.assert_never("ask plan seek");
    bench.assert_order(&["player: open type=FilmFailedException", "ask plan failure"]);
}

#[test]
fn another_route_for_a_refused_range_is_no_answer() {
    let mut bench = Bench::delivering(Delivery::Remux);
    bench.refuses("read", REFUSED, false);
    bench.says("plan", Says::OtherRoute);
    bench.send(Event::Loaded);
    bench.assert_order(&["ask plan seek", "player: open type=", "ask plan failure"]);
}

#[test]
fn a_refused_range_can_be_left_while_the_server_answers() {
    let make = || {
        let mut bench = Bench::delivering(Delivery::Remux);
        bench.refuses("read", REFUSED, false);
        bench
    };
    Bench::leave_at_every_step(&["plan"], make, |bench| bench.send(Event::Loaded));
}

#[test]
fn what_the_engine_refuses_is_a_failure_of_its_own() {
    let mut bench = Bench::default();
    bench.refuses("open", engine(), true);
    bench.send(Event::Loaded);
    bench.assert_order(&[
        "player: engine could not open this stream",
        "player: failed hr=0xC00D36C4",
        "film 1 close",
        "ask plan failure 0 -",
        "player: opened",
    ]);
    bench.assert_never("player: open type");
}

/// The server hears which of the plan's promises the console couldn't keep.
#[test]
fn a_sound_that_cannot_be_chosen_is_told_as_such() {
    let mut bench = Bench::default();
    let failure = Failure::Audio {
        decoder_unsupported: true,
    };
    bench.refuses("open", failure, true);
    bench.send(Event::Loaded);
    bench.assert_order(&[
        "player: opened type=PlaybackAudioSelectionException hr=0x80131500",
        "ask plan failure 0 audio_track_selection_failed",
    ]);
}

/// Before the engine the flow that mounts answers, and has nothing for the server but the number.
#[test]
fn a_sound_that_is_refused_before_the_engine_is_a_failed_open() {
    let mut bench = Bench::default();
    let failure = Failure::Audio {
        decoder_unsupported: false,
    };
    bench.refuses("open", failure, false);
    bench.send(Event::Loaded);
    bench.assert_order(&[
        "player: open type=PlaybackAudioSelectionException hr=0x80131500",
        "ask plan failure 0 -",
    ]);
}

#[test]
fn packets_that_are_refused_open_the_film_without_their_library() {
    let mut bench = Bench::default();
    bench.refuses("open", Failure::PacketsRefused, false);
    bench.send(Event::Loaded);
    bench.assert_order(&[
        "player: FFmpeg open of the packet source type=",
        "RefusePackets",
        "film 1 close",
        "film 2 open",
        "player: opened",
    ]);
    bench.assert_never("ask plan");
}

#[test]
fn a_subtitle_that_cannot_be_drawn_asks_for_another_plan_once() {
    let mut bench = Bench::default();
    bench.world.subtitle_fails = true;
    bench.send(Event::Loaded);
    bench.pass(200);
    bench.assert_order(&[
        "film 1 open",
        "ask plan failure 0 subtitle_embedded_failed",
        "film 2 open",
        "player: opened",
        "film 2 play",
    ]);
    assert_eq!(
        bench
            .asked()
            .iter()
            .filter(|a| a.starts_with("plan"))
            .count(),
        1
    );
}

#[test]
fn a_route_that_is_refused_never_reaches_the_film() {
    let mut bench = Bench::default();
    bench.world.opens.refused = Some("This console has no decoder for it.");
    bench.send(Event::Loaded);
    let line = "player: open type=InvalidDataException hr=0x80131501 \
        reason=\"This console has no decoder for it.\"";
    bench.assert_order(&[line, "ask plan failure"]);
    bench.assert_never("film 1 open");
}

/// Whatever it says after its close was asked for, nobody hears.
#[test]
fn a_closed_film_is_not_heard_any_more() {
    use crate::player_flow::films::FilmNews;
    let mut bench = Bench::playing(Delivery::Remux);
    bench.hold("read");
    bench.ask(Request::SeekTo(900.0));
    bench.forget();
    for news in [
        FilmNews::Broke,
        FilmNews::Ended,
        FilmNews::Runs,
        FilmNews::WrongPicture,
        FilmNews::SeekLanded,
    ] {
        bench.send(Event::Film(1, news));
    }
    assert!(bench.world.trace.is_empty(), "{:#?}", bench.world.trace);
}
