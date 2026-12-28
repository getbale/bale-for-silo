//! The rules under a film's opening, on their own: what C#'s own tests asked them, whose names each case has, and questions
//! drawn at random that the C# before Rust answered the same ("drawn").

use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::audio_selection::{MountedTrack, resolve_index};
use crate::av1_decoder;
use crate::dolby_vision7::{base_layer_track_index, validate_plan};
use crate::engine_output;
use crate::formatting::test_files::files;
use crate::models::{AudioTrack, FileVersion};
use crate::route::audio_track_index;
use crate::software_decode::{
    OpenedVideoStream, VideoDecodersArgs, normalize_codec, video_decoders_allowed,
};
use crate::tone_map;

fn cases(kind: &str, at_least: usize) -> Vec<Value> {
    let text = include_str!("../../../tests/fixtures/film-rules.json");
    let recorded: Value = serde_json::from_str(text).expect("the recorded cases");
    let cases = recorded[kind].as_array().expect("cases").clone();
    assert!(cases.len() >= at_least, "{kind}");
    cases
}

fn read<T: DeserializeOwned>(value: &Value) -> T {
    // From text, as the library gets it: some of a plan's numbers are words.
    serde_json::from_str(&value.to_string()).expect("as it was written")
}

fn files_of(case: &Value) -> Vec<FileVersion> {
    files(case["files"].clone())
}

/// An index, or why there is none.
fn answer(result: Result<i64, &str>) -> Value {
    result.map_or_else(|refused| json!(refused), |index| json!(index))
}

#[test]
fn the_engines_surfaces_are_as_deep_as_they_were() {
    for case in cases("engine_outputs", 60) {
        let output = engine_output::decide(&read(&case["asked"]), &files_of(&case));
        assert_eq!(json!(output), case["answer"], "{}", case["tests"]);
    }
}

#[test]
fn the_same_films_go_to_rav1g_with_the_same_settings() {
    for case in cases("av1_routes", 15) {
        let route = av1_decoder::route(&read(&case["asked"]), &files_of(&case));
        let expected: av1_decoder::RouteDecision = read(&case["answer"]);
        assert_eq!(route, expected, "{}", case["tests"]);
    }
}

#[test]
fn a_planned_track_is_found_among_the_opened_ones_or_refused() {
    let text = |value: &Value| value.as_str().map(str::to_owned);
    for case in cases("audio", 400) {
        let catalog = case["catalog"].as_array().map(|tracks| {
            let of = |track: &Value| AudioTrack {
                language: text(&track[0]),
                codec: text(&track[1]),
                channels: track[2].as_i64(),
                embedded_title: text(&track[3]),
                ..AudioTrack::default()
            };
            tracks.iter().map(of).collect::<Vec<_>>()
        });
        let of = |track: &Value| MountedTrack {
            stream_index: read(&track[0]),
            language: text(&track[1]),
            codec: text(&track[2]),
            channels: track[3].as_i64(),
            embedded_title: text(&track[4]),
            decodable: track[5] == json!(true),
        };
        let mounted: Vec<_> = case["mounted"]
            .as_array()
            .expect("tracks")
            .iter()
            .map(of)
            .collect();
        let is_ffmpeg = case["ffmpeg"] == json!(true);
        let found = resolve_index(
            case["plan"].as_i64(),
            catalog.as_deref(),
            &mounted,
            is_ffmpeg,
        );
        let found = match found {
            Ok(index) => json!(index),
            Err(failed) if failed.decoder_unsupported => json!("undecodable"),
            Err(_) => json!("failed"),
        };
        assert_eq!(found, case["answer"], "{case}");
    }
}

#[test]
fn a_place_in_the_catalog_is_a_place_in_the_files_order() {
    for case in cases("audio_places", 300) {
        let streams: Vec<i32> = read(&case["streams"]);
        let place = audio_track_index(case["ordinal"].as_i64(), &streams, read(&case["count"]));
        assert_eq!(answer(place.map(i64::from)), case["answer"], "{case}");
    }
}

#[test]
fn a_base_layer_is_the_files_first_video_or_refused() {
    for case in cases("base_layers", 300) {
        let streams: Vec<i32> = read(&case["streams"]);
        let place = base_layer_track_index(&streams, read(&case["count"]));
        assert_eq!(
            answer(place.map(|place| place as i64)),
            case["answer"],
            "{case}"
        );
    }
}

#[test]
fn only_a_plan_that_names_its_base_layer_plays_dolby_vision_7() {
    for case in cases("dolby_vision_plans", 50) {
        let went = validate_plan(&read(&case["plan"]));
        let went = went.map_or_else(|refused| json!(refused), |valid| json!(valid));
        assert_eq!(went, case["answer"], "{case}");
    }
}

#[test]
fn every_opened_video_has_the_decoder_of_its_route() {
    for case in cases("decoders", 59) {
        let streams = case["streams"].as_array().expect("streams").iter();
        let allowed = video_decoders_allowed(VideoDecodersArgs {
            software_video: case["software"] == json!(true),
            software_codec: read(&case["codec"]),
            streams: streams
                .map(|stream| OpenedVideoStream {
                    codec: read(&stream[0]),
                    software_decoder: stream[1] == json!(true),
                    system_decoder: stream[2] == json!(true),
                })
                .collect(),
        });
        assert_eq!(json!(allowed), case["answer"], "{case}");
    }
}

#[test]
fn a_codec_has_one_name() {
    for case in cases("codecs", 28) {
        let codec: Option<String> = read(&case[0]);
        assert_eq!(json!(normalize_codec(codec.as_deref())), case[1], "{case}");
    }
}

#[test]
fn the_stage_scales_down_only_what_the_display_cant_show() {
    for case in cases("versions", 47) {
        let version = case[1].as_str().expect("a version");
        let supports = tone_map::downscale_wrapper_supported(version);
        assert_eq!(json!(supports), case[2], "{case}");
    }
    for case in cases("downscales", 7) {
        let [video_width, video_height, width, height] =
            [0, 1, 2, 3].map(|at| case[at].as_i64().expect("pixels"));
        let scales = tone_map::downscale_to_display(video_width, video_height, width, height);
        assert_eq!(json!(scales), case[4], "{case}");
    }
}
