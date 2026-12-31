//! The player's commands, and the switches of how a play is asked for.

use super::run::{FINE, assert_asks, assert_refuses, assert_refuses_words, run};

#[test]
fn it_drives_the_player() {
    assert_asks(&[
        ("play", "POST /playback 15s state=play"),
        ("pause", "POST /playback 15s state=pause"),
        ("toggle", "POST /playback 15s state=toggle"),
        ("seek 0", "POST /seek 45s seconds=0 pause=false"),
        (
            "seek 123.456 pause",
            "POST /seek 45s seconds=123.456 pause=true",
        ),
        ("audio-track", "GET /audio-track 5s"),
        ("audio-track 2", "GET /audio-track 45s ordinal=2"),
        ("captions", "GET /captions 5s"),
        ("captions cc", "POST /captions 45s action=cc"),
        ("captions cc4", "POST /captions 45s action=cc4"),
        ("captions off", "POST /captions 45s action=off"),
    ]);
    assert_refuses(&[
        "seek",
        "seek -1",
        "seek NaN",
        "seek 1,5",
        "seek 1 play",
        "seek 1 pause now",
        "audio-track first",
        "audio-track 1 2",
        "captions cc5",
        "captions on",
        "captions off now",
    ]);
    for command in ["pause", "toggle"] {
        let ran = run(&[command, "now"], &FINE);
        assert_eq!((ran.exit, ran.asked.len()), (2, 0));
        assert_eq!(
            ran.error,
            "usage: scripts/bale-debug.sh {play|pause|toggle}\n"
        );
    }
}

#[test]
fn it_reads_the_players_numbers() {
    assert_asks(&[
        ("stats", "GET /stats 5s"),
        ("frame-trace", "GET /frame-trace 5s"),
        ("frame-trace reset", "POST /frame-trace 5s action=reset"),
        ("stats-rows", "GET /stats-rows 5s"),
        ("stats-rows list", "GET /stats-rows 5s"),
        ("stats-rows reset", "POST /stats-rows 5s action=reset"),
        ("threads", "GET /threads 40s"),
        ("threads 30", "GET /threads 40s seconds=30"),
        ("ui-delay", "GET /ui-delay 45s"),
        ("ui-delay 1", "GET /ui-delay 45s seconds=1"),
    ]);
    // The app splits the labels: one of them may have a space or a bracket.
    for action in ["hide", "show", "only"] {
        let ran = run(
            &["stats-rows", action, "Read-ahead, Dropped (engine)"],
            &FINE,
        );
        let asked =
            format!("POST /stats-rows 5s action={action} labels=Read-ahead, Dropped (engine)");
        assert_eq!(ran.asked, [asked]);
    }
    assert_refuses(&[
        "stats now",
        "frame-trace clear",
        "frame-trace reset now",
        "threads 0",
        "threads 31",
        "ui-delay 05",
        "stats-rows ''",
        "stats-rows drop",
        "stats-rows list all",
        "stats-rows reset all",
        "stats-rows hide",
        "stats-rows hide ''",
        "stats-rows hide a b",
    ]);
    for labels in ["a,,b", "a, ,b", ",a", "a,", "a\nb"] {
        assert_refuses_words(&["stats-rows", "only", labels]);
    }
}

#[test]
fn a_switch_is_read_without_an_argument_and_set_by_its_words() {
    for (switch, key, words) in [
        ("delivery", "mode", "hls hls-h264 progressive auto"),
        ("packet-source", "mode", "files on off"),
        ("frame-log", "mode", "on off"),
        ("engine-target", "mode", "auto default bgra rgb10 fp16"),
        ("output-depth", "mode", "display source"),
        ("av1-decoder", "mode", "dav1d rav1g"),
        ("av1-claim", "height", "1080 2160 2160-dav1d"),
        ("network-limits", "mode", "on off default"),
        ("display-match", "mode", "on off"),
    ] {
        assert_asks(&[(switch, &format!("GET /{switch} 5s"))]);
        for word in words.split(' ') {
            let asked = format!("POST /{switch} 5s {key}={word}");
            assert_asks(&[(&format!("{switch} {word}"), &asked)]);
        }
        let first = words.split(' ').next().unwrap();
        for wrong in ["ON", &format!("{first} {first}")] {
            assert_refuses(&[&format!("{switch} {wrong}")]);
        }
    }
    assert_asks(&[
        ("network-limits status", "GET /network-limits 5s"),
        ("display-match status", "GET /display-match 5s"),
        ("hdr status", "GET /hdr 5s"),
        ("hdr pretend", "POST /hdr 5s mode=pretend"),
        ("hdr off", "POST /hdr 5s mode=off"),
        ("engine-events", "GET /engine-events 5s"),
        ("engine-events on", "GET /engine-events 5s on=1"),
        ("engine-events off", "GET /engine-events 5s on=0"),
        ("gpu-timing", "GET /gpu-timing"),
        ("gpu-timing on", "POST /gpu-timing?mode=on"),
        ("gpu-timing off", "POST /gpu-timing?mode=off"),
    ]);
    assert_refuses(&[
        "hdr",
        "hdr on",
        "hdr pretend now",
        "engine-events 1",
        "gpu-timing ON",
        "gpu-timing ''",
        "gpu-timing on&extra=1",
        "gpu-timing on off",
        "output-depth ''",
        "delivery ''",
    ]);
}

#[test]
fn it_sets_limits_and_makes_the_network_fail() {
    assert_asks(&[
        ("start-budget", "GET /start-budget 5s"),
        (
            "start-budget seconds=20 hang=open",
            "POST /start-budget 5s seconds=20 hang=open",
        ),
        (
            "start-budget hang=ready",
            "POST /start-budget 5s hang=ready",
        ),
        ("seek-watchdog", "GET /seek-watchdog 5s"),
        (
            "seek-watchdog seconds=default hang=once",
            "POST /seek-watchdog 5s seconds=default hang=once",
        ),
        ("media-fault", "GET /media-fault 5s"),
        ("media-fault outage=0", "POST /media-fault 5s outage=0"),
        ("media-fault server=120", "POST /media-fault 5s server=120"),
        ("media-fault hang=30", "POST /media-fault 5s hang=30"),
        (
            "media-fault outage=40 empty-tail=3",
            "POST /media-fault 5s outage=40 empty-tail=3",
        ),
        ("buffering", "GET /buffering 5s"),
        ("buffering stall", "POST /buffering?action=stall&ms=8000 5s"),
        (
            "buffering stall 6000",
            "POST /buffering?action=stall&ms=6000 5s",
        ),
        ("speed", "GET /speed 10s"),
        ("speed check", "POST /speed?mode=check 40s"),
        ("speed test", "POST /speed?mode=test 40s"),
    ]);
    assert_refuses(&[
        "start-budget 20",
        "start-budget seconds=",
        "start-budget hang=once",
        "seek-watchdog hang=open",
        "seek-watchdog seconds=-1",
        "media-fault ''",
        "media-fault outage",
        "media-fault outage=-1",
        "media-fault outage=1000",
        "media-fault outage=4&x=1",
        "media-fault drop=1",
        "media-fault empty-tail",
        "media-fault empty-tail=100",
        "media-fault outage=4 tail=2",
        "buffering stop",
        "speed fast",
    ]);
}

#[test]
fn it_draws_a_subtitle_file_over_the_film() {
    assert_asks(&[
        ("suboverlay", "GET /suboverlay 5s"),
        ("suboverlay stats", "GET /suboverlay 5s"),
        ("suboverlay clear", "POST /suboverlay 5s action=clear"),
        (
            "suboverlay renderer ass-rs",
            "POST /suboverlay 5s action=renderer name=ass-rs",
        ),
        (
            "suboverlay renderer libass",
            "POST /suboverlay 5s action=renderer name=libass",
        ),
        ("suboverlay events", "GET /suboverlay 5s events=50"),
        ("suboverlay events 1", "GET /suboverlay 5s events=1"),
        ("suboverlay events 007", "GET /suboverlay 5s events=7"),
        ("suboverlay events 500", "GET /suboverlay 5s events=500"),
        // Bale gives each file 30 s.
        (
            "suboverlay load http://a/film.ass",
            "POST /suboverlay 40s action=load url=http://a/film.ass",
        ),
        (
            "suboverlay load http://a/film.ass http://a/1.ttf http://a/2.ttf",
            "POST /suboverlay 100s action=load url=http://a/film.ass font=http://a/1.ttf font=http://a/2.ttf",
        ),
    ]);
    assert_refuses(&[
        "suboverlay stats now",
        "suboverlay clear now",
        "suboverlay draw",
        "suboverlay renderer",
        "suboverlay renderer vlc",
        "suboverlay renderer libass now",
        "suboverlay load",
        "suboverlay events 0",
        "suboverlay events 501",
        "suboverlay events x",
        "suboverlay events 1 2",
    ]);
}
