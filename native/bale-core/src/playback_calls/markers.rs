//! Where the file that plays has its intro, recap, credits and preview.

use serde::Deserialize;

use super::ask;
use crate::api::answer::Document;
use crate::api::{Api, ApiError, Rules, encoded};
use crate::skip_markers::{MarkerKind, MarkerRange, MarkerTimeline};

const KINDS: [(&str, MarkerKind); 4] = [
    ("intro", MarkerKind::Intro),
    ("credits", MarkerKind::Credits),
    ("recap", MarkerKind::Recap),
    ("preview", MarkerKind::Preview),
];

#[derive(Deserialize)]
pub struct FileArguments {
    /// The file's id.
    pub file: String,
}

/// None when the server's answer is empty.
pub fn of_file(api: Api, arguments: &FileArguments) -> Result<Option<MarkerTimeline>, ApiError> {
    let problems = [400, 401, 403, 404, 406, 422, 429, 500, 503];
    let path = format!("/api/v2/markers/files/{}", encoded(&arguments.file));
    let answer: Option<Document> = ask(api, &Rules::USUAL, "GET", &path, b"", &problems)?;
    Ok(answer.as_ref().map(timeline))
}

/// Every occurrence the server lists. Its fields for one of each kind count only when it leaves the list out.
fn timeline(markers: &Document) -> MarkerTimeline {
    let first = |kind| markers.object(kind).as_ref().and_then(range);
    let segments: Option<Vec<Document>> = markers.get("marker_segments");
    let segments = segments.map(|segments| {
        let read = |segment: &Document| {
            let range = range(segment)?;
            Some((kind(segment)?, range.start, range.end))
        };
        segments.iter().filter_map(read).collect::<Vec<_>>()
    });
    MarkerTimeline::resolve(
        segments.as_deref(),
        first("intro"),
        first("credits"),
        first("recap"),
        first("preview"),
    )
}

fn kind(segment: &Document) -> Option<MarkerKind> {
    let name = segment.one_of("kind", &KINDS.map(|(name, _)| name))?;
    let mut kinds = KINDS.into_iter();
    kinds
        .find(|(known, _)| *known == name)
        .map(|(_, kind)| kind)
}

fn range(marker: &Document) -> Option<MarkerRange> {
    let (start, end) = (marker.get("start_seconds")?, marker.get("end_seconds")?);
    Some(MarkerRange::new(start, end))
}
