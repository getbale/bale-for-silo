//! What Settings reads and changes, as calls of `abi_api.rs` (in C#: `PlaybackSettingsFeed`, `SubtitleSettingsFeed`,
//! `HomeSectionsFeed`), and the badges on cards.

mod card_overlays;
mod fields;
pub mod home_rows;
mod playback;
mod row_choices;
mod subtitles;
#[cfg(test)]
pub mod tests;
mod writes;

use serde::Serialize;
use serde_json::Value;

use crate::api::{Api, ApiError};
use fields::Fields;

pub use card_overlays::card_overlays;
pub use playback::playback;
pub use row_choices::{choices, curated_recipes};
pub use subtitles::subtitles;
pub use writes::{clear, write};

/// The scope of a value that counts on this device only. It outranks the profile's.
const DEVICE_SCOPE: &str = "profile_device";

/// A setting as the server resolves it for the profile on this device.
#[derive(Debug, PartialEq, Serialize)]
pub struct Setting<T> {
    value: T,
    /// This device has a value of its own.
    device_override: bool,
}

impl<T> Setting<T> {
    /// `default` stands in for a value `read` can't use, and for a missing row.
    fn of(rows: &[Fields], key: &str, default: T, read: impl Fn(&Value) -> Option<T>) -> Self {
        let row = row(rows, key);
        let value = row.and_then(|row| row.get("value"));
        let scope: Option<String> = row.and_then(|row| row.get("scope"));
        Setting {
            value: value.as_ref().and_then(read).unwrap_or(default),
            device_override: scope.as_deref() == Some(DEVICE_SCOPE),
        }
    }
}

/// The first row of a setting counts.
fn row<'r, 'a>(rows: &'r [Fields<'a>], key: &str) -> Option<&'r Fields<'a>> {
    let mut rows = rows.iter();
    rows.find(|row| row.get::<String>("key").as_deref() == Some(key))
}

/// What the server resolves `keys` to. It answers 404 for all of them when it doesn't know one.
fn effective(api: Api, keys: &[&str]) -> Result<Vec<u8>, ApiError> {
    let query: Vec<_> = keys.iter().map(|key| ("keys", *key)).collect();
    api.get_bytes("/api/v2/settings/values/effective", &query)
}
