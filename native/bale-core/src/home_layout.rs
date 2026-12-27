//! A profile's own layout of Home (silo-apple ProfileHomeLayout.swift): its rows in the order of the server, and what the
//! profile changed of them. Home itself draws what `/api/v2/home/sections` says; nothing of this is kept on this Xbox.

pub mod config;
mod editor;
mod overrides;
mod previews;

use serde::Serialize;

use crate::dotnet::{char_to_upper_invariant, lower};

pub use crate::settings_calls::home_rows::{load, reset, save};
pub use crate::settings_calls::{
    CollectionChoice, OwnCollection, RecipeChoice, RowChoices, choices,
};
pub use editor::{Editor, new_id};
pub use previews::{HomePreviews, RowPreview};

/// How many titles a row gets when nothing else is said.
pub const ITEM_LIMIT: i64 = 20;

/// A row as the profile sees it (APIv2ProfileSectionSetting), hidden ones included.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(test, derive(serde::Deserialize))]
pub struct Row {
    /// The server's section, or the profile's own override for a row it added.
    pub id: String,
    pub section_type: String,
    pub title: String,
    pub default_title: String,
    pub featured: bool,
    pub item_limit: i64,
    pub hidden: bool,
    /// The profile added it.
    pub is_custom: bool,
    pub customized: bool,
    pub position: i64,
    /// Canonical JSON ([`config`]); None when the row has none.
    pub config: Option<String>,
}

/// One saved change, in the server's names (APIv2SectionOverride). Not all the server says of it: a write must not send its
/// timestamps back.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[cfg_attr(test, derive(serde::Deserialize))]
pub struct Override {
    pub id: String,
    /// Empty for a row that the profile added.
    pub section_id: String,
    /// None keeps the server's order.
    pub position: Option<i64>,
    pub hidden: bool,
    pub removed: bool,
    pub section_type: String,
    pub title: String,
    pub featured: Option<bool>,
    pub item_limit: Option<i64>,
    pub is_user_added: bool,
    pub user_section_type: String,
    pub user_title: String,
    pub config: Option<String>,
    pub user_config: Option<String>,
}

#[derive(Debug)]
pub struct HomeLayout {
    pub rows: Vec<Row>,
    pub saved: Vec<Override>,
}

/// Which row it is.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Recipe {
        section_type: String,
        /// Canonical JSON.
        config: Option<String>,
    },
    Collection {
        id: String,
        /// The profile's own, not a library's.
        is_own: bool,
    },
}

impl Row {
    /// APIv2ProfileSectionSetting.displayTitle: the title, else the default title, else the type in words.
    pub fn name(&self) -> String {
        display_title(&self.title, &self.default_title, &self.section_type)
    }

    /// HomeSectionsEditorModel.matchesRecipe, ProfileHomeLayout.matchingCollectionRow. The type counts in any case.
    fn shows(&self, source: &Source) -> bool {
        match source {
            Source::Recipe {
                section_type,
                config,
            } => {
                crate::dotnet::eq_ignore_case(Some(&self.section_type), section_type)
                    && self.config == *config
            }
            Source::Collection { id, is_own } => {
                let config = self.config.as_deref();
                let shown = config::string_member(config, collection_key(*is_own));
                is_collection_type(&self.section_type)
                    && shown.is_ok_and(|shown| shown.as_ref() == Some(id))
            }
        }
    }
}

impl Source {
    fn section_type(&self) -> &str {
        match self {
            Self::Recipe { section_type, .. } => section_type,
            Self::Collection { .. } => "collection",
        }
    }

    fn config(&self) -> Option<String> {
        match self {
            Self::Recipe { config, .. } => config.clone(),
            Self::Collection { id, is_own } => Some(config::single(collection_key(*is_own), id)),
        }
    }
}

fn collection_key(is_own: bool) -> &'static str {
    if is_own {
        "user_collection_id"
    } else {
        "library_collection_id"
    }
}

/// One past the highest position on the page (web `nextAppendPosition`); admin positions can be sparse.
pub fn next_append_position(positions: impl Iterator<Item = i64>) -> i64 {
    positions.max().unwrap_or(-1).wrapping_add(1)
}

pub fn display_title(title: &str, default_title: &str, section_type: &str) -> String {
    [title, default_title]
        .into_iter()
        .map(str::trim)
        .find(|title| !title.is_empty())
        .map_or_else(|| in_words(section_type), str::to_owned)
}

/// "because_you_watched" as "Because You Watched".
pub fn in_words(name: &str) -> String {
    let words: Vec<String> = name
        .split('_')
        .filter_map(|word| {
            let mut rest = word.chars();
            let first = rest.next()?;
            let first = char_to_upper_invariant(first);
            Some(format!("{first}{}", lower(rest.as_str())))
        })
        .collect();
    words.join(" ")
}

pub fn is_collection_type(section_type: &str) -> bool {
    matches!(
        lower(section_type).as_str(),
        "collection" | "user_collection" | "library_collection"
    )
}

#[cfg(test)]
mod tests;
