//! Files for tests: in the server's form, and read as a title reads its own.

use serde_json::{Value, json};

use crate::catalog::title::Title;
use crate::models::{FileVersion, PlaybackVariant};

pub(crate) fn files(versions: Value) -> Vec<FileVersion> {
    let title = title(&json!({ "versions": versions }));
    title.versions().to_vec()
}

pub(crate) fn file(version: Value) -> FileVersion {
    files(json!([version])).remove(0)
}

pub(crate) fn variants(variants: Value) -> Vec<PlaybackVariant> {
    let title = title(&json!({ "playback_variants": variants }));
    title.variants().to_vec()
}

fn title(answer: &Value) -> Title {
    Title::read(answer.to_string().as_bytes(), "https://server.example").unwrap()
}
