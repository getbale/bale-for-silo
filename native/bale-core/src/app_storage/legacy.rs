//! The one session of the versions before the list of servers. It is only read, to take it over.

use serde::Serialize;

use super::names::{self, Name};
use super::{StoreError, Stores, Value, server};

#[derive(Clone, Default, PartialEq, Eq, Serialize)]
pub struct LegacySession {
    pub server_url: Option<String>,
    pub server_name: Option<String>,
    pub profile_id: Option<String>,
    pub profile_name: Option<String>,
    pub profile_avatar: Option<String>,
    pub account_name: Option<String>,
    /// Seconds since 1970.
    pub access_token_expires: Option<i64>,
}

pub fn session(stores: &Stores) -> Result<LegacySession, StoreError> {
    let text = |name: Name| stores.settings.text(&name.of(""));
    let server_url = text(names::LEGACY_SERVER_URL)?;
    let server_name = server::name(stores, server_url.as_deref().unwrap_or_default())?;
    let expires = stores.settings.read(&names::LEGACY_TOKEN_EXPIRES.of(""))?;
    Ok(LegacySession {
        server_url,
        server_name,
        profile_id: text(names::LEGACY_PROFILE_ID)?,
        profile_name: text(names::LEGACY_PROFILE_NAME)?,
        profile_avatar: text(names::LEGACY_PROFILE_AVATAR)?,
        account_name: text(names::LEGACY_ACCOUNT_NAME)?,
        access_token_expires: match expires {
            Some(Value::Long(seconds)) => Some(seconds),
            _ => None,
        },
    })
}
