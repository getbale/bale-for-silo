//! What a server says of itself, by its address without a slash at its end. It stays when the last account signs out, so
//! that the sign-in page can still name the server.

use super::names::{self, Name};
use super::{StoreError, Stores, Value};

pub fn name(stores: &Stores, server: &str) -> Result<Option<String>, StoreError> {
    stores.settings.text(&names::SERVER_NAME.of(server))
}

/// The address of its picture, as the server gave it.
#[cfg(test)]
pub fn mark(stores: &Stores, server: &str) -> Result<Option<String>, StoreError> {
    stores.settings.text(&names::SERVER_MARK.of(server))
}

/// None when the server was never asked, and empty when it has no colour.
pub fn accent(stores: &Stores, server: &str) -> Result<Option<String>, StoreError> {
    stores.settings.text(&names::SERVER_ACCENT.of(server))
}

/// How many cards a row may have at most (`landing_calls::KnownItemLimit`). None when the server never said it.
pub fn row_limit(stores: &Stores, server: &str) -> Result<Option<i64>, StoreError> {
    let kept = stores.settings.read(&names::SERVER_ROW_LIMIT.of(server))?;
    Ok(match kept {
        Some(Value::Whole(limit)) => Some(limit.into()),
        _ => None,
    })
}

/// A server that gives no name keeps the last one it gave.
pub fn keep_name(stores: &Stores, server: &str, name: &str) -> Result<(), StoreError> {
    keep(stores, names::SERVER_NAME, server, Some(name))
}

pub fn keep_mark(stores: &Stores, server: &str, mark: Option<&str>) -> Result<(), StoreError> {
    keep(stores, names::SERVER_MARK, server, mark)
}

pub fn keep_accent(stores: &Stores, server: &str, accent: Option<&str>) -> Result<(), StoreError> {
    let accent = Some(accent.unwrap_or_default());
    keep(stores, names::SERVER_ACCENT, server, accent)
}

pub fn keep_row_limit(stores: &Stores, server: &str, limit: i64) -> Result<(), StoreError> {
    let limit = i32::try_from(limit).unwrap_or(i32::MAX);
    let name = names::SERVER_ROW_LIMIT.of(server);
    stores.settings.write(&name, Value::Whole(limit))
}

fn keep(stores: &Stores, name: Name, server: &str, text: Option<&str>) -> Result<(), StoreError> {
    stores.settings.keep_text(&name.of(server), text)
}
