//! Where the list is kept, and how it is written there. .NET wrote the file before, so its names begin with a capital.

use std::io;
use std::path::PathBuf;
use std::sync::Mutex;

use serde_json::{Map, Value};

use super::{ListError, lock};
use crate::app_session::moment;
use crate::app_storage::files;
use crate::saved_servers::{self as rules, RawSavedServerState, SavedServerState};

/// The one text that the list is.
pub trait Place: Send + Sync {
    /// None when there is none yet.
    fn read(&self) -> io::Result<Option<String>>;
    /// Replaces it in one step: a write that fails leaves the one before.
    fn write(&self, text: &str) -> io::Result<()>;
}

pub struct InFile(pub PathBuf);

impl Place for InFile {
    fn read(&self) -> io::Result<Option<String>> {
        files::read(&self.0)
    }

    fn write(&self, text: &str) -> io::Result<()> {
        files::write(&self.0, text)
    }
}

/// For made-up lists and tests. It ends with the program.
#[derive(Default)]
pub struct InMemory(Mutex<Option<String>>);

impl Place for InMemory {
    fn read(&self) -> io::Result<Option<String>> {
        Ok(lock(&self.0).clone())
    }

    fn write(&self, text: &str) -> io::Result<()> {
        *lock(&self.0) = Some(text.to_owned());
        Ok(())
    }
}

pub fn text(state: &SavedServerState) -> Option<String> {
    let state = serde_json::to_value(state).ok()?;
    serde_json::to_string(&renamed(state, &capitalized)).ok()
}

pub fn read(text: &str) -> Result<SavedServerState, ListError> {
    let unreadable = |_| ListError::Unreadable;
    let stored: Value = serde_json::from_str(text).map_err(|_| ListError::Unreadable)?;
    let raw = serde_json::from_value::<Option<RawSavedServerState>>(renamed(stored, &with_lines));
    let state = rules::validate(raw.map_err(|_| ListError::Unreadable)?).map_err(unreadable)?;
    checked(state)
}

/// The rules don't look at the moments, but nobody could work with a list that has a wrong one.
pub fn checked(state: SavedServerState) -> Result<SavedServerState, ListError> {
    let mut ends = (state.accounts.iter()).filter_map(|a| a.access_token_expires_at.as_deref());
    if ends.all(|end| moment::milliseconds(end).is_some()) {
        Ok(state)
    } else {
        Err(ListError::Unreadable)
    }
}

/// With every member's name as `name` writes it. No name in the list is somebody's own text.
fn renamed(value: Value, name: &dyn Fn(&str) -> String) -> Value {
    match value {
        Value::Object(members) => {
            let members = members.into_iter();
            Value::Object(Map::from_iter(
                members.map(|(key, value)| (name(&key), renamed(value, name))),
            ))
        }
        Value::Array(items) => {
            Value::Array(items.into_iter().map(|item| renamed(item, name)).collect())
        }
        other => other,
    }
}

/// `last_used_at` as `LastUsedAt`.
fn capitalized(name: &str) -> String {
    let word = |word: &str| {
        let (first, rest) = word.split_at_checked(1).unwrap_or((word, ""));
        first.to_ascii_uppercase() + rest
    };
    name.split('_').map(word).collect()
}

/// `LastUsedAt` as `last_used_at`. A name that .NET would not have known, because it has no capital, is none here either.
fn with_lines(name: &str) -> String {
    if !name.starts_with(|first: char| first.is_ascii_uppercase()) {
        return format!("-{name}");
    }
    let mut lined = String::with_capacity(name.len() + 4);
    for letter in name.chars() {
        if letter.is_ascii_uppercase() && !lined.is_empty() {
            lined.push('_');
        }
        lined.push(letter.to_ascii_lowercase());
    }
    lined
}
