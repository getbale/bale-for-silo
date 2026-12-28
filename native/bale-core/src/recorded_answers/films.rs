//! What the app says it can play, the display's modes, the addresses in a playlist, what a decoder logs, and the bodies of
//! starts and new plans.

use serde::Deserialize;

use super::*;
use crate::hardware::Limits;
use crate::models::{DisplayMode, PlaybackPlan};
use crate::player_session::body_probe;
use crate::player_subtitles::drawn;
use crate::{av1_decoder, display, evidence, hls};

#[derive(Deserialize)]
struct Hardware {
    hardware: Option<Limits>,
    rav1g: bool,
}

#[derive(Deserialize)]
struct Modes {
    current: DisplayMode,
    modes: Vec<DisplayMode>,
}

fn run(name: &str, with: &Value, _: Api, _: &Memory) -> Outcome {
    let text = |name: &str| with[name].as_str().expect("a text");
    let answer = match name {
        "evidence.baseline" => json!(evidence::baseline()),
        "evidence.embedded_bitmap_subtitle_codecs" => {
            json!(evidence::EMBEDDED_BITMAP_SUBTITLE_CODECS)
        }
        "evidence.for_hardware" => {
            let asked: Hardware = read(with);
            json!(evidence::for_hardware(asked.hardware.as_ref(), asked.rav1g))
        }
        "evidence.video_decode" => {
            let asked: Hardware = read(with);
            json!(evidence::video_decode(asked.hardware.as_ref(), asked.rav1g))
        }
        "subtitles.in_brief" => {
            let plan: PlaybackPlan = read(&with["plan"]);
            json!(drawn::in_brief(&plan, text("server")))
        }
        "av1_decoder.parse_log" => json!(av1_decoder::parse_log(with.as_str().expect("a line"))),
        "av1_decoder.describe" => json!(av1_decoder::describe(&read(with))),
        "display.pick_mode" => json!(display::pick_mode(&read(with))),
        "display.pick_hdr10_mode" => {
            let asked: Modes = read(with);
            json!(display::pick_hdr10_mode(&asked.current, &asked.modes))
        }
        "hls.resolve_child" => {
            json!(hls::resolve_child(
                text("base"),
                text("reference"),
                text("server")
            ))
        }
        "body" => {
            let body = body_probe::outcome(text("name"), &with["input"]).expect("a body");
            let mut body: Value = read(&json!(body));
            // Every new plan has an id of its own.
            if let Some(body) = body.as_object_mut() {
                body.remove("replan_request_id");
            }
            body
        }
        name => panic!("no call {name}"),
    };
    Ok((answer, None))
}

#[test]
fn claims_modes_and_addresses_are_what_was_recorded() {
    let fixture = include_str!("../../tests/fixtures/film-answers.txt");
    replay(fixture, 320, run);
}

#[test]
fn bodies_of_starts_and_new_plans_are_what_was_recorded() {
    let fixture = include_str!("../../tests/fixtures/film-body-answers.txt");
    replay(fixture, 80, run);
}
