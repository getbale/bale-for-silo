use serde_json::{Value, json};

use bale_core::film_opening::overrides::ForcedTarget;

use super::*;

const NOW: &str = "2.1.0-bale.148";
const PLAIN: &str = "readahead=default readsize=default prefetch=default";

fn query(words: &str) -> Query {
    Request::read(&format!("POST /ffmpeg-tune?{words}"))
        .unwrap()
        .query
}

fn tuned(from: &FfmpegTune, words: &str) -> Result<FfmpegTune, &'static str> {
    from.with(&query(words), NOW)
}

/// Of nothing but these words.
fn tune(words: &str) -> FfmpegTune {
    tuned(&FfmpegTune::default(), words).unwrap_or_else(|_| panic!("{words}"))
}

fn settings(tune: &FfmpegTune) -> Settings {
    let mut settings = Settings::default();
    tune.put_into(&mut settings);
    settings
}

/// `words` describe themselves behind the three that are always there.
fn says(words: &str) -> String {
    format!("{PLAIN} {words}")
}

#[test]
fn without_a_word_everything_is_as_in_a_release() {
    let tune = tune("");
    assert_eq!(tune.describe(), PLAIN);
    let settings = settings(&tune);
    let words = ["decoder", "tone_map", "color_info"].map(|_| "default");
    let tuning = &settings.tuning;
    let named = [&tuning.decoder, &tuning.tone_map, &tuning.color_info];
    assert_eq!(named.map(String::as_str), words);
    assert_eq!(tuning.older_reader, None);
    assert_eq!(settings.overrides.demux, Demux::Play);
}

/// Every value that a key takes, and how it is told.
#[test]
fn each_word_is_told_and_default_takes_it_back() {
    for (key, values) in [
        ("decoder", &["auto", "system", "software"][..]),
        ("grain", &["dav1d", "d3d11", "off"]),
        ("hdr", &["on", "off"]),
        ("colorinfo", &["on", "off"]),
        ("pool", &["stream", "ffmpeg"]),
        ("white", &["80", "150", "400"]),
        ("ahead", &["0", "64"]),
        ("delay", &["0", "64"]),
        ("prio", &["0", "1", "2"]),
        ("threads", &["0", "4", "16"]),
        ("maxres", &["0", "1"]),
        ("dpb", &["0", "3", "16"]),
        ("swfallback", &["on"]),
        ("d3d12probe", &["on"]),
        ("codecpar", &["on"]),
        ("buffer", &["0", "1500", "5000"]),
        ("fastseek", &["on", "off"]),
        ("openat", &["window", "exact", "seek", "off"]),
        ("startstack", &["1", "20", "64"]),
        ("demux", &["play", "shadow", "packets", "off"]),
        ("dolbysys", &["on", "off", "auto"]),
        ("dolbylevel", &["on", "off"]),
        ("dolbytype", &["1", "2", "3", "off"]),
        ("dolbyreopen", &["off"]),
        ("switchinplace", &["off"]),
        ("pcmtype", &["off"]),
        ("truehd", &["off"]),
        ("flac", &["off"]),
        ("swr", &["off"]),
        ("opus", &["on"]),
        ("vorbis", &["on"]),
        ("dvdsub", &["on"]),
        ("dvbsub", &["on"]),
        ("alac", &["on"]),
        ("mp2", &["on"]),
        ("pcm", &["on"]),
    ] {
        for value in values {
            let word = format!("{key}={value}");
            let set = tune(&word);
            assert_eq!(set.describe(), says(&word));
            let back = tuned(&set, &format!("{key}=default")).unwrap();
            assert_eq!(back.describe(), PLAIN, "{word}");
        }
        let taken = values.iter().any(|value| key == "demux" || *value == "2");
        let in_usage = USAGE.contains(&format!("[{key}="));
        assert!(in_usage || taken, "{key} isn't in the usage");
    }
    for (key, value) in [
        ("readahead", "on"),
        ("readsize", "65536"),
        ("prefetch", "8"),
    ] {
        let set = tune(&format!("{key}={value}"));
        let expected = PLAIN.replace(&format!("{key}=default"), &format!("{key}={value}"));
        assert_eq!(set.describe(), expected);
        assert!(USAGE.contains(&format!("[{key}=")), "{key}");
    }
}

/// These say that a film is as in a release, so nothing is told of them.
#[test]
fn a_releases_own_word_is_no_change() {
    for word in [
        "swfallback=off",
        "d3d12probe=off",
        "codecpar=off",
        "startstack=0",
        "dolbyreopen=on",
        "switchinplace=on",
        "pcmtype=on",
        "truehd=on",
        "flac=on",
        "swr=on",
        "opus=off",
        "vorbis=off",
        "dvdsub=off",
        "dvbsub=off",
        "alac=off",
        "mp2=off",
        "pcm=off",
    ] {
        assert_eq!(tune(word).describe(), PLAIN, "{word}");
        let key = word.split('=').next().unwrap();
        let other = if word.ends_with("on") { "off" } else { "on" };
        let other = if key == "startstack" { "3" } else { other };
        let set = tune(&format!("{key}={other}"));
        assert_eq!(tuned(&set, word).unwrap().describe(), PLAIN, "{word}");
    }
    assert_eq!(tune("grain=on").describe(), says("grain=dav1d"));
}

#[test]
fn a_slip_changes_nothing() {
    let before = tune("readahead=off&readsize=65536&prefetch=4&buffer=1500&ahead=8&prio=2");
    let described = before.describe();
    let digits = [
        "-1",
        "%2B1",
        "%201",
        "1%20",
        "1.0",
        "1,0",
        "1e0",
        "0x1",
        "",
        "DEFAULT",
        "2147483648",
        "18446744073709551616",
    ];
    for (key, out_of_range) in [
        ("readsize", &["16383", "1048577", "16KB", "16,384"][..]),
        ("prefetch", &["1", "17", "2.0"]),
        ("buffer", &["5001"]),
        ("ahead", &["65"]),
        ("delay", &["65"]),
        ("prio", &["3"]),
        ("maxres", &["2"]),
        ("dpb", &["17"]),
        ("threads", &["17"]),
        ("startstack", &["65", "on"]),
        ("white", &["79", "401", "0", "80.0"]),
    ] {
        for value in digits.iter().chain(out_of_range) {
            refused(&before, &described, key, value);
        }
    }
    for (key, values) in [
        ("readahead", &["true"][..]),
        ("hdr", &["true", "pretend"]),
        (
            "decoder",
            &["AUTO", "Automatic", "d3d11", "%20auto", "system%20"],
        ),
        ("tonemap", &["BT2390", "on", "hable%20"]),
        ("colorinfo", &["true", "off%20"]),
        ("fastseek", &["OFF", "false", "exact"]),
        ("openat", &["on", "Window", "exact,off"]),
        ("pool", &["on", "Stream"]),
        ("grain", &["OFF", "true", "cpu"]),
        ("swfallback", &["true"]),
        ("d3d12probe", &["ON"]),
        ("codecpar", &["true"]),
        ("demux", &["on", "replace"]),
        ("dolbysys", &["system"]),
        ("dolbylevel", &["auto"]),
        ("dolbyreopen", &["reopen"]),
        ("dolbytype", &["4", "on", "02"]),
        ("switchinplace", &["true"]),
        ("pcmtype", &["true"]),
        ("truehd", &["true"]),
        ("flac", &["true"]),
        ("opus", &["true"]),
        ("vorbis", &["true"]),
        ("dvdsub", &["true"]),
        ("dvbsub", &["true"]),
        ("alac", &["true"]),
        ("mp2", &["true"]),
        ("pcm", &["true"]),
        ("swr", &["true"]),
    ] {
        for value in values.iter().chain(&["ON", "0", ""]) {
            refused(&before, &described, key, value);
        }
    }
    // Keys that there never were, or that are gone.
    for word in [
        "unknown=1",
        "seekstart=on",
        "audioordinal=on",
        "sws=4",
        "upload=6",
        "upload=default",
        "uploadfault=5",
        "repack=on",
        "zerocopy=off",
    ] {
        let (key, value) = word.split_once('=').unwrap();
        refused(&before, &described, key, value);
        assert!(!USAGE.contains(&format!("{key}=")), "{key}");
    }
}

fn refused(before: &FfmpegTune, described: &str, key: &str, value: &str) {
    let first = if key == "delay" { "ahead" } else { "delay" };
    let refused = tuned(before, &format!("{first}=1&{key}={value}"));
    assert_eq!(refused.err(), Some(USAGE), "{key}={value}");
    assert_eq!(before.describe(), described);
}

#[test]
fn what_isnt_named_keeps_its_word() {
    let first = tune("prefetch=8&readahead=on&readsize=65536");
    assert_eq!(first.describe(), "readahead=on readsize=65536 prefetch=8");
    let next = tuned(&first, "readsize=1048576&readahead=off").unwrap();
    assert_eq!(next.describe(), "readahead=off readsize=1048576 prefetch=8");
    let next = tuned(&next, "readahead=default").unwrap();
    let expected = "readahead=default readsize=1048576 prefetch=8";
    assert_eq!(next.describe(), expected);

    let many = "buffer=1500 ahead=8 delay=1 prio=2 maxres=1 dpb=3 hdr=off";
    let set = tune(&many.replace(' ', "&"));
    assert_eq!(set.describe(), says(many));
    let without = tuned(&set, "ahead=default&dpb=default").unwrap();
    let expected = "buffer=1500 delay=1 prio=2 maxres=1 hdr=off";
    assert_eq!(without.describe(), says(expected));
}

#[test]
fn numbers_are_plain_and_told_without_their_zeros() {
    let set = tune("readsize=065536&prefetch=08&ahead=0008&dpb=003&white=0250&threads=04");
    assert_eq!(
        set.describe(),
        "readahead=default readsize=65536 prefetch=8 ahead=8 dpb=3 white=250 threads=4"
    );
}

/// The fork's scripts compare the whole line.
#[test]
fn the_words_come_in_one_order() {
    let words = "buffer=1 ahead=2 delay=3 prio=1 maxres=1 dpb=4 hdr=on grain=off decoder=auto tonemap=hable colorinfo=on \
        fastseek=off openat=seek pool=ffmpeg white=100 threads=2 swfallback=on d3d12probe=on switchinplace=off dolbytype=1 \
        pcmtype=off truehd=off flac=off swr=off opus=on vorbis=on dvdsub=on dvbsub=on startstack=5 codecpar=on dolbysys=auto \
        dolbylevel=on demux=play dolbyreopen=off alac=on mp2=on pcm=on";
    let mut asked: Vec<&str> = words.split(' ').collect();
    asked.reverse();
    assert_eq!(tune(&asked.join("&")).describe(), says(words));
}

#[test]
fn a_tone_map_needs_ffmpegs_own_choice_of_a_decoder() {
    // Whichever comes first.
    let set = tune("tonemap=bt2390&decoder=auto&readahead=on");
    assert!(set.describe().ends_with("decoder=auto tonemap=bt2390"));
    for decoder in ["system", "software", "default"] {
        let refused = tuned(&set, &format!("decoder={decoder}&buffer=1500"));
        assert_eq!(refused.err(), Some(NEEDS_AUTO));
        let both = tuned(&set, &format!("tonemap=default&decoder={decoder}"));
        assert!(both.is_ok());
    }
    let alone = tuned(&FfmpegTune::default(), "tonemap=off");
    assert_eq!(alone.err(), Some(NEEDS_AUTO));
    // The colours need none.
    for decoder in ["system", "auto", "software", "default"] {
        assert!(tuned(&tune("colorinfo=on"), &format!("decoder={decoder}")).is_ok());
    }
}

#[test]
fn an_older_wrapper_is_sent_no_key_that_it_doesnt_know() {
    let with = |words: &str, wrapper: &str| {
        let tuned = FfmpegTune::default().with(&query(words), wrapper);
        tuned.err()
    };
    for value in ["off", "bt2390", "hable"] {
        let words = format!("decoder=auto&tonemap={value}&buffer=1500");
        for old in [
            "2.1.0-bale.23",
            "2.1.0-bale.24",
            "2.1.0-bale.25-beta",
            "2.1.0",
            "",
        ] {
            assert_eq!(with(&words, old), Some(TONE_MAP_NEEDS), "{old}");
        }
        for new in ["2.1.0-bale.25", "2.1.0-bale.26", "2.1.0-bale.100"] {
            assert_eq!(with(&words, new), None, "{new}");
        }
    }
    for value in ["on", "off"] {
        let words = format!("colorinfo={value}&buffer=1500");
        for old in [
            "2.1.0-bale.25",
            "2.1.0-bale.26-beta",
            "2.1.0-bale.-26",
            "2.1.0",
            "",
        ] {
            assert_eq!(with(&words, old), Some(COLOR_INFO_NEEDS), "{old}");
        }
        for new in ["2.1.0-bale.26", "2.1.0-bale.27", "2.1.0-bale.100"] {
            assert_eq!(with(&words, new), None, "{new}");
        }
    }
    assert_eq!(with("tonemap=default&colorinfo=default", "2.1.0"), None);
}

/// What each word says to the opening of a film. What that makes of it is bale-core's (film_opening).
#[test]
fn the_words_reach_the_next_film() {
    let film = |words: &str| settings(&tune(words)).overrides;
    let video = film(
        "decoder=auto&tonemap=hable&grain=d3d11&pool=stream&colorinfo=off&hdr=on&white=120&ahead=12&delay=3&prio=1&threads=4&maxres=1&dpb=3",
    );
    assert_eq!(video.decoder, Some(Decoder::Auto));
    assert_eq!(video.tone_map, Some(ToneMap::Hable));
    assert_eq!(video.film_grain, Some(FilmGrain::GpuD3d11));
    let flags = [video.pool_from_stream, video.color_info, video.hdr];
    assert_eq!(flags, [Some(true), Some(false), Some(true)]);
    let numbers = [
        video.sdr_white_nits,
        video.decode_ahead_frames,
        video.dav1d_max_frame_delay,
        video.decode_thread_priority,
        video.decoder_max_resolution,
        video.decoder_max_dpb,
    ];
    assert_eq!(numbers, [120, 12, 3, 1, 1, 3].map(Some));
    assert_eq!(video.decoder_threads, Some(4));

    let reading =
        film("readahead=off&readsize=65536&buffer=77&fastseek=off&openat=exact&startstack=20");
    let flags = [reading.read_ahead, reading.fast_seek];
    assert_eq!(flags, [Some(false), Some(false)]);
    assert_eq!(reading.read_size, Some(65536));
    assert_eq!(
        (reading.buffer_ms, reading.start_stack),
        (Some(77), Some(20))
    );
    assert_eq!(reading.open_at, Some(OpenAt::Exact));

    for (word, route) in [("off", 0), ("on", 1), ("auto", 2)] {
        assert_eq!(film(&format!("dolbysys={word}")).dolby_route, Some(route));
    }
    for (word, kind) in [("off", 0), ("1", 1), ("2", 2), ("3", 3)] {
        let sound = film(&format!("dolbytype={word}"));
        assert_eq!(sound.dolby_uniform_type, Some(kind));
    }
    assert_eq!(film("dolbylevel=off").dolby_level_match, Some(false));

    let switched = film(
        "swfallback=on&d3d12probe=on&codecpar=on&switchinplace=off&pcmtype=off&truehd=off&flac=off&swr=off&opus=on&pcm=on&demux=packets",
    );
    assert!(switched.software_fallback && switched.d3d12_probe && switched.codec_par);
    assert!(switched.audio_switch_in_place_off && switched.pcm_uniform_type_off);
    assert!(switched.truehd_off && switched.flac_off && switched.swr_off);
    assert_eq!(switched.decoders_on, ["opus", "pcm"]);
    assert_eq!(switched.demux, Demux::Packets);
}

#[test]
fn a_film_is_told_the_words_that_its_figures_show() {
    let set = tune("decoder=auto&tonemap=off&colorinfo=on&prefetch=4&dolbyreopen=off");
    let mut settings = Settings::default();
    settings.tuning.frame_log = true;
    set.put_into(&mut settings);
    let expected = Tuning {
        keeps_dolby_open: true,
        frame_log: true,
        decoder: "auto".to_owned(),
        tone_map: "off".to_owned(),
        color_info: "on".to_owned(),
        older_reader: Some(4),
    };
    assert_eq!(settings.tuning, expected);
}

/// bale-core reads its overrides from JSON in its own tests: they and the words here must mean the same.
#[test]
fn the_overrides_are_those_that_bale_core_is_tested_with() {
    let read = |json: Value| -> Overrides { serde_json::from_value(json).unwrap() };
    let recorded = read(json!({
        "decoder": "software", "film_grain": "gpu_d3d11", "demux": "shadow", "open_at": "seek",
        "engine_target": { "code": 1, "name": "fp16" },
    }));
    let set = settings(&tune(
        "decoder=software&grain=d3d11&demux=shadow&openat=seek",
    ));
    let here = set.overrides;
    assert_eq!(here.decoder, recorded.decoder);
    assert_eq!(here.film_grain, recorded.film_grain);
    assert_eq!(
        (here.demux, here.open_at),
        (recorded.demux, recorded.open_at)
    );
    let Some(ForcedTarget { code, name }) = recorded.engine_target else {
        panic!("no target");
    };
    assert_eq!((code, name.as_str()), (1, "fp16"));
}
