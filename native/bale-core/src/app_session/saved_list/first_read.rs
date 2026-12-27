//! What the first start with accounts makes its list from: the list of servers with one account each, or the one session of
//! the versions before that. Neither is ever changed, and no secret is read, moved or renamed: an account keeps the exact key
//! that its server's secrets have in the vault, so nobody has to sign in again.

use super::{ListError, file};
use crate::app_session::moment;
use crate::app_storage::device::new_plain_id;
use crate::app_storage::legacy::LegacySession;
use crate::saved_servers::{self as rules, LegacyServerSession, SavedServerState, V1State};

/// What older versions kept.
pub trait Before {
    /// The text of the list with one account for each server; None: there is none.
    fn servers(&self) -> Result<Option<String>, ListError>;
    fn session(&self) -> Result<Option<LegacySession>, ListError>;
    /// Whether the vault has a session under this key.
    fn has_session(&self, key: &str) -> bool;
}

/// Bale is new here.
#[cfg(any(test, feature = "debug-probes"))]
pub struct Nothing;

#[cfg(any(test, feature = "debug-probes"))]
impl Before for Nothing {
    fn servers(&self) -> Result<Option<String>, ListError> {
        Ok(None)
    }

    fn session(&self) -> Result<Option<LegacySession>, ListError> {
        Ok(None)
    }

    fn has_session(&self, _: &str) -> bool {
        false
    }
}

pub fn from_older_versions(before: &dyn Before, now: i64) -> Result<SavedServerState, ListError> {
    let Some(servers) = older_list(before, now)? else {
        return Ok(SavedServerState::default());
    };
    let keys = servers.entries.iter().map(|server| &server.credential_key);
    let signed_in: Vec<bool> = keys.map(|key| before.has_session(key)).collect();
    let ids: Vec<String> = signed_in.iter().map(|_| new_plain_id()).collect();
    file::checked(rules::migrate_finish(servers, &signed_in, &ids))
}

fn older_list(before: &dyn Before, now: i64) -> Result<Option<V1State>, ListError> {
    if let Some(text) = before.servers()? {
        let servers = rules::migrate_parse_v1(&text);
        return servers.map(Some).map_err(|_| ListError::Unreadable);
    }
    let session = before.session()?.map(|session| LegacyServerSession {
        server_url: session.server_url,
        fetched_name: session.server_name,
        profile_id: session.profile_id,
        profile_name: session.profile_name,
        profile_avatar: session.profile_avatar,
        account_name: session.account_name,
        access_token_expires_at: session
            .access_token_expires
            .and_then(|seconds| moment::text(seconds.saturating_mul(1000))),
    });
    Ok(session.and_then(|session| rules::migrate_from_legacy(&session, now)))
}
