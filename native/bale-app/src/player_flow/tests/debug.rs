//! What the debug server asks for, and files that it plays without a server.

use std::sync::Arc;

use super::bench::{Bench, Says};
use super::plans::{self, Delivery, Offer};
use crate::player_face::request::Request;
use crate::player_flow::debug::Command;
use crate::player_flow::debug_file::{DebugFile, DebugRoute};
use crate::player_flow::described::Comes;
use crate::player_flow::errors::Trouble;
use crate::player_flow::films::FilmNews;
use crate::player_flow::order::{Answer, Event};
use crate::player_flow::request::PlayRequest;
use crate::player_flow::{PlayerFlow, Turn};

/// `bale-debug.sh play-url`, at this second.
fn file(place: Option<f64>) -> Bench {
    let plan = Offer::default().plan_at(0.0, 0).playback_plan.unwrap();
    let debug_file = DebugFile {
        plan,
        subtitle: None,
    };
    let request = PlayRequest {
        place,
        debug_file: Some(Arc::new(debug_file)),
        ..plans::request()
    };
    let mut bench = Bench::of(plans::title(None), request.clone());
    bench.flow = PlayerFlow::new(plans::title(None), None, request, 0);
    bench.world.opens.debug = Some(DebugRoute {
        words: "route=ffmpeg-hardware".to_owned(),
        refused: None,
    });
    bench
}

#[test]
fn a_file_plays_without_a_server() {
    let mut bench = file(Some(30.0));
    bench.send(Event::Loaded);
    bench.pass(2_000);
    bench.assert_order(&[
        "player: start",
        "ask claims",
        "controls TakePlan",
        "player: debug file [redacted-url]; no Silo session; probing through the normal range reader",
        "film 1 read 30",
        "ask probe",
        "controls TakePlan",
        "player: debug file codec=h264",
        "route 1 at 30",
        "player: debug file route=ffmpeg-hardware",
        "film 1 open",
        "player: opened",
        "film 1 play",
    ]);
    for words in [
        "ask start",
        "ask prepare",
        "ask attach",
        "ask watch",
        "ask post",
        "note",
    ] {
        bench.assert_never(words);
    }
    bench.forget();
    bench.ask(Request::SeekTo(900.0));
    bench.assert_order(&["film 1 seek 900", "player: seek completed"]);
    bench.send(Event::Back);
    bench.assert_order(&["player: stop", "LeaveWindow"]);
    bench.assert_never("ask stop");
    bench.assert_never("ask post");
}

#[test]
fn a_file_that_fails_has_no_recovery() {
    let mut bench = file(None);
    bench.send(Event::Loaded);
    bench.pass(2_000);
    bench.hear(FilmNews::Broke);
    bench.assert_order(&["player: Debug file: ", "error Debug file: "]);
    bench.assert_never("ask plan");
    let (status, body) = bench.flow.debug_start_failure();
    assert_eq!(status, "409 Conflict");
    assert!(
        body.starts_with("Debug file: ") && body.ends_with("; hr=0x80004005\n"),
        "{body}"
    );
}

#[test]
fn what_a_file_cannot_do_is_said_in_words() {
    let mut bench = file(None);
    let refused = Answer::Probed(Err("codec vp6 is unsupported".to_owned()));
    bench.says("probe", Says::Answer(refused));
    bench.send(Event::Loaded);
    assert!(
        bench.did("error Debug file: codec vp6 is unsupported; hr=0x"),
        "{:#?}",
        bench.log()
    );

    let mut bench = file(None);
    if let Some(route) = bench.world.opens.debug.as_mut() {
        route.refused = Some("HDR needs the console's tone map".to_owned());
    }
    bench.send(Event::Loaded);
    assert!(bench.did("error Debug file: HDR needs the console's tone map; hr=0x"));
    bench.assert_never("film 1 open");
}

#[test]
fn a_file_that_does_not_open_is_an_error() {
    for kind in ["claims", "probe"] {
        let mut bench = file(None);
        bench.fails(kind, Trouble::new("IOException", 5));
        bench.send(Event::Loaded);
        bench.assert_order(&[
            "player: debug file open type=IOException",
            "error Debug file: file open or playback failed; no server recovery; hr=0x00000005",
        ]);
    }
}

#[test]
fn a_file_has_the_start_budget_too() {
    let mut bench = file(None);
    bench.hold("read").send(Event::Loaded);
    bench.pass(45_100);
    bench.assert_order(&[
        "player: start budget ran out",
        "error Debug file: playback start budget expired; hr=0x",
    ]);
}

#[test]
fn a_file_can_be_left_at_every_step() {
    for step in ["claims", "read", "probe", "open"] {
        let mut bench = file(None);
        bench.hold(step).send(Event::Loaded);
        assert!(bench.is_due(step), "{step}");
        bench.send(Event::Back);
        bench.let_go(step);
        bench.assert_never("error");
        assert!(bench.did("LeaveWindow"), "{step}");
    }
}

#[test]
fn the_debug_server_can_break_the_film() {
    let mut bench = Bench::default();
    bench.debug(Command::Fail);
    assert!(bench.did("reply 409 Conflict no active player pipeline"));

    let mut bench = Bench::playing(Delivery::Original);
    bench.debug(Command::Fail);
    bench.assert_order(&[
        "player: failed hr=0xC00D5212",
        "ask plan failure 10",
        "film 2 open",
    ]);
    assert!(bench.did("reply 200 OK"));
}

#[test]
fn the_debug_server_can_stop_the_player_where_it_is() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.debug(Command::Stop);
    bench.assert_order(&["player: stop", "ask stop", "reply 200 OK"]);
    bench.assert_never("LeaveWindow");
}

#[test]
fn the_debug_server_reads_how_the_film_does() {
    let mut bench = Bench::default();
    let read = |bench: &mut Bench| {
        let turn = Turn {
            ms: bench.ms,
            is_offline: false,
            world: &mut bench.world,
        };
        bench.flow.describe_playback(&turn)
    };
    assert_eq!(bench.flow.comes(), Comes::NotYet);
    assert_eq!(
        read(&mut bench),
        "state=loading delivery=none source=0s duration=unknowns spinner=hidden"
    );

    let mut bench = Bench::playing(Delivery::Original);
    assert_eq!(bench.flow.comes(), Comes::IsThere);
    assert_eq!(bench.flow.delivery(), Some("original_http"));
    let playing = read(&mut bench);
    assert!(
        playing.starts_with("state=playing delivery=original_http source="),
        "{playing}"
    );
    bench.send(Event::Back);
    assert_eq!(bench.flow.comes(), Comes::NotYet);
    // Its attempt is gone, and the last delivery is still known.
    assert_eq!(bench.flow.delivery(), Some("original_http"));
}

#[test]
fn a_refused_start_says_so() {
    let mut bench = Bench::default();
    bench.says("start", Says::Decides(plans::unavailable("No.")));
    bench.send(Event::Loaded);
    assert_eq!(
        bench.flow.debug_start_failure(),
        (
            "409 Conflict",
            "file is not playable with the current client claims; no compatible server adaptation is available\n".to_owned()
        )
    );
    let unknown = ("500 Internal Server Error", "Playback failed\n".to_owned());
    assert_eq!(Bench::default().flow.debug_start_failure(), unknown);
}

#[test]
fn the_audio_tracks_are_listed() {
    let bench = Bench::playing(Delivery::Original);
    assert_eq!(
        bench.flow.describe_audio_tracks().as_deref(),
        Some("0 eng aac 2 current\n1 jpn ac3 6\n")
    );
    assert_eq!(Bench::default().flow.describe_audio_tracks(), None);
}
