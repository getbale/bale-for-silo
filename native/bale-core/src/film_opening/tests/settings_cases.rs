//! The settings, and the check of the decoders, for every route on which C#'s own tests opened a film: recorded from the old
//! code by those tests, whose names each case has.

use serde_json::{Value, json};

use super::question;
use super::recorded::set_only;
use crate::av1_decoder;
use crate::film_opening::{Overrides, Question};
use crate::film_streams::{DecodedBy, Decoders, FoundVideo};
use crate::route::RouteDecision;

fn cases(kind: &str) -> Vec<Value> {
    let text = include_str!("../../../tests/fixtures/film-settings.json");
    let recorded: Value = serde_json::from_str(text).expect("the recorded cases");
    recorded[kind].as_array().expect("cases").clone()
}

fn route(case: &Value) -> RouteDecision {
    serde_json::from_value(case["route"].clone()).expect("a route")
}

fn overrides(case: &Value) -> Option<Overrides> {
    let overrides = case.get("overrides")?.clone();
    Some(serde_json::from_value(overrides).expect("overrides"))
}

/// A question about nothing but what the case differs in.
fn question_of(case: &Value) -> Question {
    let mut asked = question();
    asked["console"]["stage"] = case.get("stage").cloned().unwrap_or(json!(true));
    asked["attempt"]["sdr_white_nits"] = case.get("nits").cloned().unwrap_or(json!(100));
    // The case says who decodes Dolby; the console's outputs that lead to it are 0 and 2.
    let dolby = case.get("dolby").and_then(Value::as_i64);
    asked["console"]["dolby_output"] = json!(dolby);
    let mut asked: Question = serde_json::from_value(asked).expect("a question");
    asked.overrides = overrides(case);
    asked
}

#[test]
fn every_route_gets_the_settings_it_had() {
    let cases = cases("settings");
    assert!(cases.len() >= 160);
    for case in cases {
        let av1 = case.get("av1").cloned().unwrap_or(json!({}));
        let av1: av1_decoder::RouteDecision = serde_json::from_value(av1).expect("a decoder");
        let went = question_of(&case).video_settings(&route(&case), &av1, &mut Vec::new());
        let expected =
            (case.get("settings").cloned()).ok_or(case["refused"].as_str().unwrap_or(""));
        let went = went.map(|settings| {
            let mut settings = serde_json::to_value(&settings).expect("JSON");
            // The film's own length, which these cases are not about.
            settings["auto_extend_duration"] = json!(false);
            // A flag that says no counts for this one.
            let hdr = settings["hdr"].clone();
            let mut settings = set_only(&settings);
            if hdr == json!(false) {
                settings["hdr"] = hdr;
            }
            settings
        });
        assert_eq!(went, expected, "{}", case["tests"]);
    }
}

#[test]
fn a_film_opens_only_with_the_decoders_its_route_had() {
    let cases = cases("decoders");
    assert!(cases.len() >= 65);
    for case in cases {
        let videos = case["videos"].as_array().expect("streams").iter();
        let videos: Vec<FoundVideo> = videos
            .map(|video| FoundVideo {
                stream: video[0].as_i64().expect("a number") as i32,
                codec: video[1].as_str().map(str::to_owned),
                by: match video[2].as_str() {
                    Some("system") => DecodedBy::System,
                    Some("software") => DecodedBy::Software,
                    Some("d3d11") => DecodedBy::D3d11,
                    _ => DecodedBy::Unknown,
                },
            })
            .collect();
        let (route, overrides) = (route(&case), overrides(&case));
        let decoders = Decoders {
            route: &route,
            rav1g: case["rav1g"] == json!(true),
            overrides: overrides.as_ref(),
            current: videos.first().map(|video| video.stream),
            videos: &videos,
        };
        let refused = decoders.check().err();
        assert_eq!(refused, case["refused"].as_str(), "{}", case["tests"]);
    }
}
