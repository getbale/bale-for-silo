//! A title's files, as everything that chooses or plays one of them reads them.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde_json::value::RawValue;

use crate::catalog::wire::{self, files::ItemFiles};
use crate::models::{FileVersion, PlaybackVariant};

/// Read when something first asks for them: Home loads many titles it only shows. Never log them, they name the
/// server's paths.
#[derive(Debug)]
pub(super) struct Files {
    /// The lists in the server's own words.
    json: Box<str>,
    read: OnceLock<Lists>,
}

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
        Self {
            json: format!(r#"{{"versions":{versions},"playback_variants":{variants}}}"#).into(),
            read: OnceLock::new(),
        }
    }

    /// In the server's order.
    pub fn versions(&self) -> &[FileVersion] {
        &self.lists().versions
    }

    /// The server's own groups of them: editions and the parts of each.
    pub fn variants(&self) -> &[PlaybackVariant] {
        &self.lists().variants
    }

    /// An object that C# reads with the generated client's types.
    pub fn json(&self) -> &str {
        &self.json
    }

    fn lists(&self) -> &Lists {
        self.read.get_or_init(|| {
            // Its two values were cut out of an answer that could be read.
            let read: ItemFiles = wire::read(self.json.as_bytes()).unwrap_or_default();
            Lists {
                versions: read.versions.map(Vec::from).unwrap_or_default(),
                variants: read.playback_variants.map(Vec::from).unwrap_or_default(),
            }
        })
    }
}
