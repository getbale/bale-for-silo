//! The changes that save a profile's Home layout (silo-apple ProfileHomeLayout.swift, upstream PR 878, web
//! `buildSectionOverrides`).

use std::collections::{HashMap, HashSet};

use super::{Override, Row};

#[derive(PartialEq, Eq, Hash)]
enum Key<'a> {
    Custom(&'a str),
    Section(&'a str),
}

/// `read`: the rows as they were read. `saved`: what the profile had changed then.
///
/// Positions are written only once the profile orders the page: the rows' order differs from the one that was read, a saved
/// change of a server's row already pins a position, or a newly added row was moved. Until then a show or hide stores only
/// that, and a server's row without a saved change gets one only when it is hidden, so that the server's changes to the order
/// keep reaching the profile. A row that the profile added exists through its override: without it, the server deletes it.
pub fn overrides(
    rows: &[Row],
    read: &[Row],
    saved: &[Override],
    mut new_id: impl FnMut() -> String,
) -> Vec<Override> {
    // The server applies the last override saved for a section, so the last one wins here too.
    let latest: HashMap<Key, usize> = saved
        .iter()
        .enumerate()
        .map(|(index, entry)| (saved_key(entry), index))
        .collect();
    let pins_a_section =
        |entry: &Override| !entry.section_id.is_empty() && entry.position.is_some();
    let is_ordered =
        reordered(rows, read) || saved.iter().any(pins_a_section) || moved_new_row(rows, read);

    let mut used = HashSet::new();
    let mut result = Vec::with_capacity(rows.len());
    for (index, row) in rows.iter().enumerate() {
        let pinned = is_ordered.then_some(index as i64);
        let key = if row.is_custom {
            Key::Custom(&row.id)
        } else {
            Key::Section(&row.id)
        };
        if let Some(&at) = latest.get(&key) {
            used.insert(at);
            let own = row.is_custom.then_some(row.position);
            let mut entry = saved[at].clone();
            entry.position = pinned.or(entry.position).or(own);
            entry.hidden = row.hidden;
            if entry.id.is_empty() {
                entry.id = new_id();
            }
            result.push(entry);
        } else if row.is_custom {
            let mut entry = of_a_new_row(row);
            entry.position = pinned.or(entry.position);
            if entry.id.is_empty() {
                entry.id = new_id();
            }
            result.push(entry);
        } else if is_ordered || row.hidden {
            result.push(Override {
                id: new_id(),
                section_id: row.id.clone(),
                position: pinned,
                hidden: row.hidden,
                ..Override::default()
            });
        }
    }

    // Changes of sections that aren't in the list stay as they are.
    for (index, entry) in saved.iter().enumerate() {
        if !used.contains(&index)
            && latest[&saved_key(entry)] == index
            && !entry.is_user_added
            && !entry.section_id.is_empty()
        {
            result.push(entry.clone());
        }
    }
    result
}

fn of_a_new_row(row: &Row) -> Override {
    Override {
        id: row.id.clone(),
        position: Some(row.position),
        hidden: row.hidden,
        featured: row.featured.then_some(true),
        item_limit: Some(row.item_limit).filter(|&limit| limit > 0),
        is_user_added: true,
        user_section_type: row.section_type.clone(),
        user_title: row.title.clone(),
        user_config: row.config.clone(),
        ..Override::default()
    }
}

fn saved_key(entry: &Override) -> Key<'_> {
    if entry.section_id.is_empty() {
        Key::Custom(&entry.id)
    } else {
        Key::Section(&entry.section_id)
    }
}

fn ids(rows: &[Row]) -> impl Iterator<Item = &str> {
    rows.iter().map(|row| row.id.as_str())
}

/// The rows both lists have are in a different order.
fn reordered(rows: &[Row], read: &[Row]) -> bool {
    let now: HashSet<&str> = ids(rows).collect();
    let before: HashSet<&str> = ids(read).collect();
    let shared_now = ids(rows).filter(|id| before.contains(id));
    let shared_before = ids(read).filter(|id| now.contains(id));
    !shared_now.eq(shared_before)
}

/// Rows are added at the bottom with rising positions, so any other placement is the profile's own ordering (web
/// movedNewRow).
fn moved_new_row(rows: &[Row], read: &[Row]) -> bool {
    let known: HashSet<&str> = ids(read).collect();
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
mod tests;
