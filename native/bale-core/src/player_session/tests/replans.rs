//! What the recorded bodies can't say of a new plan: its request's id, and the server's own rules for it.

use serde_json::{Value, json};

use super::samples;
use crate::player_session::contract::{Failure, ReplanBody};
use crate::player_session::features::{Limits, negotiate_replan};
use crate::player_session::replan_body::*;

/// What openapi.json says of a new plan's body, with the revision it comes from.
const RULES: &str =
    include_str!("../../../../../tests/Bale.Core.Tests/Fixtures/PlaybackReplanEnvelope.json");

fn ask(count: i32, make: impl FnOnce(&Playing) -> Result<ReplanBody, InvalidReplan>) -> ReplanBody {
    let (start, plan) = (samples::start(), samples::read_plan("plan-0123456789"));
    make(&Playing {
        start: &start,
        plan: &plan,
        plan_attempt_id: "mount-0123456789",
        attempted_keys: &["v3:previous-failed".to_owned()],
        count,
        position: 900.5,
    })
    .unwrap()
}

fn sent(body: ReplanBody) -> Value {
    let limits = Limits {
        mode: crate::buffering::Mode::Ask,
        ignored: false,
    };
    serde_json::to_value(negotiate_replan(body, "installation", &[], limits)).unwrap()
}

/// The fields that break a rule.
fn wrong_fields(body: &Value) -> Vec<String> {
    let rules: Value = serde_json::from_str(RULES).unwrap();
    let body = body.as_object().unwrap();
    let required = rules["required"].as_array().unwrap().iter();
    let mut wrong: Vec<String> = required
        .map(|name| name.as_str().unwrap())
        .filter(|name| !body.contains_key(*name))
        .map(str::to_owned)
        .collect();
    for (name, value) in body {
        let is_right = rules["properties"][name]
            .as_object()
            .is_some_and(|rules| rules.iter().all(|(rule, limit)| obeys(rule, limit, value)));
        if !is_right {
            wrong.push(name.clone());
        }
    }
    wrong
}

fn obeys(rule: &str, limit: &Value, value: &Value) -> bool {
    let length = || value.as_str().unwrap().len() as u64;
    match rule {
        "type" => match limit.as_str().unwrap() {
            "string" => value.is_string(),
            "array" => value.is_array(),
            "boolean" => value.is_boolean(),
            "number" => value.is_number(),
            "integer" => value.is_i64(),
            _ => true,
        },
        "minimum" => value.as_f64() >= limit.as_f64(),
        "maximum" => value.as_f64() <= limit.as_f64(),
        "minLength" => length() >= limit.as_u64().unwrap(),
        "maxLength" => length() <= limit.as_u64().unwrap(),
        "maxItems" => value.as_array().unwrap().len() as u64 <= limit.as_u64().unwrap(),
        "enum" => limit.as_array().unwrap().contains(value),
        _ => true,
    }
}

#[test]
fn every_new_plan_meets_the_servers_rules() {
    let failure = || Failure::new("player_failure", "MediaFailed");
    let quality = QualityStep {
        operation: "quality_change".to_owned(),
        quality_preference: "auto".to_owned(),
        bandwidth_estimate_kbps: Some(4000),
        bandwidth_estimate_source: Some("observed_rebuffer".to_owned()),
        learned_limit: None,
        observed_throughput_kbps: Some(5000),
    };
    for count in [1, 2] {
        for body in [
            ask(count, for_seek),
            ask(count, |playing| for_tracks(playing, Some(0), Some(-1))),
            ask(count, |playing| for_quality(playing, &quality)),
            ask(count, |playing| after_failure(playing, failure(), None)),
            ask(count, after_hdr_output_failure),
        ] {
            assert_eq!(wrong_fields(&sent(body)), Vec::<String>::new());
        }
    }
    // The first version sent a count of 0 once, which the server refuses.
    let mut body = ask(1, for_seek);
    body.attempt_count = 0;
    assert_eq!(wrong_fields(&sent(body)), ["attempt_count"]);
}

#[test]
fn a_seek_holds_nothing_against_the_plan_that_plays() {
    let body = sent(ask(2, for_seek));
    assert_eq!(body["operation"], "seek_reanchor");
    assert_eq!(body["attempt_count"], 2);
    assert_eq!(body["attempted_plan_keys"], json!(["v3:previous-failed"]));
    assert_eq!(body["plan_attempt_id"], "mount-0123456789");
    assert_eq!(body["position_seconds"], 900.5);
    assert_eq!(
        body["selected_tracks"],
        json!({ "audio": { "id": "picked-audio", "index": 1 } })
    );
    assert_eq!(body.get("failure"), None);
}

/// The server answers a request id it has seen with what it said then.
#[test]
fn every_new_plan_has_a_request_id_of_its_own() {
    let (first, second) = (ask(1, for_seek), ask(1, for_seek));
    assert_ne!(first.replan_request_id, second.replan_request_id);
    assert_eq!(first.replan_request_id.len(), 36);
}
