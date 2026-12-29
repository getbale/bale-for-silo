//! The rules that a film goes by, asked with what the first version's tests asked them, whose names the cases have: how it is
//! opened and routed, its range, its tracks' rows and its figures. Those tests held when the answers were recorded.
//!
//! The fixture has one value a line that comes more than once, an empty line, and then a case a line: the rule, the test, the
//! title's own JSON, the question and the answer. «n» stands for the value on line n, from 0.

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::catalog::title::Title;
use crate::models::{FileVersion, PlaybackPlan};
use crate::playback_stats::{metadata_id, plan_facts::plan_facts, rows::hud_rows};
use crate::player_session::tests::recorded_bodies::whole as with_shared_values;
use crate::{
    av1_decoder, buffering, display, dolby_vision7, evidence, tone_map, track_preferences,
};

const CASES: &str = include_str!("../tests/fixtures/film-rule-questions.txt");

#[derive(Deserialize)]
struct OfPlan {
    plan: PlaybackPlan,
}

#[derive(Deserialize)]
struct ToneMap {
    plan: PlaybackPlan,
    sdr_output: bool,
    hls_through_ffmpeg: bool,
}

/// From the text, as the app gets it: a number like NaN has its name there, which is borrowed.
fn read<T: DeserializeOwned>(value: &Value) -> T {
    serde_json::from_str(&value.to_string()).unwrap_or_else(|error| panic!("{error}: {value}"))
}

fn answer(rule: &str, title: &Value, question: &Value) -> Value {
    let title = Title::read(title.to_string().as_bytes(), "https://silo.example").ok();
    let files: &[FileVersion] = title.as_ref().map_or(&[], Title::versions);
    match rule {
        "film.opening" => json!(read::<crate::film_opening::Question>(question).answer(files)),
        "tracks" => {
            let tracks = (read(&question["audio"]), read(&question["subtitle"]));
            let auto: Option<_> = read(&question["match"]);
            let file = question["file"].as_str();
            let title = title.expect("a title");
            json!(title.track_rows(read(&question["kind"]), file, tracks, auto.as_ref()))
        }
        "tone_map.requires_tone_map" => {
            let asked: ToneMap = read(question);
            let hls = asked.hls_through_ffmpeg;
            json!(tone_map::requires_tone_map(
                &asked.plan,
                asked.sdr_output,
                files,
                hls
            ))
        }
        "tone_map.has_hdr_output" => json!(tone_map::has_hdr_output(&read(question))),
        "playback_stats.plan_facts" => json!(plan_facts(&read(question), files)),
        "playback_stats.hud_rows" => json!(hud_rows(&read(question))),
        "playback_stats.metadata_ids" => {
            let values = read::<Vec<Option<String>>>(question);
            let ids = values.iter().map(|value| metadata_id(value.as_deref()));
            json!(ids.collect::<Vec<_>>())
        }
        "display.requires_hdr10" => json!(display::requires_hdr10(&read::<OfPlan>(question).plan)),
        "dolby_vision7.requires_base_layer" => {
            json!(dolby_vision7::requires_base_layer(
                &read::<OfPlan>(question).plan
            ))
        }
        "av1_decoder.remount_on_dav1d" => json!(av1_decoder::remount_on_dav1d(&read(question))),
        "buffering.step_down_estimate" => json!(buffering::step_down_estimate(read(question))),
        "buffering.lower_rung" => json!(buffering::lower_rung_index(&read(&question["plan"]))),
        "tracks.choice_return_with" => {
            let pending: Option<_> = read(&question["pending"]);
            let owner = question["owner_id"].as_str().expect("an owner");
            let kind = read(&question["kind"]);
            json!(track_preferences::choice_return_with(
                pending.as_ref(),
                owner,
                kind
            ))
        }
        "evidence.hardware_preference_decode" => json!(evidence::hardware_preference_decode()),
        rule => panic!("no rule {rule}"),
    }
}

#[test]
fn every_rule_answers_what_it_did() {
    let (values, cases) = CASES.split_once("\n\n").expect("values and cases");
    let mut shared = Vec::new();
    for value in values.lines() {
        shared.push(with_shared_values(value, &shared));
    }
    let mut compared = 0;
    for case in cases.lines() {
        let mut parts = case.split('\t');
        let mut next = || parts.next().expect("five parts");
        let (rule, test) = (next(), next());
        let mut value = || -> Value {
            let text = with_shared_values(next(), &shared);
            serde_json::from_str(&text).unwrap_or_else(|error| panic!("{test}: {error}"))
        };
        let (title, question, expected) = (value(), value(), value());
        let actual = answer(rule, &title, &question);
        assert_eq!(actual, expected, "{rule} in {test}: {question}");
        compared += 1;
    }
    assert!(compared > 900, "{compared}");
}
