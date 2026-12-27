//! The debug command `storage`: what is stored on this device, to compare before and after an update. It shows types and
//! lengths, never a value, and of a name that says whose the value is only its pattern.

use std::fmt::Write;
use std::fs;
use std::path::Path;

use super::names::{self, Kind, Stored, Use};
use super::{Stores, Value};

pub fn describe(stores: &Stores) -> String {
    let mut lines = Vec::new();
    lines.extend(settings(stores));
    lines.extend(secrets(stores));
    lines.extend(match &stores.folder {
        Ok(folder) => files(folder),
        Err(error) => vec![unreadable("files", error.0)],
    });
    lines.join("\n") + "\n"
}

fn unreadable(store: &str, code: i32) -> String {
    format!("{store}: can't be read, 0x{code:08X}")
}

fn settings(stores: &Stores) -> Vec<String> {
    let all = match stores.settings.all() {
        Ok(all) => all,
        Err(error) => return vec![unreadable("settings", error.0)],
    };
    let mut lines: Vec<_> = all
        .iter()
        .map(|(name, value)| setting(name, value))
        .collect();
    // The store has no order of its own.
    lines.sort();
    lines.insert(0, format!("settings: {}", all.len()));
    lines
}

fn setting(name: &str, value: &Value) -> String {
    let mut line = match names::of_setting(name) {
        Some(row) => format!("  {}: known{}", row.name.pattern(), remark(row, value)),
        // The name itself could be somebody's.
        None => format!("  (a name of {} characters): unknown", characters(name)),
    };
    let _ = write!(line, ", {}", type_and_length(value));
    line
}

fn remark(row: &Stored, value: &Value) -> &'static str {
    if kind(value) != Some(row.kind) {
        return ", of another type than expected";
    }
    match row.used {
        Use::Kept => "",
        Use::Migration => ", only for taking over an older list",
        Use::Retired => ", no longer read",
    }
}

fn kind(value: &Value) -> Option<Kind> {
    match value {
        Value::Text(_) => Some(Kind::Text),
        Value::Whole(_) => Some(Kind::Whole),
        Value::YesNo(_) => Some(Kind::YesNo),
        Value::Long(_) => Some(Kind::Long),
        Value::Other => None,
    }
}

/// A text's length as Windows counts it; of the others the bytes each of them has.
fn type_and_length(value: &Value) -> String {
    match value {
        Value::Text(text) => format!("text, {}", characters(text)),
        Value::Whole(_) => "whole number, 4".to_owned(),
        Value::YesNo(_) => "yes or no, 1".to_owned(),
        Value::Long(_) => "long number, 8".to_owned(),
        Value::Other => "another type".to_owned(),
    }
}

fn characters(text: &str) -> usize {
    text.encode_utf16().count()
}

fn secrets(stores: &Stores) -> Vec<String> {
    let resources = match stores.secrets.resources() {
        Ok(resources) => resources,
        Err(error) => return vec![unreadable("vault", error.0)],
    };
    let mut lines = vec![format!("vault: {}", resources.len())];
    let count = |wanted: &str| resources.iter().filter(|name| *name == wanted).count();
    lines.extend(names::SECRETS.map(|name| format!("  {name}: known, {} entries", count(name))));
    let known = |name: &&String| names::SECRETS.contains(&name.as_str());
    let others = resources.iter().filter(|name| !known(name)).count();
    if others > 0 {
        lines.push(format!("  (other resources): unknown, {others} entries"));
    }
    lines
}

fn files(folder: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(folder) else {
        return vec!["files: can't be read".to_owned()];
    };
    let mut lines: Vec<_> = entries
        .flatten()
        .filter_map(|entry| {
            let about = entry.metadata().ok()?;
            let name = entry.file_name().to_string_lossy().into_owned();
            Some(match (about.is_dir(), names::is_known_file(&name)) {
                (true, _) => format!("  (a folder, {} characters): unknown", characters(&name)),
                (_, true) => format!("  {name}: known, {} bytes", about.len()),
                _ => format!(
                    "  (a file, {} characters): unknown, {} bytes",
                    characters(&name),
                    about.len()
                ),
            })
        })
        .collect();
    lines.sort();
    lines.insert(0, format!("files: {}", lines.len()));
    lines
}
