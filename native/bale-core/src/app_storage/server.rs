//! What a server says of itself, by its address without a slash at its end. It stays when the last account signs out, so
//! that the sign-in page can still name the server.

use super::names::{self, Name};
use super::{StoreError, Stores};

pub fn name(stores: &Stores, server: &str) -> Result<Option<String>, StoreError> {
    stores.settings.text(&names::SERVER_NAME.of(server))
}

/// The address of its picture, as the server gave it.
pub fn mark(stores: &Stores, server: &str) -> Result<Option<String>, StoreError> {
    stores.settings.text(&names::SERVER_MARK.of(server))
}

/// None when the server was never asked, and empty when it has no colour.
pub fn accent(stores: &Stores, server: &str) -> Result<Option<String>, StoreError> {
    stores.settings.text(&names::SERVER_ACCENT.of(server))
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

fn keep(stores: &Stores, name: Name, server: &str, text: Option<&str>) -> Result<(), StoreError> {
    stores.settings.keep_text(&name.of(server), text)
}
