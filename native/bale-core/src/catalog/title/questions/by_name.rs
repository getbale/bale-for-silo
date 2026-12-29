//! A title's answers by name (`catalog::by_name`).

use serde::{Deserialize, Serialize};

use super::{StartFile, StartRefusal};
use crate::catalog::answer;
use crate::catalog::title::Title;
use crate::formatting::DisplayMatch;
use crate::models::DeviceCapabilities;
use crate::title_choice::Viewer;

impl Title {
    /// Answers the question `name`; `None` for one that a title doesn't know.
    pub fn answer(&self, name: &str, input: &[u8]) -> Option<Result<Vec<u8>, String>> {
        Some(match name {
            "detail" => answer(name, input, |(): ()| self),
            // Whether it has this one.
            "file" => answer(name, input, |id: String| self.version(Some(&id)).is_some()),
            "launch" => answer(name, input, |a: LaunchArgs| self.launch(a.viewer, a.file)),
            "start" => answer(name, input, |a: StartArgs| {
                let picked = (a.file.as_deref(), a.edition.as_deref());
                StartAnswer::of(self.start_file(picked, a.display_match.as_ref(), &a.device))
            }),
            "files" => answer(name, input, |(): ()| self.listing()),
            // Whether a console's decode claims admit one of its files.
            "decodes" => answer(name, input, |a: DecodesArgs| {
                let file = self.version(a.file.as_deref());
                file.is_some_and(|file| crate::formatting::decodes(file, &a.claims))
            }),
            _ => return None,
        })
    }
}

#[derive(Deserialize)]
struct LaunchArgs {
    viewer: Viewer,
    file: Option<String>,
}

/// The page's picks of a file and an edition, for a start on this console.
#[derive(Deserialize)]
struct StartArgs {
    file: Option<String>,
    edition: Option<String>,
    #[serde(rename = "match")]
    display_match: Option<DisplayMatch>,
    device: DeviceCapabilities,
}

/// A start's file as JSON.
#[derive(Serialize)]
struct StartAnswer<'a> {
    file_id: Option<&'a str>,
    manages_dynamic_range: bool,
    refused: Option<StartRefusal>,
}

impl<'a> StartAnswer<'a> {
    fn of(file: Result<StartFile<'a>, StartRefusal>) -> Self {
        let (file, refused) = match file {
            Ok(file) => (Some(file), None),
            Err(refused) => (None, Some(refused)),
        };
        Self {
            file_id: file.and_then(|file| file.file_id),
            manages_dynamic_range: file.is_some_and(|file| file.manages_dynamic_range),
            refused,
        }
    }
}

#[derive(Deserialize)]
struct DecodesArgs {
    file: Option<String>,
    claims: Vec<crate::models::DecodeClaim>,
}
