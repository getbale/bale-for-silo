//! Changes of the values the server stores for a setting. They have no result.

use serde::Deserialize;
use serde_json::{Value, json};

use super::{DEVICE_SCOPE, Fields};
use crate::api::{Api, ApiError, encoded};

#[derive(Deserialize)]
pub struct WriteArguments {
    key: String,
    scope: Scope,
    value: Value,
}

#[derive(Deserialize)]
pub struct ClearArguments {
    key: String,
    scope: Scope,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Scope {
    Profile,
    ProfileDevice,
}

pub fn write(api: Api, arguments: &WriteArguments) -> Result<(), ApiError> {
    let body = json!({ "value": arguments.value }).to_string();
    let answer = api.put_bytes(&path(&arguments.key, arguments.scope), body.as_bytes())?;
    // A page of a proxy means that nothing was stored.
    Fields::read(&answer).map(drop)
}

/// What the setting falls back to applies again: the profile's value, or the server's default.
pub fn clear(api: Api, arguments: &ClearArguments) -> Result<(), ApiError> {
    api.delete(&path(&arguments.key, arguments.scope))
}

fn path(key: &str, scope: Scope) -> String {
    let scope = match scope {
        Scope::Profile => "profile",
        Scope::ProfileDevice => DEVICE_SCOPE,
    };
    format!("/api/v2/settings/values/{}?scope={scope}", encoded(key))
}
