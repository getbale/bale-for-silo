//! What the debug server has the next films decoded and shown with.

use bale_core::engine_output::Ceiling;

use super::*;
use crate::debug_server::av1::Rav1gFound;
use crate::player_host::debug::Settings;

fn log(around: &Fake) -> Vec<String> {
    around.log.borrow().clone()
}

/// As an attempt that begins now has them.
fn settings(around: &Fake) -> Settings {
    let mut settings = Settings::default();
    around.media.films.put_into(&mut settings);
    settings
}

#[test]
fn without_a_word_films_are_a_viewers() {
    let here = settings(&Fake::default());
    let viewers = Settings::default();
    assert_eq!(here.switches(), viewers.switches());
    assert!(here.claims.asks_rav1g() && here.claims.has_display_output);
    assert!(!here.claims.claims_4k_with_dav1d && !here.tuning.frame_log);
    assert!(here.overrides.rav1g.is_empty() && here.overrides.engine_target.is_none());
    assert_eq!(here.overrides.output_depth, Ceiling::Display);
}

/// A switch with one key: its words, and what it refuses.
struct Plain {
    path: &'static str,
    key: &'static str,
    values: &'static [&'static str],
    /// Between the word and the end of the answer.
    says: fn(&str) -> String,
    logs: fn(&str) -> String,
    refuses: &'static str,
    usage: Option<&'static str>,
}

const SWITCHES: &[Plain] = &[
    Plain {
        path: "display-match",
        key: "mode",
        values: &["on", "off"],
        says: |mode| format!("Display match: {mode}; applies to the next playback attempt\n"),
        logs: |mode| format!("Debug display match: {mode}; applies to the next playback attempt"),
        refuses: "mode must be on or off\n",
        usage: None,
    },
    Plain {
        path: "hdr",
        key: "mode",
        values: &["pretend", "off"],
        says: |mode| format!("HDR mode: {mode}; applies to the next playback attempt\n"),
        logs: |mode| format!("Debug HDR mode: {mode}; applies to the next playback attempt"),
        refuses: "mode must be pretend or off\n",
        usage: None,
    },
    Plain {
        path: "frame-log",
        key: "mode",
        values: &["on", "off"],
        says: |mode| format!("frame-log={mode}\n"),
        logs: |mode| format!("Debug frame log: {mode}; applies to the next playback attempt"),
        refuses: "mode must be on or off\n",
        usage: Some("usage: GET /frame-log or POST /frame-log?mode={on|off}\n"),
    },
    Plain {
        path: "engine-target",
        key: "mode",
        values: &["bgra", "fp16", "rgb10", "auto"],
        says: |mode| format!("engine-target={mode}\n"),
        logs: |mode| {
            format!("Debug engine target: {mode}; applies to the next engine playback attempt")
        },
        refuses: "mode must be bgra, rgb10 or fp16\n",
        usage: Some(
            "usage: GET /engine-target or POST /engine-target?mode={auto|bgra|rgb10|fp16}\n",
        ),
    },
    Plain {
        path: "output-depth",
        key: "mode",
        values: &["source", "display"],
        says: |mode| format!("output-depth={mode}\n"),
        logs: |mode| format!("Debug output depth: {mode}; applies to the next engine mount"),
        refuses: "mode must be display or source\n",
        usage: Some("usage: GET /output-depth or POST /output-depth?mode={display|source}\n"),
    },
    Plain {
        path: "av1-claim",
        key: "height",
        values: &["1080", "2160-dav1d", "2160"],
        says: |height| format!("av1-claim={height}\n"),
        logs: |height| format!("Debug AV1 claim: {height}; applies to the next playback attempt"),
        refuses: "height must be 1080, 2160 or 2160-dav1d\n",
        usage: Some("usage: GET /av1-claim or POST /av1-claim?height={1080|2160|2160-dav1d}\n"),
    },
];

#[test]
fn a_plain_switch_is_set_by_its_words_and_by_no_other() {
    for switch in SWITCHES {
        let Plain { path, key, .. } = *switch;
        let around = Fake::default();
        // The last of its words is what it begins with.
        let mut now = *switch.values.last().unwrap();
        for value in switch.values {
            let get = ask(&around, &format!("GET /{path}"));
            assert_eq!(get, said(OK, &(switch.says)(now)));
            let set = ask(&around, &format!("POST /{path}?{key}={value}"));
            assert_eq!(set, said(OK, &(switch.says)(value)));
            assert_eq!(log(&around).last(), Some(&(switch.logs)(value)));
            now = value;
        }
        let logged = log(&around).len();
        let first = switch.values[0].to_uppercase();
        for slip in [
            String::new(),
            format!("{key}="),
            format!("{key}=status"),
            format!("{key}={first}x"),
            format!("{key}=%20{now}"),
            format!("{key}={now}%20"),
            format!("other={now}"),
        ] {
            let refused = ask(&around, &format!("POST /{path}?{slip}"));
            assert_eq!(refused, said(BAD_REQUEST, switch.refuses), "{path} {slip}");
        }
        let twice = ask(&around, &format!("POST /{path}?{key}={now}&{key}={now}"));
        let expected = if path == "hdr" { OK } else { BAD_REQUEST };
        assert_eq!(twice.0, expected, "{path}");
        let get = ask(&around, &format!("GET /{path}?x=1"));
        match switch.usage {
            Some(usage) => assert_eq!(get, said(BAD_REQUEST, usage)),
            None => assert_eq!(get, said(OK, &(switch.says)(now))),
        }
        assert_eq!(log(&around).len(), logged + usize::from(path == "hdr"));
        assert_eq!(ask(&around, &format!("PUT /{path}")).0, NOT_FOUND);
    }
}

#[test]
fn a_height_is_one_of_three() {
    let around = Fake::default();
    for height in ["720", "4320", "2160p", "02160", "2160.0"] {
        let refused = ask(&around, &format!("POST /av1-claim?height={height}"));
        assert_eq!(refused.0, BAD_REQUEST, "{height}");
    }
    let refused = ask(&around, "POST /av1-claim?height=2160&extra=1");
    assert_eq!(refused.0, BAD_REQUEST);
    // An alias of auto.
    let target = ask(&around, "POST /engine-target?mode=default");
    assert_eq!(target, said(OK, "engine-target=auto\n"));
}

#[test]
fn the_switches_reach_the_next_attempt() {
    let around = Fake::default();
    for command in [
        "display-match?mode=on",
        "hdr?mode=pretend",
        "frame-log?mode=on",
        "engine-target?mode=fp16",
        "output-depth?mode=source",
        "av1-claim?height=2160-dav1d",
        "av1-decoder?mode=dav1d",
        "rav1g-tune?perf=on&display=off",
        "ffmpeg-tune?openat=exact&prefetch=4&decoder=system",
    ] {
        assert_eq!(ask(&around, &format!("POST /{command}")).0, OK, "{command}");
    }
    let here = settings(&around);
    assert!(here.matches_frame_rate && here.tuning.frame_log);
    let claims = &here.claims;
    assert_eq!(claims.av1_max_height, 2160);
    assert!(claims.claims_4k_with_dav1d && claims.pretends_hdr);
    assert!(claims.av1_decoder == "dav1d" && !claims.has_display_output);
    let overrides = &here.overrides;
    let target = overrides.engine_target.as_ref().unwrap();
    assert_eq!((target.code, target.name.as_str()), (1, "fp16"));
    assert_eq!(overrides.output_depth, Ceiling::Source);
    let option = |name: &str, value: &str| (name.to_owned(), value.to_owned());
    let expected = [
        option("bale_rav1g_perf", "1"),
        option("bale_rav1g_display", "0"),
    ];
    assert_eq!(overrides.rav1g, expected);
    assert_eq!(here.tuning.older_reader, Some(4));
    assert_eq!(here.tuning.decoder, "system");
    let switches = here.switches();
    assert_eq!(switches.opens_near, Some(false));
    assert!(switches.pretends_hdr && switches.matches_frame_rate);

    ask(&around, "POST /av1-claim?height=1080");
    let claims = settings(&around).claims;
    assert!(claims.av1_max_height == 1080 && !claims.claims_4k_with_dav1d);
    for (mode, code) in [("bgra", 0), ("rgb10", 2)] {
        ask(&around, &format!("POST /engine-target?mode={mode}"));
        let target = settings(&around).overrides.engine_target;
        assert_eq!(target.map(|target| target.code), Some(code));
    }
}

#[test]
fn ffmpeg_is_tuned_without_a_line_in_the_log() {
    let around = Fake::default();
    let told = |words: &str| {
        let text = format!("FFmpeg tuning: {words}; applies to the next FFmpeg player attempt\n");
        said(OK, &text)
    };
    let plain = "readahead=default readsize=default prefetch=default";
    assert_eq!(ask(&around, "GET /ffmpeg-tune"), told(plain));
    let set = ask(&around, "POST /ffmpeg-tune?ahead=8&readahead=on");
    let expected = "readahead=on readsize=default prefetch=default ahead=8";
    assert_eq!(set, told(expected));
    let (status, text) = ask(&around, "POST /ffmpeg-tune?ahead=9&hdr=maybe");
    assert_eq!(status, BAD_REQUEST);
    assert!(text.starts_with("expected [decoder=auto|system|software|default] "));
    assert!(text.ends_with("maxres/dpb unset)\n") && text.lines().count() == 1);
    let (_, text) = ask(&around, "POST /ffmpeg-tune?ahead=9&ahead=10");
    assert_eq!(text, "query keys must appear at most once\n");
    // Without a key nothing changes, and it isn't a slip.
    assert_eq!(ask(&around, "POST /ffmpeg-tune"), told(expected));
    assert_eq!(ask(&around, "GET /ffmpeg-tune?x=1"), told(expected));
    assert!(log(&around).is_empty());
    let old = Fake {
        media: FakeMedia {
            wrapper: Some("2.1.0-bale.24"),
            ..FakeMedia::default()
        },
        ..Fake::default()
    };
    let (status, text) = ask(&old, "POST /ffmpeg-tune?decoder=auto&tonemap=off");
    assert_eq!(status, BAD_REQUEST);
    assert!(text.starts_with("tonemap requires FFmpegInteropX wrapper 2.1.0-bale.25"));
}

const RAV1G_PLAIN: &str = "rav1g-tune inflight=default perf=default parse=default outtex=default images=default display=default flush=default";

#[test]
fn rav1g_is_tuned_key_by_key() {
    let around = Fake::default();
    let told = |words: &str| said(OK, &format!("{words}\n"));
    assert_eq!(ask(&around, "GET /rav1g-tune"), told(RAV1G_PLAIN));
    let set = ask(
        &around,
        "POST /rav1g-tune?inflight=03&perf=on&parse=2&outtex=12&images=10",
    );
    let expected =
        "rav1g-tune inflight=3 perf=on parse=2 outtex=12 images=10 display=default flush=default";
    assert_eq!(set, told(expected));
    let line = format!("Debug {expected}; applies to the next rav1g playback attempt");
    assert_eq!(log(&around), [line]);
    let options = || -> Vec<String> {
        let options = settings(&around).overrides.rav1g;
        let words = options.iter().map(|(key, value)| format!("{key}={value}"));
        words.collect()
    };
    assert_eq!(
        options(),
        [
            "bale_gpu_decode_inflight=3",
            "bale_rav1g_perf=1",
            "bale_rav1g_parse=2",
            "bale_gpu_output_textures=12",
            "bale_gpu_output_images=10",
        ]
    );
    let all = "inflight=default&perf=default&parse=default&outtex=default&images=default";
    let plain = ask(&around, &format!("POST /rav1g-tune?{all}"));
    assert_eq!(plain, told(RAV1G_PLAIN));
    for (word, option) in [
        ("perf=frames", "bale_rav1g_perf=2"),
        ("perf=off", "bale_rav1g_perf=0"),
        ("display=off", "bale_rav1g_display=0"),
        ("display=on", "bale_rav1g_display=1"),
        ("flush=off", "bale_rav1g_flush=0"),
        ("flush=on", "bale_rav1g_flush=1"),
        ("outtex=0", "bale_gpu_output_textures=0"),
        ("images=0", "bale_gpu_output_images=0"),
    ] {
        let (_, text) = ask(&around, &format!("POST /rav1g-tune?{word}"));
        assert!(text.contains(&format!(" {word}")), "{text}");
        assert_eq!(options(), [option]);
        let is_shown = settings(&around).claims.has_display_output;
        assert_eq!(is_shown, word != "display=off");
        let key = word.split('=').next().unwrap();
        ask(&around, &format!("POST /rav1g-tune?{key}=default"));
    }
}

#[test]
fn a_slip_in_rav1gs_words_is_named() {
    let around = Fake::default();
    let (_, usage) = ask(&around, "GET /rav1g-tune?x=1");
    assert_eq!(
        usage,
        "usage: GET /rav1g-tune or POST /rav1g-tune?inflight={1-8|default}&perf={on|off|default}&parse={1|2|default}&outtex={0-64|default}&images={0-16|default}&display={on|off|default}&flush={on|off|default}\n"
    );
    let values = "inflight=1-8, perf=on|frames|off, parse=1|2, outtex=0-64, images=0-16, display=on|off, flush=on|off (each also default)\n";
    for query in ["", "?other=1", "?perf=on&other=1"] {
        let answer = ask(&around, &format!("POST /rav1g-tune{query}"));
        assert_eq!(answer, said(BAD_REQUEST, &format!("keys: {values}")));
    }
    for word in [
        "inflight=0",
        "inflight=9",
        "inflight=x",
        "inflight=-1",
        "perf=1",
        "perf=ON",
        "parse=0",
        "parse=3",
        "parse=02",
        "outtex=65",
        "outtex=-1",
        "images=17",
        "display=1",
        "flush=0",
    ] {
        let key = word.split('=').next().unwrap();
        let answer = ask(&around, &format!("POST /rav1g-tune?{word}"));
        let expected = format!("bad value for {key}; {values}");
        assert_eq!(answer, said(BAD_REQUEST, &expected));
    }
    assert!(log(&around).is_empty());
    // What came before the slip is set.
    ask(&around, "POST /rav1g-tune?inflight=2&parse=9&images=1");
    let (_, text) = ask(&around, "GET /rav1g-tune");
    assert!(text.contains("inflight=2 ") && text.contains("images=default"));
}

#[test]
fn who_decodes_av1_is_said_with_what_became_of_the_library() {
    let around = Fake {
        media: FakeMedia {
            rav1g: Rav1gFound {
                is_packaged: true,
                is_usable: true,
                detail: "rav1g.dll usable (interface 4)".to_owned(),
            },
            ..FakeMedia::default()
        },
        ..Fake::default()
    };
    let told = |mode: &str, loaded: &str| {
        let text = format!(
            "av1-decoder={mode}\nrav1g.dll=packaged\nrav1g check=rav1g.dll usable (interface 4)\nrav1g={loaded}\n"
        );
        said(OK, &text)
    };
    let get = || ask(&around, "GET /av1-decoder");
    assert_eq!(get(), told("rav1g", "not loaded yet"));
    let set = ask(&around, "POST /av1-decoder?mode=dav1d");
    assert_eq!(set, told("dav1d", "not loaded yet"));
    // Only for rav1g is there something to make ready.
    assert!(around.media.done.borrow().is_empty());
    around
        .media
        .decoders
        .hears("Bale rav1g: loaded rav1g 0.9.0\n");
    let set = ask(&around, "POST /av1-decoder?mode=rav1g");
    assert_eq!(set, told("rav1g", "loaded rav1g 0.9.0"));
    assert_eq!(*around.media.done.borrow(), ["warm rav1g"]);
    let line = |mode| format!("Debug AV1 decoder: {mode}; applies to the next playback attempt");
    assert_eq!(log(&around), [line("dav1d"), line("rav1g")]);

    for slip in ["", "?mode=libaom", "?mode=", "?mode=dav1d&x=1"] {
        let answer = ask(&around, &format!("POST /av1-decoder{slip}"));
        let refused = "mode must be dav1d or rav1g\n";
        assert_eq!(answer, said(BAD_REQUEST, refused), "{slip}");
    }
    let usage = "usage: GET /av1-decoder or POST /av1-decoder?mode={dav1d|rav1g}\n";
    let answer = ask(&around, "GET /av1-decoder?x=1");
    assert_eq!(answer, said(BAD_REQUEST, usage));

    let without = Fake {
        media: FakeMedia {
            rav1g: Rav1gFound {
                detail: "rav1g.dll not packaged".to_owned(),
                ..Rav1gFound::default()
            },
            ..FakeMedia::default()
        },
        ..Fake::default()
    };
    let (_, text) = ask(&without, "GET /av1-decoder");
    assert_eq!(
        text,
        "av1-decoder=rav1g\nrav1g.dll=missing (no release pinned in scripts/rav1g.json)\nrav1g check=rav1g.dll not packaged: AV1 stays on dav1d at 1080p60\nrav1g=not loaded yet\n"
    );
}
