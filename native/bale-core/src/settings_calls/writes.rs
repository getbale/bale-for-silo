//! Changes of the values the server stores for a setting.

use serde_json::{Value, json};

use super::{DEVICE_SCOPE, Fields};
use crate::api::{Api, ApiError, encoded};

/// Whose value it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scope {
    Profile,
    /// This device's own, which outranks the profile's.
    Device,
}

pub fn write(api: Api, key: &str, scope: Scope, value: &Value) -> Result<(), ApiError> {
    let body = json!({ "value": value }).to_string();
    let answer = api.put_bytes(&path(key, scope), body.as_bytes())?;
    // A page of a proxy means that nothing was stored.
    Fields::read(&answer).map(drop)
}

/// What the setting falls back to applies again: the profile's value, or the server's default. The server answers 404 when
/// there was no value to remove (docs/settings-api.md), which is what was asked for.
pub fn clear(api: Api, key: &str, scope: Scope) -> Result<(), ApiError> {
    match api.delete(&path(key, scope)) {
        Err(ApiError::Refused(refusal)) if refusal.status == 404 => Ok(()),
        answer => answer,
    }
}

fn path(key: &str, scope: Scope) -> String {
    let scope = match scope {
        Scope::Profile => "profile",
        Scope::Device => DEVICE_SCOPE,
    };
    format!("/api/v2/settings/values/{}?scope={scope}", encoded(key))
}
