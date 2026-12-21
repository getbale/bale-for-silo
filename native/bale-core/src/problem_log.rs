//! `PlaybackProblemLog`: a playback failure's log text from v2 Problem metadata, never free-text details
//! (slice 27 of `docs/rust-port.md`).

use serde::Deserialize;

const TYPE_PREFIX: &str = "https://siloserver.org/docs/api/v2/problems/";
/// Stands for anything the tables below don't have.
const UNKNOWN: &str = "?";
const MAX_ERRORS: usize = 8;

/// apiv2/problem.go fixes these type identifiers and titles. Only recognised pairs are printed: even a nominally safe
/// title or location could contain a credential in a malformed response.
const TITLES: [(&str, &str); 20] = [
    ("malformed_request", "Malformed request"),
    ("authentication_required", "Authentication required"),
    ("invalid_token", "Invalid token"),
    ("session_expired", "Session expired"),
    ("permission_denied", "Permission denied"),
    (
        "profile_verification_required",
        "Profile verification required",
    ),
    ("not_found", "Not found"),
    ("conflict", "Conflict"),
    ("idempotency_conflict", "Idempotency conflict"),
    ("validation_failed", "Validation failed"),
    ("rate_limited", "Rate limited"),
    ("internal_error", "Internal error"),
    ("dependency_unavailable", "Dependency unavailable"),
    ("capability_disabled", "Capability disabled"),
    ("capability_not_configured", "Capability not configured"),
    ("capability_unsupported", "Capability unsupported"),
    (
        "playback_installation_changed",
        "Playback installation changed",
    ),
    ("playback_session_ended", "Playback session ended"),
    (
        "playback_session_paused_timeout",
        "Playback session paused too long",
    ),
    ("playback_progress_conflict", "Playback progress conflict"),
];

/// The owning request field is logged, not dynamic dictionary keys, rejected values, or error prose.
const BODY_FIELDS: [&str; 37] = [
    "installation_id",
    "protocol_version",
    "client_features",
    "operation",
    "file_id",
    "profile_id",
    "playback_attempt_id",
    "replan_request_id",
    "failed_plan_id",
    "plan_attempt_id",
    "plan_attempt_key",
    "attempted_plan_keys",
    "local_mutations",
    "attempt_count",
    "quality_preference",
    "position_seconds",
    "metered",
    "bandwidth_estimate_kbps",
    "bandwidth_estimate_source",
    "bandwidth_cap_kbps",
    "learned_limit",
    "selected_tracks",
    "failure",
    "client_capabilities",
    "client_playback_context",
    "start_position",
    "audio_track_id",
    "audio_track_index",
    "subtitle_track_id",
    "subtitle_track_index",
    "subtitle_fidelity_preference",
    "progress_persistence",
    "allow_alternate_versions",
    "position",
    "sequence",
    "is_paused",
    "stop_id",
];

const ERROR_CODES: [&str; 8] = [
    "required",
    "out_of_range",
    "invalid_type",
    "invalid_enum",
    "unknown_field",
    "unknown_parameter",
    "invalid",
    "malformed_json",
];

#[derive(Deserialize)]
pub struct ProblemFacts {
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub title: Option<String>,
    pub response_status_code: i64,
    pub status: Option<i64>,
    pub errors: Vec<ProblemErrorFacts>,
}

#[derive(Deserialize)]
pub struct ProblemErrorFacts {
    pub location: Option<String>,
    pub code: Option<String>,
}

pub fn describe(problem: &ProblemFacts) -> String {
    let recognised = problem
        .kind
        .as_deref()
        .and_then(|kind| kind.strip_prefix(TYPE_PREFIX))
        .and_then(|code| TITLES.iter().find(|(known, _)| *known == code));
    let (code, title) = match recognised {
        Some(&(code, title)) if problem.title.as_deref() == Some(title) => (code, title),
        Some(&(code, _)) => (code, UNKNOWN),
        None => (UNKNOWN, UNKNOWN),
    };
    let is_http_status = |status: &i64| (100..=599).contains(status);
    let status = Some(problem.response_status_code)
        .filter(is_http_status)
        .or(problem.status.filter(is_http_status))
        .unwrap_or(0);
    let mut fields: Vec<String> = Vec::new();
    for error in problem.errors.iter().take(MAX_ERRORS) {
        let field = field(error.location.as_deref()) + ":" + error_code(error.code.as_deref());
        if !fields.contains(&field) {
            fields.push(field);
        }
    }
    // The type's final segment IS the v2 problem code. Its URI and instance are never printed.
    format!(
        "http={status} problem={code} title=\"{title}\" fields=[{}]",
        fields.join(",")
    )
}

fn field(location: Option<&str>) -> String {
    if location == Some("body") {
        return "body".to_owned();
    }
    location
        .and_then(|location| location.strip_prefix("body."))
        .and_then(|path| path.split(['.', '[']).next())
        .filter(|field| BODY_FIELDS.contains(field))
        .map_or_else(|| UNKNOWN.to_owned(), |field| format!("body.{field}"))
}

fn error_code(code: Option<&str>) -> &'static str {
    ERROR_CODES
        .into_iter()
        .find(|known| code == Some(*known))
        .unwrap_or(UNKNOWN)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_first_eight_errors_count_and_repeats_collapse() {
        let error = |location: &str| ProblemErrorFacts {
            location: Some(location.to_owned()),
            code: Some("invalid".to_owned()),
        };
        let mut errors: Vec<_> = (0..7).map(|_| error("body")).collect();
        errors.extend([error("body.stop_id[0].x"), error("body.sequence")]);
        let problem = ProblemFacts {
            kind: Some(format!("{TYPE_PREFIX}conflict")),
            title: Some("conflict".to_owned()),
            response_status_code: 600,
            status: Some(409),
            errors,
        };
        assert_eq!(
            describe(&problem),
            "http=409 problem=conflict title=\"?\" fields=[body:invalid,body.stop_id:invalid]"
        );
    }
}
