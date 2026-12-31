//! What is read of the film that plays, and what is done to it from outside.

use super::*;
use crate::debug_server::answer::CONFLICT;
use crate::debug_server::stage_probes::NoGpu;

fn playing(says: &str) -> Fake {
    Fake {
        player: Some(Said::This(says.to_owned())),
        ..Fake::default()
    }
}

fn log(around: &Fake) -> Vec<String> {
    around.log.borrow().clone()
}

// ---- The statistics

#[test]
fn the_statistics_are_every_row() {
    let around = playing("4K");
    let read = || ask(&around, "GET /stats");
    assert_eq!(read(), said(OK, "Video: 4K\nCPU: 1\n"));
    around.media.hidden.hide("cpu");
    assert_eq!(read(), said(OK, "Video: 4K\nCPU: 1 [hidden]\n"));
    around.media.hidden.show_only("cpu");
    assert_eq!(read(), said(OK, "Video: 4K [hidden]\nCPU: 1\n"));
    let without = Fake::default();
    let nobody = said(CONFLICT, "no active player page\n");
    assert_eq!(ask(&without, "GET /stats"), nobody);
    let busy = Fake {
        is_busy: true,
        ..Fake::default()
    };
    assert_eq!(ask(&busy, "GET /stats"), said(UNAVAILABLE, "busy\n"));
}

#[test]
fn the_pane_leaves_rows_out() {
    let around = playing("4K");
    let get = |around: &Fake| ask(around, "GET /stats-rows");
    let post = |around: &Fake, query: &str| ask(around, &format!("POST /stats-rows?{query}"));
    let updated = "Overlay rows updated (memory only; resets on app restart)\n";
    assert_eq!(get(&around), said(OK, "Video: on\nCPU: on\n"));
    let hidden = format!("{updated}Video: on\nCPU: off\nUnknown labels: Later row\n");
    assert_eq!(
        post(&around, "action=hide&labels=cpu,Later+row"),
        said(OK, &hidden)
    );
    assert_eq!(get(&around), said(OK, "Video: on\nCPU: off\n"));
    assert_eq!(
        ask(&around, "GET /stats"),
        said(OK, "Video: 4K\nCPU: 1 [hidden]\n")
    );
    let reset = format!("{updated}Video: on\nCPU: on\nUnknown labels: none\n");
    assert_eq!(post(&around, "action=reset"), said(OK, &reset));
    // The pane is told after each change, and only then.
    assert_eq!(*around.done.borrow(), ["other rows", "other rows"]);

    // For the next film, without one.
    let without = Fake::default();
    assert_eq!(get(&without), said(OK, "no active player page\n"));
    let later = format!("{updated}no active player page\nUnknown labels: none\n");
    assert_eq!(
        post(&without, "action=only&labels=Late+frames"),
        said(OK, &later)
    );
    assert!(without.media.hidden.hides("CPU") && !without.media.hidden.hides("late frames"));

    let usage = "expected list|hide <labels>|show <labels>|only <labels>|reset; labels are one non-empty comma-separated argument\n";
    for query in ["", "action=hide", "action=reset&x=1", "action=list&labels="] {
        assert_eq!(post(&around, query), said(BAD_REQUEST, usage), "{query}");
    }
    let twice = said(BAD_REQUEST, "query keys must appear at most once\n");
    assert_eq!(post(&around, "action=list&action=list"), twice);
    let busy = Fake {
        is_busy: true,
        ..Fake::default()
    };
    assert_eq!(get(&busy), said(UNAVAILABLE, "busy\n"));
}

#[test]
fn the_late_pictures_are_told_and_counted_anew() {
    let around = playing("late=2\n");
    let trace = said(OK, "late=2\n");
    assert_eq!(ask(&around, "GET /frame-trace"), trace);
    assert_eq!(ask(&around, "POST /frame-trace?action=reset"), trace);
    assert_eq!(
        *around.done.borrow(),
        ["frame trace false", "frame trace true"]
    );
    let usage = said(
        BAD_REQUEST,
        "usage: GET /frame-trace or POST /frame-trace?action=reset\n",
    );
    for asked in [
        "GET /frame-trace?action=reset",
        "POST /frame-trace",
        "POST /frame-trace?action=clear",
        "POST /frame-trace?action=reset&x=1",
    ] {
        assert_eq!(ask(&around, asked), usage, "{asked}");
    }
    let nobody = said(CONFLICT, "no active player page\n");
    assert_eq!(ask(&Fake::default(), "GET /frame-trace"), nobody);
}

// ---- What the engine says

#[test]
fn the_engines_events_are_logged() {
    let around = Fake::default();
    let events = |rest: &str| ask(&around, &format!("GET /engine-events{rest}"));
    let (off, on) = ("engine-events=off\n", "engine-events=on\n");
    assert_eq!(events(""), said(OK, off));
    assert_eq!(events("?on=1"), said(OK, on));
    assert_eq!(events(""), said(OK, on));
    assert_eq!(events("?on=0"), said(OK, off));
    let lines = ["Debug engine-events: on", "Debug engine-events: off"];
    assert_eq!(log(&around), lines);
    let told = ["log engine events true", "log engine events false"];
    assert_eq!(*around.media.done.borrow(), told);
    let usage = said(BAD_REQUEST, "usage: GET /engine-events[?on=1|0]\n");
    for query in ["?on=", "?on=on", "?on=1&x=1", "?x=1"] {
        assert_eq!(events(query), usage);
    }
    let twice = said(BAD_REQUEST, "query keys must appear at most once\n");
    assert_eq!(events("?on=1&on=1"), twice);
}

#[test]
fn a_library_that_cannot_log_events_leaves_the_switch() {
    for (why, code) in [
        (NoGpu::Library, "0x80131524"),
        (NoGpu::Function, "0x80131523"),
        (NoGpu::Refused(0x8000_FFFF_u32 as i32), "0x8000FFFF"),
    ] {
        let mut around = Fake::default();
        around.media.no_gpu = Some(why);
        let text = format!("engine-events failed hr={code}\n");
        let failed = said(FAILED, &text);
        assert_eq!(ask(&around, "GET /engine-events?on=1"), failed);
        assert_eq!(log(&around), [""; 0]);
        let off = said(OK, "engine-events=off\n");
        assert_eq!(ask(&around, "GET /engine-events"), off);
    }
}

// ---- The tone map's stage

#[test]
fn the_next_films_stage_is_timed() {
    let around = Fake::default();
    let off = "gpu-timing=off (next playback; Stage GPU row)\n";
    assert_eq!(ask(&around, "GET /gpu-timing"), said(OK, off));
    let done = "gpu-timing=on (applies to the next playback; active stage unchanged)\n";
    assert_eq!(ask(&around, "POST /gpu-timing?mode=on"), said(OK, done));
    let on = "gpu-timing=on (next playback; Stage GPU row)\n";
    assert_eq!(ask(&around, "GET /gpu-timing"), said(OK, on));
    ask(&around, "POST /gpu-timing?mode=off");
    assert_eq!(ask(&around, "GET /gpu-timing"), said(OK, off));
    let line = |word| format!("debug: stage GPU timing {word} for next playback");
    assert_eq!(log(&around), [line("on"), line("off")]);
    let told = around.media.done.borrow();
    assert_eq!(*told, ["time stage true", "time stage false"]);

    let usage = said(BAD_REQUEST, "usage: GET /gpu-timing\n");
    assert_eq!(ask(&around, "GET /gpu-timing?mode=on"), usage);
    let usage = said(BAD_REQUEST, "usage: POST /gpu-timing?mode=on|off\n");
    for query in ["", "?mode=", "?mode=ON", "?mode=on&x=1", "?x=on"] {
        assert_eq!(ask(&around, &format!("POST /gpu-timing{query}")), usage);
    }
}

#[test]
fn a_stage_that_cannot_be_timed_leaves_the_switch() {
    for (why, text) in [
        (NoGpu::Library, "native DLL missing"),
        (
            NoGpu::Function,
            "requires a debug native build with stage-timing",
        ),
        (NoGpu::Refused(0x8007_0057_u32 as i32), "0x80070057"),
    ] {
        let mut around = Fake::default();
        around.media.no_gpu = Some(why);
        let text = format!("GPU timing unavailable ({text})\n");
        let refused = ask(&around, "POST /gpu-timing?mode=on");
        assert_eq!(refused, said(UNAVAILABLE, &text));
        assert!(!around.media.films.read(|set| set.times_stage));
        assert_eq!(log(&around), [""; 0]);
    }
}

#[test]
fn the_bench_reports_and_logs_its_lines() {
    let around = Fake::default();
    let report = |frames| said(OK, &format!("frames={frames}\r\n\n  4K: 1 ms\n"));
    assert_eq!(ask(&around, "POST /tonemap-bench"), report(60));
    assert_eq!(ask(&around, "POST /tonemap-bench?frames=240"), report(240));
    assert_eq!(log(&around)[..2], ["debug: frames=60", "debug: 4K: 1 ms"]);
    let bad = said(
        BAD_REQUEST,
        "frames: 1-240 timed applies per arm (default 60)\n",
    );
    for query in ["frames=0", "frames=241", "frames=", "frames=+5", "x=1"] {
        assert_eq!(ask(&around, &format!("POST /tonemap-bench?{query}")), bad);
    }
    around.media.films.set(|set| set.times_stage = true);
    let timed = said(CONFLICT, "turn gpu-timing off first\n");
    assert_eq!(ask(&around, "POST /tonemap-bench"), timed);
}

#[test]
fn the_bench_wants_no_player_and_its_library() {
    let screen = Screen {
        player: Some(Default::default()),
        ..Screen::default()
    };
    let around = Fake {
        screens: vec![(0, screen)].into(),
        ..Fake::default()
    };
    let busy = said(CONFLICT, "leave the player first\n");
    assert_eq!(ask(&around, "POST /tonemap-bench"), busy);
    for (why, text) in [
        (NoGpu::Library, "native DLL missing"),
        (
            NoGpu::Function,
            "requires a debug native build with stage-timing",
        ),
    ] {
        let mut around = Fake::default();
        around.media.no_gpu = Some(why);
        let text = format!("tonemap bench unavailable ({text})\n");
        assert_eq!(ask(&around, "POST /tonemap-bench"), said(OK, &text));
        assert_eq!(log(&around), [format!("debug: {}", text.trim())]);
    }
}

// ---- Subtitles by hand

const USAGE: &str = "usage: GET /suboverlay | GET /suboverlay?events=1..500 (bitmap sink events since the last bind) | POST /suboverlay?action=load&url=<http(s) url>[&font=<http(s) url>...] | POST /suboverlay?action=clear | POST /suboverlay?action=renderer&name=libass|ass-rs (from the next load on)\n";

#[test]
fn the_layer_says_what_it_counts() {
    let around = playing("overlay\n");
    let all = said(OK, "overlay\nrenderers\n");
    assert_eq!(ask(&around, "GET /suboverlay"), all);
    let nobody = said(CONFLICT, "no active player page\n");
    assert_eq!(ask(&Fake::default(), "GET /suboverlay"), nobody);
    let quiet = Fake {
        player: Some(Said::Nothing),
        ..Fake::default()
    };
    assert_eq!(ask(&quiet, "GET /suboverlay"), said(OK, "renderers\n"));
    // Reading chooses nothing.
    assert_eq!(*around.media.done.borrow(), [""; 0]);
    let mut without = playing("overlay\n");
    without.media.no_gpu = Some(NoGpu::Function);
    assert_eq!(ask(&without, "GET /suboverlay"), said(OK, "overlay\n"));
    for query in ["x=1", "events=1&x=1"] {
        let answer = ask(&around, &format!("GET /suboverlay?{query}"));
        assert_eq!(answer, said(BAD_REQUEST, USAGE), "{query}");
    }
}

#[test]
fn the_last_pictures_are_listed() {
    let mut around = Fake::default();
    for (count, events) in [("", 50), ("1", 1), ("500", 500), ("007", 7)] {
        let answer = ask(&around, &format!("GET /suboverlay?events={count}"));
        assert_eq!(answer, said(OK, &format!("events={events}\n")));
    }
    for count in ["0", "501", "0001", "-1", "+1", "x", "%201"] {
        let answer = ask(&around, &format!("GET /suboverlay?events={count}"));
        assert_eq!(answer, said(BAD_REQUEST, USAGE), "{count}");
    }
    around.media.no_gpu = Some(NoGpu::Function);
    let old = "bale_gpu.dll has no bitmap event log (needs a debug-probes build)\n";
    let answer = ask(&around, "GET /suboverlay?events=1");
    assert_eq!(answer, said("501 Not Implemented", old));
    around.media.no_gpu = Some(NoGpu::Library);
    let answer = ask(&around, "GET /suboverlay?events=1");
    assert_eq!(answer, said(FAILED, "bitmap events failed hr=0x80131524\n"));
}

/// Also before the first film: nobody has to play one.
#[test]
fn the_renderer_is_chosen_for_the_next_load() {
    for (name, renderer) in [("libass", "Libass"), ("ass-rs", "AssRs")] {
        let around = Fake::default();
        let answer = ask(
            &around,
            &format!("POST /suboverlay?action=renderer&name={name}"),
        );
        let text = format!(
            "{name} draws the subtitles from the next load on: pick another subtitle track and this one again, or open a film\nrenderers\n"
        );
        assert_eq!(answer, said(OK, &text));
        assert_eq!(
            *around.media.done.borrow(),
            [format!("draw with {renderer}")]
        );
        assert_eq!(log(&around), [format!("Debug suboverlay: renderer {name}")]);
        assert_eq!(*around.drawn.borrow(), []);
    }
    let mut around = Fake::default();
    around.media.no_gpu = Some(NoGpu::Function);
    let line = "POST /suboverlay?action=renderer&name=ass-rs";
    let old = "bale_gpu.dll has no choice of a renderer (needs a debug-probes build)\n";
    assert_eq!(ask(&around, line), said("501 Not Implemented", old));
    around.media.no_gpu = Some(NoGpu::Library);
    let failed = "subtitle renderer failed hr=0x80131524\n";
    assert_eq!(ask(&around, line), said(FAILED, failed));
}

#[test]
fn a_subtitle_file_is_drawn_with_its_fonts() {
    let mut around = playing("overlay\n");
    around.media.files = vec![
        ("http://a.test/x.vtt?k=1", b"\xEF\xBB\xBFWEBVTT"),
        ("http://a.test/f/A%20B.ttf", b"one"),
        ("http://a.test/c.otf", b"two"),
    ];
    let line = "POST /suboverlay?action=load&url=http%3A%2F%2Fa.test%2Fx.vtt%3Fk%3D1%23end\
                &font=http://a.test/f/A%2520B.ttf&font=http://a.test/c.otf";
    assert_eq!(ask(&around, line), said(OK, "Loaded: fonts=2\noverlay\n"));
    let given = Subtitles {
        format: 2,
        script: "WEBVTT".to_owned(),
        fonts: vec![
            ("A B.ttf".to_owned(), b"one".to_vec()),
            ("c.otf".to_owned(), b"two".to_vec()),
        ],
    };
    assert_eq!(*around.drawn.borrow(), [Some(given)]);
    assert_eq!(
        log(&around),
        [
            "Debug suboverlay: load fonts=2",
            "Debug suboverlay: load format=2 bytes=9 result=200"
        ]
    );
    let sizes = around.media.done.borrow();
    let largest = |bytes: usize| format!("download up to {bytes}");
    assert_eq!(
        *sizes,
        [largest(8 << 20), largest(32 << 20), largest(32 << 20)]
    );
}

#[test]
fn subtitles_are_taken_away() {
    let around = playing("overlay\n");
    let cleared = ask(&around, "POST /suboverlay?action=clear");
    assert_eq!(cleared, said(OK, "Cleared\noverlay\n"));
    assert_eq!(*around.drawn.borrow(), [None]);
    assert_eq!(log(&around), ["Debug suboverlay: clear"]);
    let nobody = said(CONFLICT, "no active player page\n");
    let without = Fake::default();
    assert_eq!(ask(&without, "POST /suboverlay?action=clear"), nobody);
}

#[test]
fn what_is_no_subtitle_file_is_refused() {
    let around = playing("");
    let fonts = "&font=http://a.test/f".repeat(17);
    for query in [
        "",
        "action=",
        "action=clear&url=http://a.test/x",
        "action=clear&action=clear",
        "action=clear&name=libass",
        "action=renderer",
        "action=renderer&name=",
        "action=renderer&name=Libass",
        "action=renderer&name=libass&name=ass-rs",
        "action=renderer&name=libass&url=http://a.test/x",
        "action=load&url=http://a.test/x&name=libass",
        "action=load",
        "action=load&url=http://a.test/x&url=http://a.test/y",
        "action=load&url=x.srt",
        "action=load&url=file:///x.srt",
        "action=load&url=http://u:p@a.test/x.srt",
        "action=load&url=http://a.test/x&font=x.ttf",
        "action=load&url=http://a.test/x&other=1",
        &format!("action=load&url=http://a.test/x{fonts}"),
    ] {
        let answer = ask(&around, &format!("POST /suboverlay?{query}"));
        assert_eq!(answer, said(BAD_REQUEST, USAGE), "{query}");
    }
    assert_eq!(log(&around), [""; 0]);
}

#[test]
fn a_file_that_does_not_come_or_cannot_be_drawn_says_why() {
    let mut around = playing("");
    let load = |around: &Fake| {
        let line = "POST /suboverlay?action=load&url=http://a.test/x&font=http://a.test/f";
        ask(around, line)
    };
    let gateway = |text| said("502 Bad Gateway", text);
    let none = gateway("subtitle download failed: HTTP 404\n");
    assert_eq!(load(&around), none);
    around.media.files.push(("http://a.test/x", b"x"));
    assert_eq!(load(&around), gateway("font 1 download failed: HTTP 404\n"));
    around.media.files.push(("http://a.test/f", b"f"));
    around.draws = 0x8007_139F_u32 as i32;
    let no_film = said(CONFLICT, "no active player pipeline\n");
    assert_eq!(load(&around), no_film);
    around.draws = 0x8000_4005_u32 as i32;
    let failed = "subtitle overlay load failed hr=0x80004005\n";
    assert_eq!(load(&around), said(FAILED, failed));
    let last = log(&around).pop().unwrap();
    assert_eq!(last, "Debug suboverlay: load format=0 bytes=1 result=500");

    // Nothing is fetched for nobody.
    around.player = None;
    around.media.done.borrow_mut().clear();
    let nobody = said(CONFLICT, "no active player page\n");
    assert_eq!(load(&around), nobody);
    assert_eq!(*around.media.done.borrow(), [""; 0]);
}
