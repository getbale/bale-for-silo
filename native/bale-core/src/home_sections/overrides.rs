//! The override set that saves a profile's Home layout (`ProfileHomeLayout.Overrides`; silo-apple
//! ProfileHomeLayout.swift, upstream PR 878, web `buildSectionOverrides`).

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
pub struct Row {
    id: String,
    is_custom: bool,
    hidden: bool,
    position: i64,
    featured: bool,
    item_limit: i64,
}

#[derive(Deserialize)]
pub struct Saved {
    id: String,
    /// Empty for a row the profile built itself.
    section_id: String,
    position: Option<i64>,
    is_user_added: bool,
}

#[derive(Deserialize)]
pub struct OverridesArgs {
    rows: Vec<Row>,
    /// The ids of the list as last read or saved.
    baseline: Vec<String>,
    saved: Vec<Saved>,
}

/// One override to send, in order. C# holds the records and makes the ids, so this only says which ones to combine.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Entry {
    /// A saved override for a row that isn't in the list: sent unchanged.
    Keep { saved: usize },
    /// A saved override with the row's hidden flag and this position, and a new id if it had none.
    Update {
        row: usize,
        saved: usize,
        new_id: bool,
        position: Option<i64>,
    },
    /// A row the profile added and hasn't saved yet.
    AddCustom {
        row: usize,
        new_id: bool,
        position: i64,
        featured: Option<bool>,
        item_limit: Option<i64>,
    },
    /// The first override for an admin row (always a new id).
    AddAdmin { row: usize, position: Option<i64> },
}

#[derive(PartialEq, Eq, Hash)]
enum Key<'a> {
    Custom(&'a str),
    Section(&'a str),
}

/// Positions are written only once the profile orders the page: the rows' order differs from the baseline's, a saved
/// admin override already pins a position, or a newly added row was moved. Until then a show/hide stores only
/// visibility, and an admin row without a saved override gets one only when it is hidden, so admin changes to the order
/// keep reaching the profile.
pub fn overrides(args: &OverridesArgs) -> Vec<Entry> {
    let OverridesArgs {
        rows,
        baseline,
        saved,
    } = args;
    // The server applies the last override saved for a section, so the last one wins here too.
    let latest: HashMap<Key, usize> = saved
        .iter()
        .enumerate()
        .map(|(index, entry)| (saved_key(entry), index))
        .collect();
    let ordered = reordered(rows, baseline)
        || saved
            .iter()
            .any(|entry| !entry.section_id.is_empty() && entry.position.is_some())
        || moved_new_row(rows, baseline);

    let mut used = HashSet::new();
    let mut result = Vec::with_capacity(rows.len());
    for (index, row) in rows.iter().enumerate() {
        let pinned = ordered.then_some(index as i64);
        let key = if row.is_custom {
            Key::Custom(&row.id)
        } else {
            Key::Section(&row.id)
        };
        if let Some(&at) = latest.get(&key) {
            used.insert(at);
            let entry = &saved[at];
            result.push(Entry::Update {
                row: index,
                saved: at,
                new_id: entry.id.is_empty(),
                position: pinned
                    .or(entry.position)
                    .or(row.is_custom.then_some(row.position)),
            });
        } else if row.is_custom {
            result.push(Entry::AddCustom {
                row: index,
                new_id: row.id.is_empty(),
                position: pinned.unwrap_or(row.position),
                featured: row.featured.then_some(true),
                item_limit: Some(row.item_limit).filter(|&limit| limit > 0),
            });
        } else if ordered || row.hidden {
            result.push(Entry::AddAdmin {
                row: index,
                position: pinned,
            });
        }
    }

    // Removing a user-added row omits its override, so the server deletes it; admin overrides stay.
    for (index, entry) in saved.iter().enumerate() {
        if !used.contains(&index)
            && latest[&saved_key(entry)] == index
            && !entry.is_user_added
            && !entry.section_id.is_empty()
        {
            result.push(Entry::Keep { saved: index });
        }
    }
    result
}

fn saved_key(entry: &Saved) -> Key<'_> {
    if entry.section_id.is_empty() {
        Key::Custom(&entry.id)
    } else {
        Key::Section(&entry.section_id)
    }
}

/// The rows both lists have are in a different order.
fn reordered(rows: &[Row], baseline: &[String]) -> bool {
    let now: HashSet<&str> = rows.iter().map(|row| row.id.as_str()).collect();
    let before: HashSet<&str> = baseline.iter().map(String::as_str).collect();
    let shared_now = rows
        .iter()
        .map(|row| row.id.as_str())
        .filter(|id| before.contains(id));
    let shared_before = baseline
        .iter()
        .map(String::as_str)
        .filter(|id| now.contains(id));
    !shared_now.eq(shared_before)
}

/// Rows are added at the bottom with rising positions, so any other placement is the profile's own ordering (web
/// movedNewRow).
fn moved_new_row(rows: &[Row], baseline: &[String]) -> bool {
    let known: HashSet<&str> = baseline.iter().map(String::as_str).collect();
    let from_first_new = rows
        .iter()
        .skip_while(|row| known.contains(row.id.as_str()));
    let mut previous = None;
    for row in from_first_new {
        if known.contains(row.id.as_str()) || previous.is_some_and(|last| row.position < last) {
            return true;
        }
        previous = Some(row.position);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(json: &str) -> Vec<Entry> {
        overrides(&serde_json::from_str(json).unwrap())
    }

    #[test]
    fn hiding_stores_only_visibility() {
        let entries = run(r#"{"rows":[
            {"id":"a","is_custom":false,"hidden":false,"position":0,"featured":false,"item_limit":20},
            {"id":"b","is_custom":false,"hidden":true,"position":1,"featured":false,"item_limit":20}],
            "baseline":["a","b"],"saved":[]}"#);
        assert_eq!(
            entries,
            [Entry::AddAdmin {
                row: 1,
                position: None
            }]
        );
    }

    #[test]
    fn the_last_saved_override_wins_and_custom_ones_are_dropped_with_their_row() {
        let entries = run(r#"{"rows":[
            {"id":"a","is_custom":false,"hidden":true,"position":0,"featured":false,"item_limit":20}],
            "baseline":["a","mine"],"saved":[
            {"id":"old","section_id":"a","position":null,"is_user_added":false},
            {"id":"","section_id":"a","position":null,"is_user_added":false},
            {"id":"mine","section_id":"","position":3,"is_user_added":true},
            {"id":"x","section_id":"gone","position":null,"is_user_added":false}]}"#);
        assert_eq!(
            entries,
            [
                Entry::Update {
                    row: 0,
                    saved: 1,
                    new_id: true,
                    position: None
                },
                Entry::Keep { saved: 3 }
            ]
        );
    }
}
