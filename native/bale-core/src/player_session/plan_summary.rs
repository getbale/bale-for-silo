//! How a plan went, for the server's administrator, once it doesn't play anymore (silo-server's
//! docs/design/2026-10-17-buffering-quality.md, "Telemetry"). It never holds up the player, and nothing sends it again: the
//! server files the throughput under the connection that brings it.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::connection::Connection;
use super::contract::PROTOCOL_VERSION;
use super::error::SessionError;
use crate::api::{ApiError, Stop};
use crate::buffering::{Action, Mode};
use crate::dotnet::is_blank;
use crate::home_layout::new_id;
use crate::login_source::Renewal;
use crate::playback_calls::connection::{ReportArguments, report_route};
use crate::playback_plan::PlaybackPlan;

/// The server takes these summaries.
const FEATURE: &str = "playback_plan_summary_v1";
/// The most characters the contract allows for an id.
const ID_LENGTH: usize = 128;
/// The fewest that it asks of an attempt's.
const ATTEMPT_ID_LENGTH: usize = 8;
const MOST_QUIRKS: usize = 16;
/// The range the server takes a speed in.
const KBPS: std::ops::RangeInclusive<i32> = 100..=1_000_000;

/// The plan as the server knows it, kept when the player took it: by the time it ends the play has another.
#[derive(Clone, Debug, Default)]
pub struct PlanIdentity {
    pub installation: String,
    pub playback_attempt_id: String,
    pub session: String,
    pub plan_id: Option<String>,
    pub plan_attempt_id: String,
    pub plan_attempt_key: Option<String>,
    pub quirks: Vec<String>,
    pub quirk_revision: Option<String>,
    pub is_wanted: bool,
}

impl PlanIdentity {
    pub fn with_plan(mut self, plan: &PlaybackPlan, server_features: &[Option<String>]) -> Self {
        let quirks = plan.applied_quirks.as_deref().unwrap_or_default();
        let ids = quirks.iter().filter_map(|quirk| quirk.id.clone());
        let mut revisions = quirks
            .iter()
            .filter_map(|quirk| quirk.registry_revision.clone());
        let mut offered = server_features.iter().flatten();
        self.plan_id = plan.plan_id.clone();
        self.plan_attempt_key = plan.plan_attempt_key.clone();
        self.quirks = ids.filter(|id| !id.is_empty()).take(MOST_QUIRKS).collect();
        self.quirk_revision = revisions.find(|revision| !revision.is_empty());
        self.is_wanted = offered.any(|feature| feature == FEATURE)
            && (ATTEMPT_ID_LENGTH..=ID_LENGTH).contains(&self.playback_attempt_id.chars().count())
            && !is_blank(Some(&self.installation));
        self
    }
}

/// What the controller measured (`BufferingPlanSummary`).
#[derive(Clone, Debug, Deserialize)]
pub struct Figures {
    pub played_ms: i64,
    pub stall_count: i64,
    pub stall_total_ms: i64,
    pub stall_longest_ms: i64,
    pub mode: Mode,
    pub action: Action,
    pub delivered_kbps: Option<i32>,
    pub bandwidth_estimate_kbps: Option<i32>,
    pub throughput_kbps: Option<i32>,
}

impl Figures {
    /// All are texts. What isn't known is left out, not sent as zero.
    fn diagnostics(&self) -> BTreeMap<&'static str, Value> {
        let count = |count: i64| Value::String(count.max(0).to_string());
        let mut texts = BTreeMap::from([
            ("played_ms", count(self.played_ms)),
            ("stall_count", count(self.stall_count)),
            ("stall_total_ms", count(self.stall_total_ms)),
            ("stall_longest_ms", count(self.stall_longest_ms)),
            ("buffering_mode", json!(self.mode)),
            ("buffering_action", json!(self.action)),
        ]);
        let above_zero = |kbps: &i32| *kbps > 0;
        let estimate = self.bandwidth_estimate_kbps.filter(above_zero);
        let throughput = self.throughput_kbps.filter(|kbps| KBPS.contains(kbps));
        let known = [
            ("delivered_kbps", self.delivered_kbps.filter(above_zero)),
            ("bandwidth_estimate_kbps", estimate),
            ("throughput_kbps", throughput),
        ];
        for (field, kbps) in known {
            if let Some(kbps) = kbps {
                texts.insert(field, count(i64::from(kbps)));
            }
        }
        texts
    }
}

#[derive(Serialize)]
struct Event<'a> {
    installation_id: &'a str,
    event_id: String,
    protocol_version: i32,
    playback_attempt_id: &'a str,
    event: &'static str,
    diagnostics: BTreeMap<&'static str, Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    session_id: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    plan_id: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    plan_attempt_id: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    plan_attempt_key: Option<&'a str>,
    #[serde(skip_serializing_if = "<[String]>::is_empty")]
    applied_quirk_ids: &'a [String],
    #[serde(skip_serializing_if = "Option::is_none")]
    quirk_registry_revision: Option<&'a str>,
}

/// An id that is too long is left out: the server would refuse the whole summary.
fn bounded(id: Option<&str>) -> Option<&str> {
    id.filter(|id| (1..=ID_LENGTH).contains(&id.chars().count()))
}

pub fn body(plan: &PlanIdentity, figures: &Figures) -> Result<String, SessionError> {
    let event = Event {
        installation_id: &plan.installation,
        event_id: new_id(),
        protocol_version: PROTOCOL_VERSION,
        playback_attempt_id: &plan.playback_attempt_id,
        event: "plan_summary",
        diagnostics: figures.diagnostics(),
        session_id: bounded(Some(&plan.session)),
        plan_id: bounded(plan.plan_id.as_deref()),
        plan_attempt_id: bounded(Some(&plan.plan_attempt_id)),
        plan_attempt_key: bounded(plan.plan_attempt_key.as_deref()),
        applied_quirk_ids: &plan.quirks,
        quirk_registry_revision: bounded(plan.quirk_revision.as_deref()),
    };
    serde_json::to_string(&event).map_err(|_| SessionError::Broken("a summary is not JSON"))
}

/// Whether the server took it. Only a stop and a viewer who was signed out are failures.
pub fn send(
    server: &Connection,
    stop: &Stop,
    plan: &PlanIdentity,
    figures: &Figures,
) -> Result<bool, SessionError> {
    let arguments = ReportArguments::new(body(plan, figures)?);
    let sent = server.ask(stop, Renewal::Once, |api| {
        match report_route(api, &arguments) {
            Ok(()) => Ok(true),
            // A refused login is renewed first.
            Err(ApiError::Refused(refusal)) if !refusal.login_rejected => Ok(false),
            Err(error) => Err(error),
        }
    });
    match sent {
        Err(SessionError::Api(ApiError::Refused(refusal))) if refusal.login_rejected => Ok(false),
        Err(SessionError::Api(ApiError::NoAnswer(_))) => Ok(false),
        // Another viewer watches now.
        Err(SessionError::Api(ApiError::Stopped)) if !stop.is_stopped() => Ok(false),
        sent => sent,
    }
}
