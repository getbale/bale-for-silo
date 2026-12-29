//! The commands that read the player, have it do one thing, or set what the next film does differently.

use bale_core::player_session::delivery_choice::DeliveryChoice;

use super::*;
use crate::debug_server::answer::CONFLICT;
use crate::player_flow::debug::Hang;
use crate::player_flow::playback_control::Control;
use crate::player_host::debug::{Packets, Settings};

fn with_player(says: &str) -> Fake {
    Fake {
        player: Some(Said::This(says.to_owned())),
        obeys: Some(Answer::ok("done\n")),
        ..Fake::default()
    }
}

fn done() -> (String, String) {
    said(OK, "done\n")
}

fn log(around: &Fake) -> Vec<String> {
    around.log.borrow().clone()
}

/// As an attempt that begins now has them.
fn settings(around: &Fake) -> Settings {
    let mut settings = Settings::default();
    let library = || Packets {
        functions: 7,
        detail: String::new(),
    };
    around.switches.put_into(&mut settings, library);
    settings
}

#[test]
fn a_seek_goes_to_a_second_of_the_title() {
    let around = with_player("");
    for query in [
        "seconds=0",
        "seconds=12.5&pause=true",
        "seconds=123&pause=false",
    ] {
        assert_eq!(ask(&around, &format!("POST /seek?{query}")), done());
    }
    let seek = |seconds, pauses| Command::Seek { seconds, pauses };
    assert_eq!(
        *around.ordered.borrow(),
        [seek(0.0, false), seek(12.5, true), seek(123.0, false)]
    );
    let refused = said(
        BAD_REQUEST,
        "seconds must be finite and non-negative; pause must be true or false\n",
    );
    for query in [
        "",
        "seconds=",
        "seconds=-1",
        "seconds=NaN",
        "seconds=1e9",
        "seconds=%2012",
        "seconds=12,5",
        "seconds=1&pause=pause",
        "seconds=1&pause=TRUE",
        "seconds=1&pause=",
    ] {
        assert_eq!(ask(&around, &format!("POST /seek?{query}")), refused);
    }
    assert_eq!(around.ordered.borrow().len(), 3);
}

#[test]
fn playback_goes_on_pauses_or_changes() {
    let around = with_player("");
    for state in ["play", "pause", "toggle"] {
        assert_eq!(
            ask(&around, &format!("POST /playback?state={state}")),
            done()
        );
    }
    assert_eq!(
        *around.ordered.borrow(),
        [Control::Play, Control::Pause, Control::Toggle].map(Command::Control)
    );
    let refused = said(BAD_REQUEST, "state must be play, pause or toggle\n");
    for query in [
        "",
        "state=",
        "state=Play",
        "state=PAUSE",
        "state=+toggle",
        "state=play+",
        "state=resume",
        "state=0",
        "state=play%0Apause",
    ] {
        assert_eq!(ask(&around, &format!("POST /playback?{query}")), refused);
    }
}

#[test]
fn the_captions_are_read_and_picked() {
    let around = with_player("offered=cc1");
    assert_eq!(
        ask(&around, "GET /captions"),
        said(OK, "Captions: offered=cc1\n")
    );
    for action in ["cc", "cc1", "cc2", "cc3", "cc4", "off"] {
        assert_eq!(
            ask(&around, &format!("POST /captions?action={action}")),
            done()
        );
    }
    let picks = [Some(1), Some(1), Some(2), Some(3), Some(4), None];
    assert_eq!(*around.ordered.borrow(), picks.map(Command::PickCaptions));
    assert_eq!(
        log(&around)[..2],
        ["Debug captions: cc", "Debug captions: cc1"]
    );
    let usage = "usage: GET /captions | POST /captions?action=cc|cc1|cc2|cc3|cc4|off\n";
    for line in [
        "GET /captions?x=1",
        "POST /captions",
        "POST /captions?action=cc5",
        "POST /captions?action=",
        "POST /captions?action=cc&x=1",
    ] {
        assert_eq!(ask(&around, line), said(BAD_REQUEST, usage), "{line}");
    }
}

#[test]
fn an_audio_track_is_picked_by_its_place() {
    let around = with_player("0 en ac3 6 current\n");
    assert_eq!(
        ask(&around, "GET /audio-track"),
        said(OK, "0 en ac3 6 current\n")
    );
    assert!(log(&around).is_empty());
    assert_eq!(ask(&around, "GET /audio-track?ordinal=2"), done());
    assert_eq!(*around.ordered.borrow(), [Command::PickAudio(2)]);
    assert_eq!(
        log(&around),
        [
            "Debug audio-track: ordinal=2",
            "Debug audio-track: 200 OK done"
        ]
    );
    let refused = said(BAD_REQUEST, "usage: GET /audio-track[?ordinal=<n>]\n");
    for query in [
        "ordinal=",
        "ordinal=-1",
        "ordinal=x",
        "ordinal=99999999999",
        "x=1",
        "ordinal=1&x=1",
    ] {
        assert_eq!(ask(&around, &format!("GET /audio-track?{query}")), refused);
    }
    // A player without a play yet has no tracks to say.
    let around = Fake {
        player: Some(Said::Nothing),
        ..Fake::default()
    };
    let nothing = said(CONFLICT, "no active player\n");
    assert_eq!(ask(&around, "GET /audio-track"), nothing);
}

#[test]
fn the_buffering_is_read_and_hears_a_wait() {
    let around = with_player("Mode: never\n");
    assert_eq!(ask(&around, "GET /buffering"), said(OK, "Mode: never\n"));
    for query in ["", "&ms=1", "&ms=120000"] {
        assert_eq!(
            ask(&around, &format!("POST /buffering?action=stall{query}")),
            done()
        );
    }
    assert_eq!(
        *around.ordered.borrow(),
        [8000, 1, 120_000].map(Command::Stall)
    );
    let usage = "usage: POST /buffering?action=stall&ms=1..120000 (default 8000)\n";
    for query in [
        "",
        "action=x",
        "ms=5",
        "action=stall&ms=0",
        "action=stall&ms=120001",
        "action=stall&ms=",
    ] {
        assert_eq!(
            ask(&around, &format!("POST /buffering?{query}")),
            said(BAD_REQUEST, usage)
        );
    }
}

#[test]
fn a_film_fails_when_told() {
    let around = with_player("");
    let failed = "injected playback decoding failure; one replan, then error\n";
    assert_eq!(ask(&around, "POST /fault/playback"), said(OK, failed));
    assert_eq!(*around.ordered.borrow(), [Command::Fail]);
    let around = Fake {
        obeys: Some(Answer::conflict("no\n")),
        ..Fake::default()
    };
    assert_eq!(ask(&around, "POST /fault/playback"), said(CONFLICT, "no\n"));
}

#[test]
fn without_a_player_each_says_so_in_its_own_words() {
    let around = Fake::default();
    let pipeline = "no active player pipeline\n";
    let page = "no active player page\n";
    let player = "no active player\n";
    for (line, text) in [
        ("POST /seek?seconds=1", pipeline),
        ("POST /playback?state=play", pipeline),
        ("POST /fault/playback", pipeline),
        ("GET /captions", page),
        ("POST /captions?action=off", page),
        ("GET /audio-track", player),
        ("GET /audio-track?ordinal=0", player),
        ("GET /buffering", player),
        ("POST /buffering?action=stall", player),
    ] {
        assert_eq!(ask(&around, line), said(CONFLICT, text), "{line}");
    }
}

#[test]
fn a_busy_window_keeps_the_player_from_answering() {
    let around = Fake {
        is_busy: true,
        ..Fake::default()
    };
    for line in [
        "POST /seek?seconds=1",
        "GET /captions",
        "GET /audio-track",
        "GET /buffering",
        "GET /start-budget",
        "GET /seek-watchdog",
    ] {
        assert_eq!(ask(&around, line), said(UNAVAILABLE, "busy\n"), "{line}");
    }
}

// ---- What the next films do differently

#[test]
fn the_delivery_is_forced_until_it_is_auto_again() {
    let around = Fake::default();
    let mode = |mode: &str| {
        let text = format!("Delivery mode: {mode}; applies to the next playback attempt\n");
        said(OK, &text)
    };
    assert_eq!(ask(&around, "GET /delivery"), mode("auto"));
    assert_eq!(settings(&around).delivery, DeliveryChoice::Auto);
    for (word, choice) in [
        ("hls", DeliveryChoice::Hls),
        ("hls-h264", DeliveryChoice::HlsH264),
        ("progressive", DeliveryChoice::Progressive),
        ("auto", DeliveryChoice::Auto),
        ("hls", DeliveryChoice::Hls),
    ] {
        assert_eq!(
            ask(&around, &format!("POST /delivery?mode={word}")),
            mode(word)
        );
        assert_eq!(settings(&around).delivery, choice);
    }
    assert_eq!(
        log(&around)[0],
        "Debug delivery mode: hls; applies to the next playback attempt"
    );
    let refused = said(
        BAD_REQUEST,
        "mode must be hls, hls-h264, progressive or auto\n",
    );
    for query in [
        "",
        "mode=",
        "mode=HLS",
        "mode=off",
        "mode=hls+",
        "mode=+hls",
        "mode=remux",
        "mode=auto&x=1",
    ] {
        assert_eq!(ask(&around, &format!("POST /delivery?{query}")), refused);
    }
    assert_eq!(ask(&around, "GET /delivery"), mode("hls"));
    assert_eq!(
        ask(&around, "GET /delivery?mode=auto"),
        said(BAD_REQUEST, "delivery status takes no query keys\n")
    );
}

#[test]
fn huitzilav_reads_the_files_and_another_library_the_playlists_once_it_is_switched_on() {
    let around = Fake::default();
    let status = |mode: &str| {
        said(
            OK,
            &format!("packet-source={mode}; library.dll not packaged\n"),
        )
    };
    assert_eq!(ask(&around, "GET /packet-source"), status("files"));
    assert!(!settings(&around).ffmpeg_reads_files && settings(&around).packets.is_none());
    let set = "packet-source=on; applies to the next playback attempt";
    assert_eq!(
        ask(&around, "POST /packet-source?mode=on"),
        said(OK, &format!("{set}\n"))
    );
    assert_eq!(
        log(&around),
        ["Debug packet-source: on; applies to the next playback attempt"]
    );
    let refused = said(BAD_REQUEST, "mode must be on, files or off\n");
    for query in ["", "mode=", "mode=On", "mode=auto", "mode=off&x=1"] {
        assert_eq!(
            ask(&around, &format!("POST /packet-source?{query}")),
            refused
        );
    }
    assert_eq!(ask(&around, "GET /packet-source"), status("on"));
    assert_eq!(settings(&around).packets.unwrap().functions, 7);
    assert!(!settings(&around).ffmpeg_reads_files);
    ask(&around, "POST /packet-source?mode=off");
    assert_eq!(ask(&around, "GET /packet-source"), status("off"));
    assert!(settings(&around).ffmpeg_reads_files && settings(&around).packets.is_none());
    ask(&around, "POST /packet-source?mode=files");
    assert!(!settings(&around).ffmpeg_reads_files && settings(&around).packets.is_none());
    assert_eq!(
        ask(&around, "GET /packet-source?x=1"),
        said(BAD_REQUEST, "packet-source status takes no query keys\n")
    );
}

#[test]
fn a_mount_has_another_limit_and_hangs_once() {
    let around = with_player("mount: remaining=1 ms\n");
    let at_first = "start-budget=45s (default) hang=none\nmount: remaining=1 ms\n";
    assert_eq!(ask(&around, "GET /start-budget"), said(OK, at_first));
    assert_eq!(settings(&around).switches().start_budget_ms, 45_000);
    assert_eq!(
        ask(&around, "POST /start-budget?seconds=5"),
        said(OK, "start-budget=5s hang=none\n")
    );
    assert_eq!(settings(&around).switches().start_budget_ms, 5000);
    assert_eq!(
        ask(&around, "POST /start-budget?hang=open"),
        said(OK, "start-budget=5s hang=open\n")
    );
    assert_eq!(
        log(&around)[1],
        "Debug start budget: start-budget=5s hang=open"
    );
    assert_eq!(around.switches.take_hang(), Some(Hang::Open));
    assert_eq!(around.switches.take_hang(), None);
    ask(&around, "POST /start-budget?hang=ready");
    assert_eq!(around.switches.take_hang(), Some(Hang::Ready));
    ask(&around, "POST /start-budget?hang=ready");
    assert_eq!(
        ask(&around, "POST /start-budget?hang=none&seconds=default"),
        said(OK, "start-budget=45s (default) hang=none\n")
    );
    assert_eq!(around.switches.take_hang(), None);
}

#[test]
fn a_seek_has_another_limit_and_hangs_once() {
    let around = with_player("seek: none remount_spent=False\n");
    let at_first = "seek-watchdog=15s (default) hang=none\nseek: none remount_spent=False\n";
    assert_eq!(ask(&around, "GET /seek-watchdog"), said(OK, at_first));
    assert!(!around.switches.take_seek_hang());
    assert_eq!(
        ask(&around, "POST /seek-watchdog?seconds=5&hang=once"),
        said(OK, "seek-watchdog=5s hang=once\n")
    );
    assert_eq!(settings(&around).switches().seek_watchdog_ms, 5000);
    assert_eq!(
        log(&around),
        ["Debug seek watchdog: seek-watchdog=5s hang=once"]
    );
    assert!(around.switches.take_seek_hang() && !around.switches.take_seek_hang());
    ask(&around, "POST /seek-watchdog?hang=once");
    ask(&around, "POST /seek-watchdog?hang=none");
    assert!(!around.switches.take_seek_hang());
}

#[test]
fn a_limit_or_a_hang_that_is_none_changes_neither() {
    let around = Fake::default();
    let start = "usage: POST /start-budget?seconds={1..120|default}&hang={none|open|ready}\n";
    let seek = "usage: POST /seek-watchdog?seconds={1..120|default}&hang={none|once}\n";
    for query in [
        "",
        "x=1",
        "seconds=0",
        "seconds=121",
        "seconds=-1",
        "seconds=",
        "seconds=5s",
        "hang=",
        "hang=forever",
        "seconds=5&hang=forever",
        "seconds=121&hang=none",
        "seconds=5&x=1",
    ] {
        for (path, usage) in [("start-budget", start), ("seek-watchdog", seek)] {
            assert_eq!(
                ask(&around, &format!("POST /{path}?{query}")),
                said(BAD_REQUEST, usage),
                "{query}"
            );
        }
    }
    assert!(log(&around).is_empty());
    let start = "start-budget=45s (default) hang=none\nmount: none\n";
    assert_eq!(ask(&around, "GET /start-budget"), said(OK, start));
    let seek = "seek-watchdog=15s (default) hang=none\nseek: none\n";
    assert_eq!(ask(&around, "GET /seek-watchdog"), said(OK, seek));
    let usage = "usage: GET /start-budget or POST /start-budget?seconds={1..120|default}&hang={none|open|ready}\n";
    assert_eq!(
        ask(&around, "GET /start-budget?x=1"),
        said(BAD_REQUEST, usage)
    );
    let usage = "usage: GET /seek-watchdog or POST /seek-watchdog?seconds={1..120|default}&hang={none|once}\n";
    assert_eq!(
        ask(&around, "GET /seek-watchdog?x=1"),
        said(BAD_REQUEST, usage)
    );
}
