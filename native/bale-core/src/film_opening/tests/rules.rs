use serde_json::{Value, json};

use super::{changed, film, open, question};
use crate::film_opening::{
    DolbyRoute, MediaOptions, Question, StartWindow, is_dolby, reopens_for_dolby, rest_of,
};
use crate::formatting::test_files::files;

fn option(opening: &super::Opening, key: &str) -> Option<String> {
    let source = opening.source.as_ref().expect("FFmpeg opens it");
    source.settings.options.get(key).map(str::to_owned)
}

#[test]
fn a_resume_opens_on_a_keyframe_near_its_place_and_any_other_start_exactly() {
    let resume = open(
        changed(&[("/place", json!(3.0)), ("/resumes", json!(true))]),
        &film(2),
    );
    assert_eq!(
        resume.window,
        StartWindow {
            place: 3.0,
            from: 0.0,
            to: 6.0
        }
    );
    assert_eq!(option(&resume, "bale_start_from_ms").as_deref(), Some("0"));
    let start = open(changed(&[("/place", json!(3.0))]), &film(2));
    assert_eq!(start.window, StartWindow::exact(3.0));
    assert!(start.source.is_some_and(|source| source.opens_at_start));
}

#[test]
fn the_player_seeks_itself_to_a_paused_start_and_never_in_a_forward_only_film() {
    for change in [("/paused", json!(true)), ("/stream", json!("hls"))] {
        let opening = open(changed(&[("/place", json!(90.0)), change]), &film(2));
        assert_eq!(option(&opening, "bale_start_ms"), None);
        assert!(!opening.source.expect("FFmpeg opens it").opens_at_start);
    }
}

/// The place, the first and the last keyframe that will do, and the mode.
fn start_of(
    changes: &[(&str, serde_json::Value)],
    way: Option<&str>,
) -> ([Option<String>; 4], bool) {
    let mut question = changed(changes);
    question["overrides"] = json!({"open_at": way});
    let opening = open(question, &film(2));
    let keys = [
        "bale_start_ms",
        "bale_start_from_ms",
        "bale_start_to_ms",
        "bale_start_mode",
    ];
    let set = keys.map(|key| option(&opening, key));
    (
        set,
        opening.source.is_some_and(|source| source.opens_at_start),
    )
}

#[test]
fn the_wrapper_gets_the_place_and_its_window_in_whole_milliseconds() {
    let set = |options: [&str; 3]| {
        let [place, from, to] = options.map(|option| Some(option.to_owned()));
        ([place, from, to, None], true)
    };
    let resume = |codec: &str| {
        let codec = ("/plan/source/video_codec", json!(codec));
        start_of(
            &[("/place", json!(600.0)), ("/resumes", json!(true)), codec],
            None,
        )
    };
    assert_eq!(resume("h264"), set(["600000", "595000", "603000"]));
    assert_eq!(resume("hevc"), set(["600000", "595000", "603000"]));
    // Software video lands on a keyframe wherever it goes: any before the place will do.
    assert_eq!(resume("av1"), set(["600000", "1", "603000"]));
    let exact = start_of(&[("/place", json!(1493.0004))], None);
    assert_eq!(exact, set(["1493000"; 3]));
}

#[test]
fn the_debug_ways_either_open_there_or_leave_it_to_the_engine() {
    let ways = [
        (Some("window"), true, None, true),
        (Some("exact"), true, None, true),
        (Some("seek"), false, Some("1"), true),
        (Some("off"), false, None, false),
    ];
    for (way, opens_there, mode, asked) in ways {
        let (options, opens) = start_of(&[("/place", json!(600.0))], way);
        assert_eq!(opens, opens_there, "{way:?}");
        assert_eq!(options[3].as_deref(), mode, "{way:?}");
        assert!(
            options[..3].iter().all(|option| option.is_some() == asked),
            "{way:?}"
        );
    }
}

/// An HDR10 film at 4K on a television in SDR, which the console's stage maps and makes smaller.
#[test]
fn the_stage_is_asked_for_8_bits_only_where_it_is_set_up_and_can_dither() {
    let depth = |changes: &[(&str, serde_json::Value)], overrides: Option<serde_json::Value>| {
        let hdr = json!({"media_file_id": "film", "video_codec": "hevc", "width": 3840, "height": 2160, "bit_depth": 10, "dynamic_range": "hdr10"});
        let mut question = changed(&[&[("/plan/source", hdr)], changes].concat());
        if let Some(overrides) = overrides {
            question["overrides"] = overrides;
        }
        option(&open(question, &film(2)), "bale_tonemap_output_depth")
    };
    assert_eq!(depth(&[], None).as_deref(), Some("8"));
    // Unset, not 10: the wrapper keeps the stage's own depth.
    assert_eq!(
        depth(&[("/console/stage_dithered_nv12", json!(false))], None),
        None
    );
    assert_eq!(depth(&[("/display/bits_per_pixel", json!(30))], None), None);
    let system = json!({"decoder": "system"});
    assert_eq!(depth(&[], Some(system)), None);
}

#[test]
fn a_forward_only_film_lasts_from_its_beginning_to_the_end_of_the_title() {
    assert_eq!(rest_of(Some(5400.0), 1800.0), Some(3600.0));
    // The title's length is only what the server says.
    assert_eq!(rest_of(Some(5400.0), 6000.0), Some(1.0));
    assert_eq!(rest_of(Some(0.0), 0.0), None);
    assert_eq!(rest_of(None, 10.0), None);
}

#[test]
fn only_a_track_of_the_catalog_is_opened_with() {
    let planned = |index: i64, tracks: usize| {
        let audio = json!({"id": "audio", "index": index});
        let question = changed(&[("/plan/selected_tracks/audio", audio)]);
        option(&open(question, &film(tracks)), "bale_audio_ordinal")
    };
    assert_eq!(planned(1, 2).as_deref(), Some("1"));
    assert_eq!(planned(2, 2), None);
    assert_eq!(planned(-1, 2), None);
    assert_eq!(planned(0, 0), None);
}

#[test]
fn a_file_that_is_not_the_titles_has_no_catalog() {
    let opening = open(changed(&[("/file", json!(null))]), &film(2));
    assert_eq!(option(&opening, "bale_audio_ordinal"), None);
}

#[test]
fn a_release_reads_no_overrides_and_differs_from_an_untouched_debug_build() {
    let mut debug = question();
    debug["overrides"] = json!({});
    let (release, debug) = (open(question(), &film(2)), open(debug, &film(2)));
    assert_eq!(option(&release, "bale_demux"), None);
    assert_eq!(option(&debug, "bale_demux").as_deref(), Some("2"));
}

#[test]
fn what_only_the_mount_knows_is_added_while_it_opens() {
    let mut options = MediaOptions::default();
    options.draw_subtitles(Some(4), 0);
    options.draw_subtitles(None, 7);
    options.hand_captions(0);
    options.hand_captions(1_000_000_000);
    assert_eq!(options, MediaOptions::default());
    options.draw_subtitles(Some(4), 7);
    options.hand_captions(999_999_999);
    options.read_packets(11, 12);
    let set: Vec<_> = options.iter().collect();
    let expected = [
        ("bale_subtitle_stream", "4"),
        ("bale_subtitle_sink", "7"),
        ("bale_cc_sink", "999999999"),
        ("bale_packet_source_api", "11"),
        ("bale_packet_source", "12"),
    ];
    assert_eq!(set, expected);
}

#[test]
fn ffmpeg_decodes_aac_with_more_channels_than_windows_decoder_takes() {
    let aac = |channels: i64| json!({"codec": "aac", "channels": channels});
    let line = "player: FFmpeg decodes AAC (channels=8, Windows' decoder takes 6)";
    for (tracks, is_windows) in [
        (json!([aac(8)]), false),
        (json!([aac(6)]), true),
        (json!([{"codec": "aac"}]), true),
        (json!(null), true),
        // Any of them, whichever plays, and by its other names.
        (json!([aac(8), aac(2)]), false),
        (json!([aac(2), {"codec": "mp4a", "channels": 8}]), false),
        (json!([{"codec": "eac3", "channels": 8}, aac(2)]), true),
    ] {
        let film = json!([{"file_id": "film", "codec_video": "h264", "audio_tracks": tracks}]);
        let opening = open(question(), &files(film));
        let source = opening.source.as_ref().expect("FFmpeg opens it");
        let settings = &source.settings;
        assert_eq!(settings.windows_decodes_aac, is_windows, "{tracks}");
        assert_eq!(source.lines.iter().any(|it| it == line), !is_windows);
        // The recorded answers say it only of a film that needs it.
        let said = serde_json::to_value(settings).unwrap();
        let said = said.get("windows_decodes_aac").cloned();
        assert_eq!(said, (!is_windows).then_some(json!(false)));
    }
    // Another file of the title is not the one that plays.
    let other = json!([{"file_id": "film", "audio_tracks": [aac(6)]},
        {"file_id": "other", "audio_tracks": [aac(8)]}]);
    let opening = open(question(), &files(other));
    let source = opening.source.expect("FFmpeg opens it");
    assert!(source.settings.windows_decodes_aac);
}

#[test]
fn huitzil_gets_the_films_own_subtitles_undecoded_until_told_not_to() {
    let packets = |overrides: Option<Value>| {
        let mut asked = question();
        if let Some(overrides) = overrides {
            asked["overrides"] = overrides;
        }
        let asked: Question = serde_json::from_value(asked).expect("a question");
        let mut options = MediaOptions::default();
        asked.hand_subtitle_packets(&mut options);
        let set = options.iter().map(|(key, value)| format!("{key}={value}"));
        set.collect::<Vec<_>>()
    };
    assert_eq!(packets(None), ["bale_sub_packets=1"]);
    assert_eq!(packets(Some(json!({}))), ["bale_sub_packets=1"]);
    assert!(packets(Some(json!({"sub_packets_off": true}))).is_empty());
    // The settings of the film itself don't have it: the wrapper wants a sink with it.
    let opening = open(question(), &film(2));
    assert_eq!(option(&opening, "bale_sub_packets"), None);
}

#[test]
fn an_option_set_again_keeps_its_place() {
    let mut options = MediaOptions::default();
    options.set("a", "1");
    options.set("b", "1");
    options.set("a", "2");
    assert_eq!(options.iter().collect::<Vec<_>>(), [("a", "2"), ("b", "1")]);
    options.remove("a");
    assert!(!options.has("a"));
}

#[test]
fn only_a_pick_into_dolby_on_the_system_decoder_opens_the_film_again() {
    assert!(is_dolby(Some("EAC3")) && is_dolby(Some("ac3")));
    assert!(!is_dolby(Some("truehd")) && !is_dolby(None));
    assert!(reopens_for_dolby(Some("eac3"), true));
    assert!(!reopens_for_dolby(Some("eac3"), false));
    assert!(!reopens_for_dolby(Some("aac"), true));
}

#[test]
fn ffmpeg_decodes_dolby_only_for_a_plain_output() {
    assert_eq!(DolbyRoute::choose(Some(0)), DolbyRoute::Ffmpeg);
    assert_eq!(DolbyRoute::choose(Some(2)), DolbyRoute::SystemForAtmos);
    for unknown in [None, Some(1), Some(-1), Some(3)] {
        assert_eq!(DolbyRoute::choose(unknown), DolbyRoute::System);
    }
}
