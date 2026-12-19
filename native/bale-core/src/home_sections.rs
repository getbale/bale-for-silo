//! Customize Home's rules (`src/Bale.Core/Settings/HomeSections/`): the edits on the profile's row list, the override
//! set that saves it, and the recipe configs' canonical JSON. C# keeps the records, the editor's state and the new ids.

pub mod config;
pub mod editor;
pub mod overrides;

use serde::{Deserialize, Serialize};

use crate::dotnet::{lower, upper_char};
use config::InvalidConfig;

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

pub fn canonical_configs(configs: &[Option<String>]) -> Vec<ConfigText> {
    configs
        .iter()
        .map(|json| config::canonical(json.as_deref()).into())
        .collect()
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

/// One past the highest position on the page (web `nextAppendPosition`); admin positions can be sparse.
pub fn next_append_position(positions: impl Iterator<Item = i64>) -> i64 {
    positions.max().unwrap_or(-1).wrapping_add(1)
}

/// APIv2ProfileSectionSetting.displayTitle: the title, else the default title, else the type in words.
fn display_title(title: &str, default_title: &str, section_type: &str) -> String {
    [title, default_title]
        .into_iter()
        .map(str::trim)
        .find(|title| !title.is_empty())
        .map_or_else(|| type_in_words(section_type), str::to_owned)
}

/// "because_you_watched" as "Because You Watched".
fn type_in_words(section_type: &str) -> String {
    let words: Vec<String> = section_type
        .split('_')
        .filter_map(|word| {
            let mut rest = word.chars();
            let first = rest.next()?;
            // C# cased the first UTF-16 unit: half of a surrogate pair has no case, so such a character stays.
            let first = if first.len_utf16() == 1 {
                upper_char(first)
            } else {
                first
            };
            Some(format!("{first}{}", lower(rest.as_str())))
        })
        .collect();
    words.join(" ")
}

fn is_collection_type(section_type: &str) -> bool {
    matches!(
        lower(section_type).as_str(),
        "collection" | "user_collection" | "library_collection"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_fall_back_to_the_default_and_then_the_type() {
        assert_eq!(display_title(" A ", "B", "c"), "A");
        assert_eq!(display_title("\u{a0}", " B", "c"), "B");
        assert_eq!(
            display_title("", "", "__because_YOU__watched_"),
            "Because You Watched"
        );
        assert_eq!(display_title("", "", "\u{10428}X_ıa_ᾳ"), "\u{10428}x ıa ᾼ");
        assert_eq!(display_title("", "", "_"), "");
    }

    #[test]
    fn append_position_wraps_like_unchecked_csharp() {
        assert_eq!(next_append_position([].into_iter()), 0);
        assert_eq!(next_append_position([0, 20, 10].into_iter()), 21);
        assert_eq!(next_append_position([i64::MAX].into_iter()), i64::MIN);
    }
}
