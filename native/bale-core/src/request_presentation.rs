//! How a request stands, in words: one policy for cards, rows and Request Detail, and the reason and quality texts.

use serde::{Deserialize, Serialize};

use crate::catalog::wire::requests::RequestState;
use crate::dotnet::{char_to_upper_invariant, is_blank, trim_lower};

/// The separator between the parts of a status or details line.
const DOT: &str = " · ";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Display {
    Pending,
    OnTheWay,
    InLibrary,
    Declined,
    Failed,
    Unavailable,
}

impl Display {
    pub fn ended(self) -> bool {
        matches!(self, Display::Declined | Display::Failed)
    }

    pub fn in_motion(self) -> bool {
        matches!(self, Display::Pending | Display::OnTheWay)
    }
}

/// The parts that aren't empty, joined by the details dot.
pub fn join_dots<'a>(parts: impl IntoIterator<Item = &'a str>) -> String {
    let parts = parts.into_iter().filter(|part| !part.is_empty());
    parts.collect::<Vec<_>>().join(DOT)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    pub display: Display,
    pub label: String,
    /// The server's word for why it ended so.
    pub reason: Option<String>,
}

impl Progress {
    /// The status as Request Detail words it, an ended request with its reason.
    pub fn detail_title(&self) -> String {
        match (self.display, reason_copy(self.reason.as_deref())) {
            (Display::Pending, _) => "Requested · Pending".to_owned(),
            (Display::Declined | Display::Failed, Some(reason)) => {
                format!("{}{DOT}{reason}", self.label)
            }
            _ => self.label.clone(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Target {
    pub quality: Option<String>,
    pub status: Option<String>,
}

/// The fields of the server's `MediaRequest` these rules read.
#[derive(Debug, Clone, Default)]
pub struct Record {
    pub id: Option<String>,
    pub state: Option<String>,
    pub status: Option<String>,
    pub outcome: Option<String>,
    pub outcome_reason: Option<String>,
    pub last_error: Option<String>,
    pub targets: Option<Vec<Target>>,
}

/// The fields of the server's `RequestMediaState` these rules read.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct MediaState {
    pub state: Option<String>,
    pub status: Option<String>,
    pub reason: Option<String>,
    pub requestable: Option<bool>,
    pub requested_by_viewer: Option<bool>,
    pub request_id: Option<String>,
    pub following: Option<bool>,
}

impl From<&RequestState> for MediaState {
    fn from(state: &RequestState) -> Self {
        Self {
            state: state.state.clone(),
            status: state.status.clone(),
            reason: state.reason.clone(),
            requestable: state.requestable,
            requested_by_viewer: state.requested_by_viewer,
            request_id: state.request_id.clone(),
            following: state.following,
        }
    }
}

/// TvRequestPresentation.kt: TV deliberately omits ebooks, but retains audiobook aliases.
pub fn supports(media_type: Option<&str>) -> bool {
    matches!(
        trim_lower(media_type).as_deref(),
        Some("movie" | "series" | "audiobook" | "audiobooks")
    )
}

pub fn can_request(media_type: Option<&str>) -> bool {
    matches!(media_type, Some("movie" | "series"))
}

pub fn media_type_label(media_type: &str) -> &'static str {
    match media_type {
        "movie" => "Movie",
        "series" => "Series",
        _ => "Title",
    }
}

/// MediaRequest.isRemovableFailure, the server's rule for removeFailedRequest: it failed and delivered nothing.
pub fn is_removable_failure(record: &Record) -> bool {
    record.outcome.as_deref() == Some("failed")
        && !record
            .targets
            .iter()
            .flatten()
            .any(|target| target.status.as_deref() == Some("completed"))
}

/// The words for a server reason: known tokens have their own, an unknown token has none, other text is shown with a
/// capital.
pub fn reason_copy(reason: Option<&str>) -> Option<String> {
    let value = reason?.trim();
    let words = match value {
        "" => return None,
        "already_requested" => "Already requested",
        "already_available" => "Already in your library",
        "quota_exceeded" | "limit_reached" => "Request limit reached",
        "requests_disabled" => "Requests are turned off",
        "blocked" | "requesting_blocked" => "You can't request media right now",
        "validation_failed" => "That request couldn't be submitted",
        "invalid_state" => "This request can no longer be changed",
        "not_found" => "This title is no longer available",
        "request_unconfirmed" => "Not confirmed yet",
        _ if value
            .bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_')) =>
        {
            return None;
        }
        _ => return Some(with_capital(value)),
    };
    Some(words.to_owned())
}

/// The capital doesn't follow the console's language: nothing says which one the text is in.
fn with_capital(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().map(char_to_upper_invariant);
    first.into_iter().chain(letters).collect()
}

pub fn progress(
    state: Option<&str>,
    status: Option<&str>,
    outcome: Option<&str>,
    reason: Option<&str>,
) -> Progress {
    let display = match state {
        Some("pending") => Display::Pending,
        Some("approved" | "processing" | "partially_available") => Display::OnTheWay,
        Some("available") => Display::InLibrary,
        Some("declined") => Display::Declined,
        Some("failed") => Display::Failed,
        Some("cancelled") => Display::Unavailable,
        _ => match outcome {
            Some("declined") => Display::Declined,
            Some("failed") => Display::Failed,
            Some("cancelled") => Display::Unavailable,
            _ => match status {
                Some("pending") => Display::Pending,
                Some("completed") => Display::InLibrary,
                Some("failed") => Display::Failed,
                _ => Display::OnTheWay,
            },
        },
    };
    let new = |label: &str| Progress {
        display,
        label: label.to_owned(),
        reason: None,
    };
    let with_reason = |label: &str| Progress {
        reason: reason.map(str::to_owned),
        ..new(label)
    };
    match display {
        Display::Pending => new("Waiting for approval"),
        Display::InLibrary => new("In your library"),
        Display::Declined => with_reason("Declined"),
        Display::Failed => with_reason("Request failed"),
        Display::Unavailable => {
            with_reason(reason_copy(reason).as_deref().unwrap_or("Unavailable"))
        }
        Display::OnTheWay => new(match (state, status) {
            (Some("partially_available"), _) => "Partly in your library",
            (_, Some("completed")) => "Adding to your library",
            (_, Some("downloading")) => "Downloading",
            (_, Some("approved" | "queued")) => "Queued for download",
            _ => "On the way",
        }),
    }
}

/// A request record's progress. A decision shows why it was made; anything else its last error first.
pub fn record_progress(record: &Record) -> Progress {
    let decided = |value: Option<&str>| matches!(value, Some("declined" | "cancelled"));
    let decision = decided(record.state.as_deref())
        || record.state.is_none() && decided(record.outcome.as_deref());
    let reason = if decision || is_blank(record.last_error.as_deref()) {
        &record.outcome_reason
    } else {
        &record.last_error
    };
    progress(
        record.state.as_deref(),
        record.status.as_deref(),
        record.outcome.as_deref(),
        reason.as_deref(),
    )
}

/// A title's progress; `None`: it can be requested and has none.
pub fn title_progress(
    availability: Option<&str>,
    request: Option<&MediaState>,
) -> Option<Progress> {
    let state = request.and_then(|request| request.state.as_deref());
    let status = request.and_then(|request| request.status.as_deref());
    let known = matches!(
        state,
        Some(
            "pending"
                | "approved"
                | "processing"
                | "partially_available"
                | "available"
                | "declined"
                | "failed"
                | "cancelled"
        )
    );
    // An active request for missing seasons outranks an already-present series in the library.
    if known {
        return Some(progress(state, status, Some("active"), None));
    }
    if availability == Some("available") {
        return Some(progress(Some("available"), None, None, None));
    }
    if !is_blank(status) {
        return Some(progress(None, status, Some("active"), None));
    }
    if request.and_then(|request| request.requestable) == Some(true) {
        return None;
    }
    let reason = request.and_then(|request| request.reason.as_deref());
    Some(progress(Some("cancelled"), None, None, reason))
}

/// "1080p downloading · 4K queued" for several targets, else the qualities alone.
pub fn quality_summary(targets: &[Target]) -> Option<String> {
    let named = || {
        targets.iter().filter_map(|target| {
            let quality = target.quality.as_deref();
            quality
                .filter(|_| !is_blank(quality))
                .map(|quality| (quality, target.status.as_deref()))
        })
    };
    if targets.len() > 1 {
        let parts: Vec<String> = named()
            .filter_map(|(quality, status)| {
                let word = match status? {
                    "completed" => "done",
                    "downloading" => "downloading",
                    "approved" | "queued" => "queued",
                    "pending" => "pending",
                    "failed" => "failed",
                    _ => return None,
                };
                Some(format!("{quality} {word}"))
            })
            .collect();
        if !parts.is_empty() {
            return Some(parts.join(DOT));
        }
    }
    let qualities: Vec<&str> = named().map(|(quality, _)| quality).collect();
    (!qualities.is_empty()).then(|| qualities.join(DOT))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_viewers_state_counts_before_the_old_status_and_outcome() {
        for (state, status, outcome, display, words) in [
            (
                Some("pending"),
                "completed",
                "failed",
                Display::Pending,
                "Waiting for approval",
            ),
            (
                Some("approved"),
                "queued",
                "active",
                Display::OnTheWay,
                "Queued for download",
            ),
            (
                Some("processing"),
                "completed",
                "active",
                Display::OnTheWay,
                "Adding to your library",
            ),
            (
                Some("processing"),
                "pending",
                "active",
                Display::OnTheWay,
                "On the way",
            ),
            (
                Some("partially_available"),
                "downloading",
                "active",
                Display::OnTheWay,
                "Partly in your library",
            ),
            (
                Some("available"),
                "downloading",
                "active",
                Display::InLibrary,
                "In your library",
            ),
            (
                Some("declined"),
                "pending",
                "active",
                Display::Declined,
                "Declined",
            ),
            (
                Some("failed"),
                "pending",
                "active",
                Display::Failed,
                "Request failed",
            ),
            (
                Some("cancelled"),
                "pending",
                "active",
                Display::Unavailable,
                "Unavailable",
            ),
            (None, "pending", "declined", Display::Declined, "Declined"),
            (None, "pending", "failed", Display::Failed, "Request failed"),
            (
                None,
                "pending",
                "cancelled",
                Display::Unavailable,
                "Unavailable",
            ),
            (
                None,
                "completed",
                "active",
                Display::InLibrary,
                "In your library",
            ),
            (None, "failed", "active", Display::Failed, "Request failed"),
            (
                None,
                "approved",
                "active",
                Display::OnTheWay,
                "Queued for download",
            ),
            (
                Some("future_state"),
                "downloading",
                "active",
                Display::OnTheWay,
                "Downloading",
            ),
            (
                None,
                "future_status",
                "active",
                Display::OnTheWay,
                "On the way",
            ),
        ] {
            let stands = progress(state, Some(status), Some(outcome), None);
            assert_eq!(
                (stands.display, stands.label.as_str()),
                (display, words),
                "{state:?} {status} {outcome}"
            );
        }
    }

    #[test]
    fn a_reason_for_programs_is_put_in_words_or_left_out() {
        for (reason, words) in [
            ("quota_exceeded", Some("Request limit reached")),
            ("blocked", Some("You can't request media right now")),
            ("future_code", None),
            (
                "one or more targets failed",
                Some("One or more targets failed"),
            ),
            ("  ", None),
        ] {
            assert_eq!(reason_copy(Some(reason)).as_deref(), words, "{reason}");
        }
    }

    #[test]
    fn several_qualities_say_how_each_stands() {
        let target = |quality: &str, status: &str| Target {
            quality: Some(quality.to_owned()),
            status: Some(status.to_owned()),
        };
        let mut targets = vec![target("1080p", "downloading"), target("4K", "queued")];
        let summary = quality_summary(&targets);
        assert_eq!(summary.as_deref(), Some("1080p downloading · 4K queued"));
        targets.truncate(1);
        assert_eq!(quality_summary(&targets).as_deref(), Some("1080p"));
        assert_eq!(quality_summary(&[]), None);
    }

    #[test]
    fn a_decision_keeps_its_own_reason_and_a_failure_its_last_error() {
        let record = |state: Option<&str>, outcome: &str| Record {
            state: state.map(str::to_owned),
            outcome: Some(outcome.to_owned()),
            outcome_reason: Some("why".to_owned()),
            last_error: Some("error".to_owned()),
            ..Record::default()
        };
        let reason = |state, outcome| record_progress(&record(state, outcome)).reason;
        assert_eq!(reason(Some("declined"), "active").as_deref(), Some("why"));
        assert_eq!(reason(None, "cancelled").as_deref(), Some("why"));
        // An unknown state is not a missing one: the outcome decides the display, not the reason.
        assert_eq!(reason(Some("new"), "declined").as_deref(), Some("error"));
        assert_eq!(reason(Some("failed"), "failed").as_deref(), Some("error"));
    }

    #[test]
    fn a_servers_own_reason_is_shown_with_a_capital() {
        let failed = |reason: &str| {
            let failed = progress(Some("failed"), None, None, Some(reason));
            failed.detail_title()
        };
        assert_eq!(failed(" disk full "), "Request failed · Disk full");
        assert_eq!(failed("élan (ı)"), "Request failed · Élan (ı)");
        assert_eq!(failed("😀 again"), "Request failed · 😀 again");
        assert_eq!(
            failed("not_found"),
            "Request failed · This title is no longer available"
        );
        // A word for programs.
        assert_eq!(failed("new_token_2"), "Request failed");
        assert_eq!(failed("New_token"), "Request failed · New_token");
        assert_eq!(failed(" "), "Request failed");
    }

    #[test]
    fn an_empty_part_has_no_dot() {
        assert_eq!(join_dots(["", "a", "", "b", ""]), "a · b");
        assert_eq!(join_dots([""]), "");
    }
}
