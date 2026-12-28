//! Every answer, line and order of the console against a made-up one ([`fake`]).

mod fake;
mod region;
mod windows_settings;

use bale_core::av1_decoder::HomeTitle;
use bale_core::evidence::Asked;
use bale_core::hardware::Report;
use bale_core::models::{FileVersion, VideoTrack};
use serde_json::{Value, json};

use self::fake::{Facts, HDR, SDR, console, of_wrapper, series_x};
use super::system::{Av1Switches, Missing, Rav1gLibrary};
use super::{Console, lock};

const ALL: Asked = Asked {
    rav1g: true,
    hardware_only_above_1080p: false,
};

fn known(facts: Facts) -> (&'static Console, std::sync::Arc<fake::Fake>, fake::UiThread) {
    let all = console(facts);
    all.0.wait(true);
    all
}

// ---- What it decodes

#[test]
fn software_video_is_decided_and_logged_once() {
    let said = |avx2, form: Option<&str>| {
        let (console, fake, _) = console(Facts {
            avx2,
            form: form.map(str::to_owned),
            ..series_x()
        });
        let is_supported = console.software_video();
        assert_eq!(console.software_video(), is_supported);
        assert_eq!(fake.lines().len(), 1);
        fake.lines().remove(0)
    };
    assert_eq!(
        said([false, true], Some("Xbox Series S")),
        "software video: form=Xbox Series S avx2=no/yes supported=True"
    );
    assert_eq!(
        said([true, false], None),
        "software video: form=unknown avx2=yes/no supported=True"
    );
    assert_eq!(
        said([true, true], Some("Xbox One X")),
        "software video: form=Xbox One X avx2=yes/yes supported=False"
    );
    assert_eq!(
        said([false, false], None),
        "software video: form=unknown avx2=no/no supported=False"
    );
}

#[test]
fn the_decoders_and_rav1g_are_looked_at_once() {
    let (console, fake, _) = console(series_x());
    assert!(!console.is_known(false) && !console.is_known(true));
    assert_eq!(console.rav1g_detail(), "rav1g.dll check pending");
    assert!(!console.is_rav1g_usable());
    console.wait(false);
    assert!(console.is_known(false) && !console.is_known(true));
    console.wait(true);
    console.wait(true);
    assert!(console.is_known(true) && console.is_rav1g_usable());
    assert_eq!(
        fake.lines(),
        [
            "decode probe: h264=2160p hevc=none/2160p vp9=none/none vc1=none mpeg2=none",
            "software video: form=Xbox Series X avx2=yes/yes supported=True",
            "player: rav1g.dll usable (interface 4)",
        ]
    );
}

#[test]
fn an_unusable_rav1g_says_why() {
    let detail = |change: fn(&mut Facts)| {
        let mut facts = series_x();
        change(&mut facts);
        let (console, fake, _) = known(facts);
        assert!(!console.is_rav1g_usable());
        assert_eq!(
            fake.line("player: rav1g.dll ", 1)
                .as_str()
                .contains("LoadPackagedLibrary error"),
            fake.has("player: rav1g.dll LoadPackagedLibrary error 126")
        );
        assert!(fake.has(&format!("player: {}", console.rav1g_detail())));
        console.rav1g_detail().to_owned()
    };
    assert_eq!(detail(|f| f.has_rav1g = false), "rav1g.dll not packaged");
    assert_eq!(detail(|f| f.rav1g = Err(126)), "rav1g.dll failed to load");
    assert_eq!(
        detail(|f| f.rav1g = Ok(Rav1gLibrary {
            missing_export: Some("rav1g_decoder_drain"),
            abi_version: None
        })),
        "rav1g.dll lacks rav1g_decoder_drain"
    );
    assert_eq!(
        detail(|f| f.rav1g = Ok(Rav1gLibrary {
            missing_export: None,
            abi_version: Some(3)
        })),
        "rav1g.dll interface 3, expected 4"
    );
}

#[test]
fn a_console_without_software_video_never_loads_rav1g() {
    let (console, _, _) = console(Facts {
        avx2: [false; 2],
        rav1g: Err(0),
        ..series_x()
    });
    // Its claims don't wait for a check that says nothing new.
    console.wait(true);
    assert!(console.is_known(true));
    console.begin_rav1g();
    assert_eq!(
        console.rav1g.wait().detail,
        "rav1g.dll not checked (no software video on this console)"
    );
}

#[test]
fn a_decoder_probe_that_fails_leaves_the_baseline() {
    let (console, fake, _) = known(Facts {
        decoders: Report {
            // bale_gpu.dll isn't there.
            error: Some(0x8013_1524_u32 as i32),
            ..Report::default()
        },
        ..series_x()
    });
    assert_eq!(console.hardware(), None);
    let lines = fake.lines();
    assert_eq!(
        lines[..2],
        [
            "decode probe: walk stopped hr=0x80131524 after 0 profiles",
            "decode probe: no decoder sizes; using the 1080p baseline claims"
        ]
    );
}

#[cfg(feature = "debug-probes")]
#[test]
fn the_debug_server_asks_the_hardware_anew() {
    let (console, fake, _) = known(series_x());
    let before = fake.lines().len();
    assert!(
        console
            .decoders_text()
            .contains("H264_VLD_NOFGT: NV12 1080p 4K\n")
    );
    assert_eq!(
        fake.lines()[before..],
        [
            "Debug caps: gpu before device creation",
            "Debug caps: gpu before profile loop (2 profiles)",
            "Debug caps: gpu before COM release"
        ]
    );
}

// ---- The tone-map stage

#[test]
fn the_stage_needs_the_wrapper_and_the_library() {
    let stage = |facts, wrapper| of_wrapper(facts, wrapper).0.stage();
    let all = stage(series_x(), "2.1.0-bale.148");
    assert!(all.is_available && all.p010 && all.downscale && all.sdr_downscale);
    assert!(all.dithered_nv12);
    let old = stage(series_x(), "2.1.0-bale.28");
    assert_eq!(old, bale_core::tone_map::StageAbilities::default());
    let missing = Facts {
        stage_formats: None,
        ..series_x()
    };
    assert_eq!(stage(missing, "2.1.0-bale.148"), old);
    // Before there was a way to ask what it makes.
    let first = Facts {
        stage_formats: Some(0),
        ..series_x()
    };
    let first = stage(first, "2.1.0-bale.148");
    assert!(first.is_available && !first.p010 && !first.downscale && !first.sdr_downscale);
}

#[test]
fn a_home_at_rest_has_the_shaders_made_in_one_go() {
    let (console, fake, _) = console(series_x());
    assert!(console.wants_shaders());
    console.prepare_shaders();
    let line = fake.line("player: compiled", 1);
    assert_eq!(
        line,
        "player: compiled 3 tone map shaders in 250 ms (all done)"
    );
    let made = [0, 1, 2, 3].map(|step| (1920, true, step));
    assert_eq!(*lock(&fake.compiled), made);
    assert!(!console.wants_shaders());
}

#[test]
fn a_film_stops_the_shaders_until_home_rests_again() {
    let (console, fake, _) = console(Facts {
        film_starts_after: Some(2),
        ..series_x()
    });
    console.prepare_shaders();
    assert_eq!(
        fake.line("player: compiled", 1),
        "player: compiled 2 tone map shaders in 250 ms (a playback started)"
    );
    while !console.wants_shaders() {
        std::thread::yield_now();
    }
    console.prepare_shaders();
    assert_eq!(lock(&fake.compiled).len(), 2, "not while the film runs");
    lock(&fake.facts).film_runs = false;
    console.prepare_shaders();
    assert_eq!(
        fake.line("player: compiled", 2),
        "player: compiled 1 tone map shaders in 250 ms (all done)"
    );
    assert_eq!(lock(&fake.compiled)[2], (1920, true, 2));
}

#[test]
fn shaders_that_fail_are_not_tried_again() {
    let (console, fake, _) = console(Facts {
        shaders: [0, 0x8007_000E_u32 as i32].into(),
        mode: Ok(None),
        modes: Some(vec![HDR]),
        ..series_x()
    });
    console.prepare_shaders();
    assert_eq!(
        fake.line("player: compiled", 1),
        "player: compiled 1 tone map shaders in 250 ms (failed 0x8007000E)"
    );
    // The size isn't known, and the display shows HDR.
    assert_eq!(lock(&fake.compiled)[0], (0, false, 0));
}

#[test]
fn nothing_is_made_that_nobody_will_use() {
    let (console, fake, _) = of_wrapper(series_x(), "2.1.0-bale.146");
    assert!(!console.wants_shaders());
    console.prepare_shaders();
    let (without_stage, other, _) = fake::console(Facts {
        stage_formats: None,
        ..series_x()
    });
    without_stage.prepare_shaders();
    assert!(lock(&fake.compiled).is_empty() && lock(&other.compiled).is_empty());
}

// ---- rav1g ahead of its first film

fn av1_file(bit_depth: i64, transfer: &str) -> FileVersion {
    let track = VideoTrack {
        codec: Some("av1".to_owned()),
        profile: Some("Main".to_owned()),
        width: Some(3840),
        height: Some(2160),
        bit_depth: Some(bit_depth),
        color_transfer: Some(transfer.to_owned()),
        color_primaries: Some("bt2020".to_owned()),
        frame_rate: Some("24".to_owned()),
        ..VideoTrack::default()
    };
    FileVersion {
        file_id: Some("7".to_owned()),
        codec_video: Some("av1".to_owned()),
        resolution: Some("2160p".to_owned()),
        bitrate: Some(20_000),
        video_tracks: Some(vec![track]),
        ..FileVersion::default()
    }
}

#[test]
fn a_title_that_plays_on_rav1g_warms_it_once() {
    let (console, fake, _) = console(series_x());
    let versions = vec![av1_file(10, "smpte2084")];
    console.warm_rav1g_for_title(versions.clone(), Some("7".to_owned()));
    // Only what the film needs: 10 bits, and PQ mapped for this TV.
    assert_eq!(
        fake.line("player: rav1g prewarm", 1),
        "player: rav1g prewarm started prepare=0x4000000A (return 0)"
    );
    assert!(console.is_rav1g_warm());
    console.warm_rav1g_for_title(versions, Some("7".to_owned()));
    console.warm_rav1g_for_home(Some(HomeTitle {
        resolution: None,
        hdr: None,
    }));
    assert_eq!(*lock(&fake.warmed), [Some(0x4000_000A)]);
}

#[test]
fn home_warms_all_of_rav1g_beginning_with_its_first_title() {
    let (console, fake, _) = console(series_x());
    console.warm_rav1g_for_home(None);
    console.warm_rav1g_for_home(Some(HomeTitle {
        resolution: Some("4K".to_owned()),
        hdr: Some("HDR10".to_owned()),
    }));
    assert_eq!(
        fake.line("player: rav1g prewarm", 1),
        "player: rav1g prewarm started prepare=0x0000000A (return 0)"
    );
}

/// Asks for a title and then for something that surely ends, so that the first is over as well.
fn is_warmed(change: impl FnOnce(&mut Facts)) -> bool {
    let mut facts = series_x();
    change(&mut facts);
    let (console, fake, _) = known(facts);
    let run = std::thread::scope(|_| {
        console.warm_rav1g_for_title(vec![av1_file(10, "smpte2084")], Some("7".to_owned()));
        std::thread::sleep(std::time::Duration::from_millis(100));
        !lock(&fake.warmed).is_empty()
    });
    assert_eq!(console.is_rav1g_warm(), run);
    run
}

#[test]
fn rav1g_is_warmed_only_for_a_film_it_will_get() {
    assert!(is_warmed(|_| {}));
    assert!(!is_warmed(|facts| facts.film_runs = true));
    assert!(!is_warmed(|facts| facts.has_rav1g = false));
    assert!(!is_warmed(|facts| facts.avx2 = [false; 2]));
    let dav1d = Av1Switches {
        uses_rav1g: false,
        claims_rav1g: true,
    };
    assert!(!is_warmed(|facts| facts.av1 = dav1d));
    // Without rav1g's claim the server sends no 4K AV1.
    let no_claim = Av1Switches {
        uses_rav1g: true,
        claims_rav1g: false,
    };
    assert!(!is_warmed(|facts| facts.av1 = no_claim));
}

#[test]
fn the_log_says_what_became_of_the_warming() {
    let line = |wrapper: &str, change: fn(&mut Facts)| {
        let mut facts = series_x();
        change(&mut facts);
        let (console, fake, _) = of_wrapper(facts, wrapper);
        console.warm_rav1g_now();
        assert!(console.is_rav1g_warm());
        let line = fake.line("player: rav1g prewarm ", 1);
        line["player: rav1g prewarm ".len()..].to_owned()
    };
    let new = "2.1.0-bale.148";
    assert_eq!(
        line(new, |f| f.warmed = Ok(1)),
        "already started (return 1)"
    );
    assert_eq!(
        line("2.1.0-bale.47", |_| {}),
        "unavailable (wrapper before 2.1.0-bale.48)"
    );
    assert_eq!(
        line(new, |f| f.has_rav1g = false),
        "skipped (rav1g.dll not packaged)"
    );
    assert_eq!(
        line(new, |f| f.warmed = Err(Missing::Function)),
        "unavailable (no export in FFmpegInteropX.dll)"
    );
    assert_eq!(
        line(new, |f| f.warmed = Err(Missing::Library)),
        "failed (DllNotFoundException)"
    );
}

#[test]
fn an_older_wrapper_is_asked_for_everything() {
    let (console, fake, _) = of_wrapper(series_x(), "2.1.0-bale.85");
    console.warm_rav1g_for_title(vec![av1_file(10, "smpte2084")], Some("7".to_owned()));
    assert_eq!(
        fake.line("player: rav1g prewarm", 1),
        "player: rav1g prewarm started (return 0)"
    );
    assert_eq!(*lock(&fake.warmed), [None]);
}

// ---- The sound output

#[test]
fn the_sound_output_is_asked_again_when_it_changes_and_logged_when_it_is_another() {
    let (console, fake, _) = console(series_x());
    assert_eq!(console.sound_output(), None);
    console.follow_sound_output();
    let start = "player: Dolby output";
    assert_eq!(
        fake.line(start, 1),
        "player: Dolby output = plain mix (0x00000000)"
    );
    assert_eq!(console.sound_output(), Some(0));
    let next = |answer: i32, count| {
        lock(&fake.facts).sound = answer;
        fake.sound_changes();
        fake.line(start, count)
    };
    assert_eq!(
        next(1, 2),
        "player: Dolby output = Dolby bitstream (0x00000001)"
    );
    assert_eq!(
        next(2, 3),
        "player: Dolby output = spatial format (0x00000002)"
    );
    let failed = 0x8889_0004_u32 as i32;
    assert_eq!(
        next(failed, 4),
        "player: Dolby output = unknown (0x88890004)"
    );
    // The same again says nothing.
    console.read_sound_output();
    assert_eq!(next(0, 5), "player: Dolby output = plain mix (0x00000000)");
}

#[test]
fn an_output_that_cant_be_watched_is_still_read() {
    let (console, fake, _) = console(Facts {
        watched: Err(0x8007_0490_u32 as i32),
        ..series_x()
    });
    console.follow_sound_output();
    fake.line("player: Dolby output", 1);
    assert_eq!(
        fake.lines()[0],
        "player: audio output changes unavailable (0x80070490)"
    );
}

// ---- The display

#[test]
fn the_display_says_what_it_is_now() {
    let (console, fake, _) = console(series_x());
    assert_eq!(console.display_mode_text(), "1920x1080@59.94Hz · SDR");
    assert_eq!(console.display_bits_per_pixel(), Some(24));
    let facts = console.display_facts();
    assert_eq!(
        (facts.width, facts.height, facts.is_sdr),
        (1920, 1080, true)
    );
    assert_eq!(
        fake.lines(),
        ["display HDR: read=True modes=1 pq=0 metadata=0 stereo=0 hdr10=False"]
    );
    lock(&fake.facts).is_hdr = None;
    let text = console.display_mode_text();
    assert_eq!(text, "1920x1080@59.94Hz · HDR/SDR unavailable");
    lock(&fake.facts).is_hdr = Some(true);
    lock(&fake.facts).modes = Some(vec![SDR, HDR]);
    assert_eq!(console.display_mode_text(), "1920x1080@59.94Hz · HDR");
    assert!(!console.display_facts().is_sdr);
}

#[test]
fn a_display_that_cant_be_read_counts_as_sdr_of_no_size() {
    let (console, fake, _) = console(Facts {
        modes: None,
        mode: Err(0x8000_FFFF_u32 as i32),
        ..series_x()
    });
    let facts = console.display_facts();
    assert_eq!((facts.width, facts.height, facts.is_sdr), (0, 0, true));
    assert_eq!(console.display_mode_text(), "unavailable");
    assert_eq!(console.display_bits_per_pixel(), None);
    assert_eq!(
        fake.lines(),
        [
            "display: current mode unavailable (0x8000FFFF)",
            "display HDR: read=False modes=0 pq=0 metadata=0 stereo=0 hdr10=False"
        ]
    );
    // No HDMI display at all is no failure.
    lock(&fake.facts).mode = Ok(None);
    assert_eq!(console.display_size(), None);
    assert_eq!(fake.lines().len(), 2);
}

// ---- What it claims

#[test]
fn a_start_claims_what_was_found_out() {
    let (console, _, _) = known(series_x());
    let claims = json!(console.claims(ALL));
    assert_eq!(claims["rav1g"], true);
    let capabilities = &claims["capabilities"];
    for mapped in ["original", "software", "av1"] {
        let name = format!("{mapped}_dynamic_range_mapping_supported");
        assert_eq!(capabilities[&name], true, "{name}");
    }
    let tallest = |claims: &Value| {
        let decode = claims["capabilities"]["video_decode"].as_array().unwrap();
        let av1 = decode.iter().filter(|entry| entry["codec"] == "av1");
        av1.map(|entry| entry["max_height"].as_i64().unwrap()).max()
    };
    assert_eq!(tallest(&claims), Some(2160));
    let without = json!(console.claims(Asked {
        rav1g: false,
        ..ALL
    }));
    assert_eq!(
        (&without["rav1g"], tallest(&without)),
        (&json!(false), Some(1080))
    );
}

#[test]
fn auto_hears_of_the_display_once_the_decoders_are_known() {
    let (console, fake, ui) = console(series_x());
    let decoders = lock(&fake.decoders_wait);
    console.refresh_match(|console| console.log("told"));
    assert_eq!(console.display_match(), None);
    assert!(lock(&fake.matched).is_empty() && ui.is_idle());
    drop(decoders);
    ui.run_one();
    assert_eq!(console.display_match().unwrap().display_max_height, 1080);
    let lines = fake.lines();
    let line = &lines[lines.len() - 2..];
    let found = &lock(&fake.matched)[0];
    let count = found["video_decode"].as_array().unwrap().len();
    let expected = format!("version match: display=1080p claims={count}");
    assert_eq!(line, [expected.as_str(), "told"]);
}

#[test]
fn auto_follows_the_tv_and_the_setting_at_once() {
    let (console, fake, ui) = known(series_x());
    let refresh = || {
        console.refresh_match(|console| console.log("told"));
        console.display_match()
    };
    let before = refresh().unwrap();
    refresh();
    let lines = |fake: &fake::Fake| {
        let lines = fake.lines();
        lines
            .iter()
            .filter(|line| line.starts_with("version match"))
            .count()
    };
    assert_eq!(lines(&fake), 1, "one line for each change");
    lock(&fake.facts).is_only_4k = true;
    assert!(refresh().unwrap().video_decode.len() > before.video_decode.len());
    lock(&fake.facts).modes = Some(vec![SDR, HDR]);
    assert_eq!(refresh().unwrap().display_max_height, 2160);
    lock(&fake.facts).modes = None;
    assert_eq!(refresh(), None);
    assert_eq!(
        fake.lines().last().unwrap(),
        "version match: off (no display modes)"
    );
    assert_eq!((lines(&fake), lock(&fake.matched).len()), (4, 5));
    assert_eq!(lock(&fake.matched).last(), Some(&Value::Null));
    assert!(ui.is_idle() && !fake.has("told"));
}

// ---- The questions of the C# side

fn samples() -> Value {
    serde_json::from_str(include_str!("../../../tests/data/console.json")).unwrap()
}

#[test]
fn the_answers_are_those_of_the_samples() {
    let samples = samples();
    let (console, _, _) = known(series_x());
    let samples = samples.as_object().unwrap();
    for (name, sample) in samples {
        // Auto's isn't a question: it is told ([`auto_is_told_in_the_words_of_the_samples`]).
        if name == "display_match" || (name == "decoders_text" && !cfg!(feature = "debug-probes")) {
            continue;
        }
        let answer = console.answer(&json!({ "ask": name })).unwrap();
        assert_eq!(&answer, sample, "{name}");
    }
    assert_eq!(samples.len(), 8);
}

#[test]
fn a_server_gets_to_know_the_console_and_the_app() {
    let (console, _, _) = known(series_x());
    let channel = if cfg!(feature = "debug-probes") {
        "sideload"
    } else {
        "release"
    };
    let identity = json!({
        "device_id": "0123456789abcdef0123456789abcdef",
        "device_name": "Den",
        "device_model": "Xbox Series X",
        "platform": "xbox",
        "client_name": "Bale",
        "client_version": "0.2.9058",
        "client_build": "9058",
        "client_channel": channel,
        "client_family": "tv",
    });
    assert_eq!(json!(console.identity().unwrap()), identity);
}

/// What a start tells the server of a console, whole.
fn recorded_claims() -> Value {
    serde_json::from_str(include_str!("../../../tests/data/claims.json")).unwrap()
}

#[test]
fn a_start_claims_what_was_recorded() {
    let (console, _, _) = known(series_x());
    assert_eq!(json!(console.claims(ALL)), recorded_claims());
}

/// A start claims the same decoders, so they are recorded once.
#[test]
fn auto_is_told_in_the_words_of_the_samples() {
    let samples = samples();
    let (console, fake, _) = known(series_x());
    console.refresh_match(|_| {});
    let mut told = lock(&fake.matched)[0].clone();
    assert_eq!(
        told["video_decode"].take(),
        recorded_claims()["capabilities"]["video_decode"]
    );
    told["video_decode"] = json!([]);
    assert_eq!(told, samples["display_match"]);
}

#[test]
fn a_question_nobody_knows_and_a_device_that_cant_be_read_fail_with_a_code() {
    let store = 0x8007_0005_u32 as i32;
    let (console, _, _) = console(Facts {
        device_id: Err(store),
        ..series_x()
    });
    let ask = |name: &str| console.answer(&json!({ "ask": name }));
    assert!(matches!(console.identity(), Err(code) if code == store));
    assert_eq!(ask("weather"), Err(0x8007_0057_u32 as i32));
    assert_eq!(console.answer(&json!({})), Err(0x8007_0057_u32 as i32));
}
