//! `ffmpeg-tune`, `rav1g-tune` and the console's modes: how the next film is decoded and drawn.

use super::run::{FINE, assert_asks, assert_refuses, assert_refuses_words, run};

const ON_OFF: &str = "on off default";

/// Every key of `ffmpeg-tune`: what it takes, and what is just outside.
const KEYS: &[(&str, &str, &str)] = &[
    ("decoder", "auto system software default", "AUTO d3d11 1"),
    ("tonemap", "off bt2390 hable default", "BT2390 1 on"),
    ("readahead", ON_OFF, "ON true"),
    ("hdr", ON_OFF, "pretend"),
    ("colorinfo", ON_OFF, "true"),
    ("fastseek", ON_OFF, "1"),
    ("swfallback", ON_OFF, "ON 1"),
    ("d3d12probe", ON_OFF, "1"),
    ("switchinplace", ON_OFF, "1"),
    ("openat", "window exact seek off default", "start"),
    ("demux", "play shadow packets off default", "on"),
    ("dolbysys", "on off auto default", "1"),
    ("dolbytype", "1 2 3 off default", "0 4 on"),
    ("pcmtype", ON_OFF, "1"),
    ("truehd", ON_OFF, "1"),
    ("flac", ON_OFF, "1"),
    ("swr", ON_OFF, "1"),
    ("opus", ON_OFF, "1"),
    ("vorbis", ON_OFF, "1"),
    ("dvdsub", ON_OFF, "1"),
    ("dvbsub", ON_OFF, "1"),
    ("codecpar", ON_OFF, "1"),
    ("dolbylevel", ON_OFF, "1"),
    ("dolbyreopen", ON_OFF, "1"),
    ("alac", ON_OFF, "1"),
    ("mp2", ON_OFF, "1"),
    ("pcm", ON_OFF, "1"),
    ("pool", "stream ffmpeg default", "on"),
    ("grain", "dav1d d3d11 off on default", "OFF 1 cpu"),
    (
        "white",
        "80 0150 400 default",
        "79 401 1000 -80 80.0 150nits",
    ),
    (
        "readsize",
        "16384 1048576 default",
        "16383 1048577 16KB 18446744073709551616",
    ),
    ("prefetch", "2 16 default", "1 17 2.0"),
    ("buffer", "0 0500 5000 default", "5001 -1"),
    ("ahead", "0 0008 64 default", "65"),
    ("delay", "0 001 64 default", "65"),
    ("prio", "0 001 2 default", "3"),
    ("maxres", "0 001 default", "2"),
    ("dpb", "0 003 16 default", "17"),
    ("threads", "0 016 default", "17"),
    ("startstack", "0 64 default", "65"),
];

#[test]
fn every_key_takes_its_values() {
    // All keys at once, so that each run tries one value of every key.
    let values = |key: &(&str, &str, &str)| -> Vec<String> {
        let values = key.1.split(' ');
        values.map(|value| format!("{}={value}", key.0)).collect()
    };
    let all: Vec<_> = KEYS.iter().map(values).collect();
    let most = all.iter().map(Vec::len).max().unwrap();
    for turn in 0..most {
        let options = all.iter().map(|values| &*values[turn % values.len()]);
        let options: Vec<_> = options.collect();
        let ran = run(&[&["ffmpeg-tune"], &*options].concat(), &FINE);
        let asked = format!("POST /ffmpeg-tune 5s {}", options.join(" "));
        assert_eq!(ran.asked, [asked], "{}", ran.error);
    }
    assert_asks(&[
        ("ffmpeg-tune", "GET /ffmpeg-tune 5s"),
        // What isn't named stays as it was.
        ("ffmpeg-tune prefetch=8", "POST /ffmpeg-tune 5s prefetch=8"),
    ]);
}

#[test]
fn no_key_takes_another_value() {
    for (key, _, wrong) in KEYS {
        for value in wrong.split(' ') {
            assert_refuses_words(&["ffmpeg-tune", &format!("{key}={value}")]);
        }
    }
    // Checked in the same way for every key.
    assert_refuses_words(&["ffmpeg-tune", "decoder= auto"]);
    assert_refuses(&[
        "ffmpeg-tune ''",
        "ffmpeg-tune =on",
        "ffmpeg-tune unknown=1",
        "ffmpeg-tune hdr=",
        "ffmpeg-tune white=",
        "ffmpeg-tune readsize=",
        "ffmpeg-tune hdr=on hdr=off",
        "ffmpeg-tune white=150 white=default",
        "ffmpeg-tune hdr=on unknown=1",
        // Gone with what they switched.
        "ffmpeg-tune sws=4",
        "ffmpeg-tune upload=on",
        "ffmpeg-tune uploadfault=5",
        "ffmpeg-tune repack=on",
        "ffmpeg-tune zerocopy=on",
    ]);
}

#[test]
fn a_refused_tuning_explains_the_keys() {
    let ran = run(&["ffmpeg-tune", "threads=17"], &FINE);
    for (key, values, _) in KEYS {
        assert!(ran.error.contains(&format!("[{key}=")), "{key}");
        let is_words = values.chars().all(|each| !each.is_ascii_digit());
        for value in values.split(' ').filter(|_| is_words) {
            assert!(ran.error.contains(value), "{key}={value}");
        }
    }
    let grain = "grain=default is GPU, on/dav1d: dav1d, off: export-only";
    assert!(ran.error.contains(grain), "{}", ran.error);
}

#[test]
fn rav1g_gets_its_options() {
    assert_asks(&[
        ("rav1g-tune", "GET /rav1g-tune 5s"),
        (
            "rav1g-tune inflight=8 perf=frames parse=2 outtex=64",
            "POST /rav1g-tune 5s inflight=8 perf=frames parse=2 outtex=64",
        ),
        (
            "rav1g-tune images=default display=off flush=on",
            "POST /rav1g-tune 5s images=default display=off flush=on",
        ),
    ]);
    assert_refuses(&[
        "rav1g-tune ''",
        "rav1g-tune inflight",
        "rav1g-tune inflight=",
        "rav1g-tune speed=2",
        "rav1g-tune parse=1&x=2",
    ]);
}
