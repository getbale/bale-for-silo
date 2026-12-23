//! The profile's own Home layout on the server (silo-apple APIv2Client+ProfileSections.swift; in C#
//! `HomeSectionsFeed`, home_sections.rs has its rules).

use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};
use std::panic::resume_unwind;

use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use super::Fields;
use crate::api::{Api, ApiError};
use crate::catalog::wire::readable;
use crate::home_sections::config;

/// The rows as the profile gets them, hidden ones included.
const ROWS: &str = "/api/v2/profile/sections/settings?scope=home";
/// What the profile changed.
const OVERRIDES: &str = "/api/v2/profile/sections?scope=home";

/// `ProfileLayoutRead`.
#[derive(Debug, Serialize)]
pub struct Layout {
    rows: Vec<Row>,
    saved: Vec<Override>,
}

/// `ProfileSectionRow`.
#[derive(Debug, Serialize)]
struct Row {
    id: String,
    section_type: String,
    title: String,
    default_title: String,
    featured: bool,
    item_limit: i64,
    hidden: bool,
    is_custom: bool,
    customized: bool,
    position: i64,
    /// Canonical JSON; None when the row has none.
    config: Option<String>,
}

/// `SectionOverrideEntry`: one saved change, in the server's names. Not all the server says of it: a write must not
/// send its timestamps back.
#[derive(Debug, Serialize, Deserialize)]
struct Override {
    id: String,
    section_id: String,
    position: Option<i64>,
    hidden: bool,
    removed: bool,
    section_type: String,
    title: String,
    featured: Option<bool>,
    item_limit: Option<i64>,
    is_user_added: bool,
    user_section_type: String,
    user_title: String,
    config: Option<String>,
    user_config: Option<String>,
}

#[derive(Deserialize)]
pub struct SaveArguments {
    overrides: Vec<Override>,
}

pub fn load(api: Api) -> Result<Layout, ApiError> {
    let (rows, saved) = std::thread::scope(|scope| {
        let saved = scope.spawn(|| entries(api, OVERRIDES, Override::read));
        let rows = entries(api, ROWS, Row::read);
        let saved = saved.join().unwrap_or_else(|panic| resume_unwind(panic));
        (rows, saved)
    });
    let (rows, saved) = (rows?, saved?);
    // APIv2Client.profileSectionSettings: a row without an id, or with another's, can't be saved back safely.
    let mut ids = HashSet::new();
    if !rows
        .iter()
        .all(|row| !row.id.is_empty() && ids.insert(&row.id))
    {
        let message = "The server's Home layout has rows without a unique id.";
        return Err(ApiError::Invalid(message));
    }
    Ok(Layout { rows, saved })
}

/// Makes these the profile's whole override set.
pub fn save(api: Api, arguments: &SaveArguments) -> Result<(), ApiError> {
    let written = arguments.overrides.iter().map(Override::written);
    let body = written
        .collect::<serde_json::Result<Vec<_>>>()
        .and_then(|overrides| serde_json::to_vec(&BTreeMap::from([("overrides", overrides)])));
    api.put(OVERRIDES, &body.map_err(|_| ApiError::Unreadable)?)
}

/// Drops every override: the server's own layout applies again.
pub fn reset(api: Api) -> Result<(), ApiError> {
    api.delete(OVERRIDES)
}

fn entries<T>(
    api: Api,
    path: &str,
    read: impl Fn(&Fields) -> Result<T, ApiError>,
) -> Result<Vec<T>, ApiError> {
    let answer = api.get_bytes(path, &[])?;
    // A value no Rust type can hold would be gone from the server with the next save.
    if matches!(readable(&answer), Cow::Owned(_)) {
        return Err(ApiError::Unreadable);
    }
    let entries = Fields::read(&answer)?.list("items");
    entries.iter().map(read).collect()
}

/// A config as canonical JSON: None without one, empty when it is no object.
pub fn stored_config(entry: &Fields, name: &str) -> Result<Option<String>, ApiError> {
    let Some(config) = entry.get::<&RawValue>(name) else {
        return Ok(None);
    };
    let config = config::canonical(Some(config.get())).map_err(|_| ApiError::Unreadable)?;
    Ok(Some(config.unwrap_or_else(|| "{}".to_owned())))
}

impl Row {
    fn read(entry: &Fields) -> Result<Self, ApiError> {
        Ok(Row {
            id: entry.get("id").unwrap_or_default(),
            section_type: entry.get("section_type").unwrap_or_default(),
            title: entry.get("title").unwrap_or_default(),
            default_title: entry.get("default_title").unwrap_or_default(),
            featured: entry.get("featured").unwrap_or_default(),
            item_limit: entry.get("item_limit").unwrap_or(20),
            hidden: entry.get("hidden").unwrap_or_default(),
            is_custom: entry.get("is_custom").unwrap_or_default(),
            customized: entry.get("customized").unwrap_or_default(),
            position: entry.get("position").unwrap_or_default(),
            config: stored_config(entry, "config")?,
        })
    }
}

impl Override {
    fn read(entry: &Fields) -> Result<Self, ApiError> {
        Ok(Override {
            id: entry.get("id").unwrap_or_default(),
            section_id: entry.get("section_id").unwrap_or_default(),
            position: entry.get("position"),
            hidden: entry.get("hidden").unwrap_or_default(),
            removed: entry.get("removed").unwrap_or_default(),
            section_type: entry.get("section_type").unwrap_or_default(),
            title: entry.get("title").unwrap_or_default(),
            featured: entry.get("featured"),
            item_limit: entry.get("item_limit"),
            is_user_added: entry.get("is_user_added").unwrap_or_default(),
            user_section_type: entry.get("user_section_type").unwrap_or_default(),
            user_title: entry.get("user_title").unwrap_or_default(),
            config: stored_config(entry, "config")?,
            user_config: stored_config(entry, "user_config")?,
        })
    }

    /// APIv2SectionOverride.encode: only the write schema's members (it refuses others), no empty section_id, and no
    /// config when none is saved ("{}" would save an empty one). A config goes out as the text it is.
    fn written(&self) -> serde_json::Result<BTreeMap<String, Box<RawValue>>> {
        let entry = serde_json::to_string(self)?;
        let mut members: BTreeMap<String, Box<RawValue>> = serde_json::from_str(&entry)?;
        members.retain(|name, value| match value.get() {
            "null" => false,
            r#""""# => name != "section_id",
            _ => true,
        });
        for name in ["config", "user_config"] {
            if let Some(config) = members.get_mut(name) {
                *config = RawValue::from_string(serde_json::from_str(config.get())?)?;
            }
        }
        Ok(members)
    }
}

#[cfg(test)]
mod tests;
