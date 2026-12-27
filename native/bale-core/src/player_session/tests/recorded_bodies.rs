//! Every body and rule of a session as the app's first version (PlaybackStartBuilder.cs, PlaybackReplan.cs,
//! PlaybackClient.cs) had it, recorded while its own tests ran, compared byte for byte.
//!
//! The fixture has one value a line that comes more than once, an empty line, and then a case a line: its name, what it
//! was given and what came of it. «n» stands for the value on line n, from 0.

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::buffering::Mode;
use crate::playback_plan::PlaybackPlan;
use crate::player_session::adoption::*;
use crate::player_session::contract::*;
use crate::player_session::features::*;
use crate::player_session::replan_body::*;
use crate::player_session::start_body::*;
use crate::player_session::withdraw::FailedRoute;

const CASES: &str = include_str!("../../../tests/fixtures/player-session-bodies.txt");

fn whole(text: &str, shared: &[String]) -> String {
    let mut parts = text.split('«');
    let mut whole = parts.next().unwrap().to_owned();
    for part in parts {
        let (number, rest) = part.split_once('»').unwrap();
        whole.push_str(&shared[number.parse::<usize>().unwrap()]);
        whole.push_str(rest);
    }
    whole
}

fn read<T: DeserializeOwned>(value: &Value) -> T {
    serde_json::from_value(value.clone()).unwrap_or_else(|error| panic!("{error}: {value}"))
}

/// A number that JSON has no way to write is a name.
fn seconds(value: &Value) -> f64 {
    match value.as_str() {
        Some("NaN") => f64::NAN,
        Some("Infinity") => f64::INFINITY,
        Some("-Infinity") => f64::NEG_INFINITY,
        _ => value.as_f64().unwrap(),
    }
}

fn json_of(value: &impl serde::Serialize) -> String {
    serde_json::to_string(value).unwrap()
}

#[derive(Deserialize)]
struct Given {
    plan_attempt_id: String,
    prior_attempted_keys: Vec<String>,
    attempt_count: i32,
}

/// The first version threw; what it said stands for which mistake it was.
fn refused(output: &Value) -> Option<(&str, &str)> {
    Some((output["error"].as_str()?, output["message"].as_str()?))
}

fn replanned(
    input: &Value,
    ask: impl FnOnce(&Playing) -> Result<ReplanBody, InvalidReplan>,
) -> String {
    let given: Given = read(input);
    let (start, plan): (StartBody, PlaybackPlan) = (read(&input["start"]), read(&input["plan"]));
    let playing = Playing {
        start: &start,
        plan: &plan,
        plan_attempt_id: &given.plan_attempt_id,
        attempted_keys: &given.prior_attempted_keys,
        count: given.attempt_count,
        position: seconds(&input["source_position_seconds"]),
    };
    match ask(&playing) {
        Ok(body) => sent_as(body),
        Err(invalid) => json_of(&invalid),
    }
}

fn sent_as(mut body: ReplanBody) -> String {
    body.replan_request_id = "replan-id".to_owned();
    json_of(&body)
}

fn index(value: &Value) -> Option<i32> {
    value.as_i64().map(|index| index as i32)
}

fn limits(input: &Value) -> Limits {
    Limits {
        mode: read::<Mode>(&input["mode"]),
        ignored: input["ignore_limits"].as_bool().unwrap(),
    }
}

fn outcome(name: &str, input: &Value) -> String {
    match name {
        "start_body" => {
            let selection = &input["selection"];
            let picked = selection["file_id"].as_str();
            let arguments = json!({
                "file_id": picked.or(input["file_id"].as_str()),
                "manages_dynamic_range": input["manages_dynamic_range"],
                "profile_id": input["profile_id"],
                "attempt_id": input["attempt_id"],
                "audio_index": selection["audio_index"],
                "subtitle_index": selection["subtitle_index"],
                "device": input["device"],
                "client": input["identity"],
            });
            let mut arguments: StartArguments = read(&arguments);
            let position = &input["start_position"];
            arguments.start_position = (!position.is_null()).then(|| seconds(position));
            match start_body(arguments) {
                Ok(body) => json_of(&body),
                Err(invalid) => json_of(&invalid),
            }
        }
        "sent_start" => {
            let connection = Connection {
                sends_estimates: input["speed"].as_bool().unwrap(),
                estimate_kbps: index(&input["estimate"]),
                limits: limits(input),
            };
            let offered: Option<Vec<Option<String>>> = read(&input["server_features"]);
            let installation = input["installation_id"].as_str().unwrap();
            let body: StartBody = read(&input["request"]);
            let offered = offered.unwrap_or_default();
            json_of(&negotiate_start(&body, installation, &offered, connection).0)
        }
        "sent_replan" => {
            let added: Vec<String> = read(&input["added"]);
            let installation = input["installation_id"].as_str().unwrap();
            let body = read(&input["request"]);
            sent_as(negotiate_replan(body, installation, &added, limits(input)))
        }
        "replan.failure" => {
            let route: Option<FailedRoute> = read(&input["route"]);
            let failure = read(&input["failure"]);
            replanned(input, |playing| {
                after_failure(playing, failure, route.as_ref())
            })
        }
        "replan.tone_map" => replanned(input, |playing| {
            after_tone_map_failure(playing, playing.start.clone())
        }),
        "replan.hdr_output" => replanned(input, after_hdr_output_failure),
        "replan.seek" => replanned(input, for_seek),
        "replan.tracks" => replanned(input, |playing| {
            for_tracks(
                playing,
                index(&input["audio_index"]),
                index(&input["subtitle_index"]),
            )
        }),
        "replan.quality" => {
            let step = read(&input["change"]);
            replanned(input, |playing| for_quality(playing, &step))
        }
        "replan.with_client" => {
            let mut body: ReplanBody = read(&input["request"]);
            if let Some(step) = read::<Option<QualityStep>>(&input["client"]) {
                keep_lowered(&mut body, &step);
            }
            sent_as(body)
        }
        "replan.audio_report" => {
            let mut body: ReplanBody = read(&input["request"]);
            only_report(&mut body);
            sent_as(body)
        }
        "transport_change" => json_of(&transport_change(
            &read(&input["playing"]),
            &read(&input["answer"]),
        )),
        "audio_report_change" => json_of(&audio_report_change(
            &read(&input["playing"]),
            &read(&input["answer"]),
        )),
        "switches_audio_locally" => {
            let plan: Option<PlaybackPlan> = read(&input["plan"]);
            let audio = index(&input["audio_index"]).unwrap();
            json_of(&plan.is_some_and(|plan| switches_audio_itself(&plan, audio)))
        }
        "with_tracks" => {
            let mut start: StartBody = read(&input["start"]);
            take_tracks(&mut start, &read(&input["tracks"]));
            json_of(&start)
        }
        "classify" => {
            let is = |name: &str| input[name].as_bool().unwrap();
            let (is_decoder, is_network) = (is("is_decoder_error"), is("is_network_error"));
            json_of(&classify(index(&input["hresult"]), is_decoder, is_network))
        }
        _ => panic!("{name}"),
    }
}

#[test]
fn every_body_is_what_it_was() {
    let (values, cases) = CASES.split_once("\n\n").unwrap();
    let mut shared = Vec::new();
    for value in values.lines() {
        let value = whole(value, &shared);
        shared.push(value);
    }
    let mut wrong = Vec::new();
    let mut compared = 0;
    for case in cases.lines() {
        let mut parts = case.splitn(3, '\t');
        let name = parts.next().unwrap();
        let input = serde_json::from_str(&whole(parts.next().unwrap(), &shared)).unwrap();
        let expected = whole(parts.next().unwrap(), &shared);
        let actual = outcome(name, &input);
        let is_same = match refused(&serde_json::from_str(&expected).unwrap()) {
            Some(error) => is_refusal(name, error, &actual),
            None => actual == expected,
        };
        compared += 1;
        if !is_same {
            wrong.push(first_difference(name, &expected, &actual));
        }
    }
    let first = wrong
        .iter()
        .take(12)
        .cloned()
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        wrong.is_empty(),
        "{} of {compared} differ\n{first}",
        wrong.len()
    );
    assert!(compared > 100, "{compared}");
}

/// The bodies are long: only the piece around the first byte that differs.
fn first_difference(name: &str, was: &str, is: &str) -> String {
    let same = was.bytes().zip(is.bytes()).take_while(|(a, b)| a == b);
    let from = same.count().saturating_sub(60);
    let piece = |text: &str| {
        let bytes = &text.as_bytes()[from.min(text.len())..];
        String::from_utf8_lossy(&bytes[..bytes.len().min(180)]).into_owned()
    };
    format!("{name}\n  was {}\n  is  {}", piece(was), piece(is))
}

/// Which exception stood for a mistake that has a name now.
fn is_refusal(name: &str, (kind, message): (&str, &str), actual: &str) -> bool {
    let expected = match (kind, message) {
        ("InvalidDataException", "The playback plan has no recovery identity.") => "no_identity",
        ("ArgumentOutOfRangeException", message) if message.contains("attemptCount") => "count",
        ("ArgumentOutOfRangeException", message) if message.contains("osition") => "position",
        ("ArgumentOutOfRangeException", message) if message.contains("Index") => "tracks",
        ("ArgumentException", message) if message.contains("Software video") => "software_decoder",
        ("ArgumentOutOfRangeException", message) if message.contains("device") => "channels",
        ("ArgumentOutOfRangeException", message) if message.contains("selection") => {
            return ["\"audio\"", "\"subtitle\""].contains(&actual);
        }
        _ => panic!("{name}: {kind} {message}"),
    };
    actual == format!("\"{expected}\"")
}
