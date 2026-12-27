//! Customize Home's rules (`src/Bale.Core/Settings/HomeSections/`): the edits on the profile's row list, the override
//! set that saves it, and the recipe configs' canonical JSON. C# keeps the records, the editor's state and the new ids.

pub mod editor;
pub mod overrides;

use serde::{Deserialize, Serialize};

use crate::home_layout::config::{self, InvalidConfig};
use crate::home_layout::{display_title, is_collection_type};

pub use crate::home_layout::next_append_position;

const USER_COLLECTION_ID: &str = "user_collection_id";
const LIBRARY_COLLECTION_ID: &str = "library_collection_id";

/// A value read from a config, or the note that the config can't be read.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct ConfigText {
    text: Option<String>,
    invalid: bool,
}

impl From<Result<Option<String>, InvalidConfig>> for ConfigText {
    fn from(result: Result<Option<String>, InvalidConfig>) -> Self {
        Self {
            invalid: result.is_err(),
            text: result.unwrap_or_default(),
        }
    }
}

pub fn canonical_config(json: Option<&str>) -> ConfigText {
    config::canonical(json).into()
}

#[derive(Deserialize)]
pub struct ConfigStringArgs {
    json: Option<String>,
    key: String,
}

pub fn config_string(args: &ConfigStringArgs) -> ConfigText {
    config::string_member(args.json.as_deref(), &args.key).into()
}

#[derive(Deserialize)]
pub struct SingleConfigArgs {
    key: String,
    value: String,
}

pub fn single_config(args: &SingleConfigArgs) -> String {
    config::single(&args.key, &args.value)
}

#[derive(Deserialize)]
pub struct FactsArgs {
    section_type: String,
    title: String,
    default_title: String,
    config: Option<String>,
}

/// What the page reads of a row again and again; C# keeps it with the row.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct RowFacts {
    display_title: String,
    is_collection: bool,
    config: ConfigText,
    user_collection_id: ConfigText,
    library_collection_id: ConfigText,
}

pub fn row_facts(rows: &[FactsArgs]) -> Vec<RowFacts> {
    rows.iter()
        .map(|row| {
            let json = row.config.as_deref();
            RowFacts {
                display_title: display_title(&row.title, &row.default_title, &row.section_type),
                is_collection: is_collection_type(&row.section_type),
                config: config::canonical(json).into(),
                user_collection_id: config::string_member(json, USER_COLLECTION_ID).into(),
                library_collection_id: config::string_member(json, LIBRARY_COLLECTION_ID).into(),
            }
        })
        .collect()
}
