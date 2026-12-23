//! Request presentation (`RequestPresentation.cs`): one status policy for cards, rows and Request Detail, and the reason
//! and quality texts. C# keeps the public records, artwork URLs, dates and every number formatted with the current
//! culture.

use serde::{Deserialize, Serialize};

use crate::dotnet::{is_blank, trim_lower};

/// The separator between the parts of a status or details line.
const DOT: &str = " · ";

/// `RequestDisplay`, as its C# number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "u8", try_from = "u8")]
#[repr(u8)]
pub enum Display {
    Pending = 0,
    OnTheWay = 1,
    InLibrary = 2,
    Declined = 3,
    Failed = 4,
    Unavailable = 5,
}

impl From<Display> for u8 {
    fn from(value: Display) -> u8 {
        value as u8
    }
}

impl TryFrom<u8> for Display {
    type Error = &'static str;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        Ok(match value {
            0 => Display::Pending,
            1 => Display::OnTheWay,
            2 => Display::InLibrary,
            3 => Display::Declined,
            4 => Display::Failed,
            5 => Display::Unavailable,
            _ => return Err("not a request display"),
        })
    }
}

impl Display {
    pub fn ended(self) -> bool {
        matches!(self, Display::Declined | Display::Failed)
    }

    pub fn in_motion(self) -> bool {
        matches!(self, Display::Pending | Display::OnTheWay)
    }
}

/// Text whose UTF-16 units at `capitals` C# still has to upper-case, with the current culture (a server's own reason
/// text starts with a capital).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Copy {
    pub text: String,
    pub capitals: Vec<usize>,
}

impl From<&str> for Copy {
    fn from(text: &str) -> Self {
        text.to_owned().into()
    }
}

impl From<String> for Copy {
    fn from(text: String) -> Self {
        Copy {
            text,
            capitals: Vec::new(),
        }
    }
}

/// The parts that aren't empty, joined by the details dot.
pub fn join_dots<'a>(parts: impl IntoIterator<Item = &'a Copy>) -> Copy {
    let mut line = Copy::default();
    for part in parts.into_iter().filter(|part| !part.text.is_empty()) {
        if !line.text.is_empty() {
            line.text.push_str(DOT);
        }
        let offset = line.text.encode_utf16().count();
        line.text.push_str(&part.text);
        line.capitals
            .extend(part.capitals.iter().map(|at| at + offset));
    }
    line
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Progress {
    pub display: Display,
    pub completed_steps: i32,
    pub current_step: Option<i32>,
    pub short_label: &'static str,
    pub long_label: Copy,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Target {
    pub quality: Option<String>,
    pub status: Option<String>,
}

/// The fields of the server's `MediaRequest` these rules read.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Record {
    pub id: Option<String>,
    pub media_type: Option<String>,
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

#[derive(Debug, Clone, Default, Deserialize)]
pub struct MediaResult {
    pub media_type: Option<String>,
    pub tmdb_id: Option<i64>,
    pub availability: Option<String>,
    pub request: Option<MediaState>,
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

/// The words for a server reason: known tokens have their own, an unknown token has none, other text is shown.
pub fn reason_copy(reason: Option<&str>) -> Option<Copy> {
    let value = reason?.trim();
    if value.is_empty() {
        return None;
    }
    Some(Copy::from(match value {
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
        _ => {
            return Some(Copy {
                text: value.to_owned(),
                capitals: vec![0],
            });
        }
    }))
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
    let new = |completed_steps, current_step, short_label, long_label: &str| Progress {
        display,
        completed_steps,
        current_step,
        short_label,
        long_label: long_label.into(),
        reason: None,
    };
    let with_reason = |progress| Progress {
        reason: reason.map(str::to_owned),
        ..progress
    };
    match display {
        Display::Pending => new(1, Some(1), "Pending", "Waiting for approval"),
        Display::InLibrary => new(4, None, "In library", "In your library"),
        Display::Declined => with_reason(new(1, Some(1), "Declined", "Declined")),
        Display::Failed => with_reason(new(2, Some(2), "Failed", "Request failed")),
        Display::Unavailable => with_reason(Progress {
            long_label: reason_copy(reason).unwrap_or_else(|| "Unavailable".into()),
            ..new(0, None, "Unavailable", "")
        }),
        Display::OnTheWay => match (state, status) {
            (Some("partially_available"), _) => {
                new(3, Some(3), "Partly in library", "Partly in your library")
            }
            (_, Some("completed")) => {
                new(3, Some(3), "Adding to library", "Adding to your library")
            }
            (_, Some("downloading")) => new(2, Some(2), "Downloading", "Downloading"),
            (_, Some("approved" | "queued")) => new(2, Some(2), "Queued", "Queued for download"),
            _ => new(2, Some(2), "On the way", "On the way"),
        },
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

/// `RequestProgress.DetailTitle`: the status as Request Detail words it, an ended request with its reason.
pub fn detail_title(display: Display, long_label: &Copy, reason: Option<&str>) -> Copy {
    match (display, reason_copy(reason)) {
        (Display::Pending, _) => "Requested · Pending".into(),
        (Display::Declined | Display::Failed, Some(reason)) => {
            // Not join_dots: the dot stays even when the label is empty.
            let mut title = Copy::from(format!("{}{DOT}", long_label.text));
            let offset = title.text.encode_utf16().count();
            title.text.push_str(&reason.text);
            title
                .capitals
                .extend(reason.capitals.iter().map(|at| at + offset));
            title
        }
        _ => long_label.clone(),
    }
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
    fn capitals_count_utf16_units_through_joins() {
        let title = detail_title(
            Display::Failed,
            &"Request failed".into(),
            Some(" disk full "),
        );
        assert_eq!(title.text, "Request failed · disk full");
        assert_eq!(title.capitals, [17]);
        let line = join_dots([&"😀".into(), &Copy::default(), &title]);
        assert_eq!(line.text, "😀 · Request failed · disk full");
        assert_eq!(line.capitals, [22]);
        assert_eq!(reason_copy(Some("new_token_2")), None);
        assert_eq!(reason_copy(Some("New_token")).unwrap().capitals, [0]);
    }
}
