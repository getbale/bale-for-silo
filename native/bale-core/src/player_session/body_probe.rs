//! The bodies and rules of a play by name, each on its own, for the tests: the recorded cases (tests/recorded_bodies.rs)
//! and the .NET tests that ask a play for its body without a server.

use serde::Deserialize;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::value::{RawValue, to_raw_value};
use serde_json::{Value, json};

use super::adoption::*;
use super::contract::*;
use super::delivery_choice::DeliveryChoice;
use super::features::*;
use super::plan_summary::{self, Figures, PlanIdentity};
use super::replan_body::*;
use super::start_body::*;
use super::withdraw::FailedRoute;
use crate::buffering::Mode;
use crate::playback_plan::PlaybackPlan;

/// The text says what couldn't be read.
type Outcome = Result<Box<RawValue>, String>;

#[derive(Deserialize)]
pub struct Probe {
    name: String,
    input: Value,
}

/// What couldn't be read is a text, as a mistake's name is.
pub fn probe(probe: Probe) -> Option<Box<RawValue>> {
    let outcome = outcome(&probe.name, &probe.input);
    outcome.or_else(|error| answer(&error)).ok()
}

fn read<T: DeserializeOwned>(value: &Value) -> Result<T, String> {
    T::deserialize(value).map_err(|error| error.to_string())
}

fn answer(value: &impl Serialize) -> Outcome {
    to_raw_value(value).map_err(|error| error.to_string())
}

/// A mistake answers with its name instead of a body.
fn body<B: Serialize, I: Serialize>(body: Result<B, I>) -> Outcome {
    match body {
        Ok(body) => answer(&body),
        Err(invalid) => answer(&invalid),
    }
}

/// A number that JSON has no way to write is a name.
fn seconds(value: &Value) -> f64 {
    match value.as_str() {
        Some("Infinity") => f64::INFINITY,
        Some("-Infinity") => f64::NEG_INFINITY,
        _ => value.as_f64().unwrap_or(f64::NAN),
    }
}

#[derive(Deserialize)]
struct Given {
    start: StartBody,
    plan: PlaybackPlan,
    plan_attempt_id: String,
    prior_attempted_keys: Vec<String>,
    attempt_count: i32,
}

fn new_plan(
    input: &Value,
    ask: impl FnOnce(&Playing) -> Result<ReplanBody, InvalidReplan>,
) -> Outcome {
    let given: Given = read(input)?;
    body(ask(&Playing {
        start: &given.start,
        plan: &given.plan,
        plan_attempt_id: &given.plan_attempt_id,
        attempted_keys: &given.prior_attempted_keys,
        count: given.attempt_count,
        position: seconds(&input["source_position_seconds"]),
    }))
}

fn limits(input: &Value) -> Result<Limits, String> {
    Ok(Limits {
        mode: read::<Mode>(&input["mode"])?,
        ignored: read(&input["ignore_limits"])?,
    })
}

pub fn outcome(name: &str, input: &Value) -> Outcome {
    match name {
        "start_body" => start(input),
        "delivery" => {
            let choice: DeliveryChoice = read(&input["delivery"])?;
            let mut start = read(&input["start"])?;
            choice.apply(&mut start);
            answer(&start)
        }
        "sent_start" => {
            let connection = Connection {
                sends_estimates: read(&input["speed"])?,
                estimate_kbps: read(&input["estimate"])?,
                limits: limits(input)?,
            };
            let offered: Option<Vec<Option<String>>> = read(&input["server_features"])?;
            let (installation, body): (String, _) =
                (read(&input["installation_id"])?, read(&input["request"])?);
            let offered = offered.unwrap_or_default();
            answer(&negotiate_start(&body, &installation, &offered, connection).0)
        }
        "sent_replan" => {
            let (installation, added): (String, Vec<String>) =
                (read(&input["installation_id"])?, read(&input["added"])?);
            let body = read(&input["request"])?;
            answer(&negotiate_replan(
                body,
                &installation,
                &added,
                limits(input)?,
            ))
        }
        "plan_summary" => summary(input),
        "transport_change" | "audio_report_change" => {
            let (playing, answered) = (read(&input["playing"])?, read(&input["answer"])?);
            answer(&match name {
                "transport_change" => transport_change(&playing, &answered),
                _ => audio_report_change(&playing, &answered),
            })
        }
        "switches_audio_locally" => {
            let plan: Option<PlaybackPlan> = read(&input["plan"])?;
            let audio = read(&input["audio_index"])?;
            answer(&plan.is_some_and(|plan| switches_audio_itself(&plan, audio)))
        }
        "with_tracks" => {
            let mut start = read(&input["start"])?;
            take_tracks(&mut start, &read(&input["tracks"])?);
            answer(&start)
        }
        "with_local_audio" => {
            let mut start: StartBody = read(&input["start"])?;
            let mut plan: PlaybackPlan = read(&input["plan"])?;
            let taken = take_switched_audio(&mut start, &mut plan, read(&input["audio_index"])?);
            let tracks = plan.selected_tracks.and_then(|tracks| tracks.audio);
            let audio = tracks.map(|audio| json!({ "id": audio.id, "index": audio.index }));
            body(taken.map(|()| json!({ "start": start, "audio": audio })))
        }
        "classify" => answer(&classify(
            read(&input["hresult"])?,
            read(&input["is_decoder_error"])?,
            read(&input["is_network_error"])?,
        )),
        _ => replan(name, input),
    }
}

fn start(input: &Value) -> Outcome {
    let selection = &input["selection"];
    let picked = &selection["file_id"];
    let arguments = json!({
        "file_id": if picked.is_null() { &input["file_id"] } else { picked },
        "manages_dynamic_range": input["manages_dynamic_range"],
        "profile_id": input["profile_id"],
        "attempt_id": input["attempt_id"],
        "audio_index": selection["audio_index"],
        "subtitle_index": selection["subtitle_index"],
        "device": input["device"],
        "client": input["identity"],
    });
    let mut arguments: StartArguments = read(&arguments)?;
    let position = &input["start_position"];
    arguments.start_position = (!position.is_null()).then(|| seconds(position));
    body(start_body(arguments))
}

fn replan(name: &str, input: &Value) -> Outcome {
    match name {
        "replan.failure" => {
            let route: Option<FailedRoute> = read(&input["route"])?;
            let failure = read(&input["failure"])?;
            new_plan(input, |playing| {
                after_failure(playing, failure, route.as_ref())
            })
        }
        "replan.tone_map" => new_plan(input, |playing| {
            after_tone_map_failure(playing, playing.start.clone())
        }),
        "replan.hdr_output" => new_plan(input, after_hdr_output_failure),
        "replan.seek" => new_plan(input, for_seek),
        "replan.tracks" => {
            let audio = read(&input["audio_index"])?;
            let subtitle = read(&input["subtitle_index"])?;
            new_plan(input, |playing| for_tracks(playing, audio, subtitle))
        }
        "replan.quality" => {
            let step = read(&input["change"])?;
            new_plan(input, |playing| for_quality(playing, &step))
        }
        "replan.with_client" => {
            let mut body: ReplanBody = read(&input["request"])?;
            if let Some(step) = read::<Option<QualityStep>>(&input["client"])? {
                keep_lowered(&mut body, &step);
            }
            answer(&body)
        }
        "replan.audio_report" => {
            let mut body: ReplanBody = read(&input["request"])?;
            only_report(&mut body);
            answer(&body)
        }
        _ => Err(format!("{name} is no probe")),
    }
}

/// Null when the server doesn't want it.
fn summary(input: &Value) -> Outcome {
    let identity = PlanIdentity {
        installation: read(&input["installation_id"])?,
        playback_attempt_id: read(&input["playback_attempt_id"])?,
        session: read(&input["session_id"])?,
        plan_attempt_id: read(&input["plan_attempt_id"])?,
        ..PlanIdentity::default()
    };
    let (plan, features): (PlaybackPlan, Vec<Option<String>>) =
        (read(&input["plan"])?, read(&input["server_features"])?);
    let identity = identity.with_plan(&plan, &features);
    if !identity.is_wanted {
        return answer(&());
    }
    let figures: Figures = read(&input["figures"])?;
    let body = plan_summary::body(&identity, &figures).map_err(|error| format!("{error:?}"))?;
    RawValue::from_string(body).map_err(|error| error.to_string())
}
