//! A title's files, as everything that chooses or plays one of them reads them.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde_json::value::RawValue;

use crate::catalog::wire::{self, files::ItemFiles};
use crate::models::{FileVersion, PlaybackVariant};

/// Read when something first asks for them: Home loads many titles it only shows. Until then they are the server's text,
/// which goes once it is read. Never log them, they name the server's paths.
#[derive(Debug)]
pub(super) struct Files(LazyLock<Lists, Box<dyn FnOnce() -> Lists + Send>>);

#[derive(Debug)]
struct Lists {
    versions: Vec<FileVersion>,
    variants: Vec<PlaybackVariant>,
}

impl Files {
    /// Those in the server's answer.
    pub fn of(answer: &[u8]) -> Self {
        let fields: HashMap<String, &RawValue> = serde_json::from_slice(answer).unwrap_or_default();
        let list = |name| fields.get(name).map_or("null", |list| list.get());
        let (versions, variants) = (list("versions"), list("playback_variants"));
        let json = format!(r#"{{"versions":{versions},"playback_variants":{variants}}}"#);
        let json = json.into_boxed_str();
        Self(LazyLock::new(Box::new(move || Lists::read(&json))))
    }

    /// In the server's order.
    pub fn versions(&self) -> &[FileVersion] {
        &self.0.versions
    }

    /// The server's own groups of them: editions and the parts of each.
    pub fn variants(&self) -> &[PlaybackVariant] {
        &self.0.variants
    }
}

impl Lists {
    fn read(json: &str) -> Self {
        // Its two values were cut out of an answer that could be read.
        let read: ItemFiles = wire::read(json.as_bytes()).unwrap_or_default();
        Self {
            versions: read.versions.map(Vec::from).unwrap_or_default(),
            variants: read.playback_variants.map(Vec::from).unwrap_or_default(),
        }
    }
}
