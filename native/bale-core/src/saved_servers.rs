//! Port of `src/Bale.Core/Connection/ServerAddress.cs` and
//! `src/Bale.Core/Connection/SavedServerRegistry.cs` (slice 13 of `docs/rust-port.md`).

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::dotnet;
use crate::server_address::http_origin_digest;

const UNREADABLE_MSG: &str = "Saved server list is unreadable.";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedServer {
    pub id: String,
    pub url: String,
    #[serde(default)]
    pub fetched_name: Option<String>,
    #[serde(default)]
    pub last_used_at_epoch_ms: i64,
    #[serde(default)]
    pub verified_server_id: Option<String>,
    #[serde(default)]
    pub legacy_data_unclaimed: bool,
    #[serde(default)]
    pub user_override_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedAccount {
    pub id: String,
    pub server_id: String,
    pub credential_key: String,
    #[serde(default)]
    pub server_user_id: Option<String>,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub profile_id: Option<String>,
    #[serde(default)]
    pub profile_name: Option<String>,
    #[serde(default)]
    pub profile_avatar: Option<String>,
    #[serde(default)]
    pub access_token_expires_at: Option<String>,
    #[serde(default)]
    pub profile_count: Option<i32>,
    #[serde(default)]
    pub added_at_epoch_ms: i64,
    #[serde(default)]
    pub last_used_at_epoch_ms: i64,
    #[serde(default)]
    pub needs_sign_in: bool,
    #[serde(default)]
    pub adopts_legacy_data: bool,
}

impl SavedAccount {
    /// Whose the settings of this account on its server are, in their stored names. The account that was there before there
    /// were accounts keeps the names of that time.
    pub fn server_scope(&self) -> String {
        if self.adopts_legacy_data {
            self.server_id.clone()
        } else {
            format!("{}.{}", self.server_id, self.id)
        }
    }

    /// Whose the settings of a profile of this account are: profile ids repeat between accounts.
    pub fn profile_scope(&self, profile: &str) -> String {
        if self.adopts_legacy_data {
            profile.to_owned()
        } else {
            format!("{}/{profile}", self.id)
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedServerState {
    pub entries: Vec<SavedServer>,
    pub accounts: Vec<SavedAccount>,
    pub active_server_id: Option<String>,
    pub active_account_id: Option<String>,
    pub approved_http_origins: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RawSavedServerState {
    pub entries: Option<Vec<Option<SavedServer>>>,
    pub accounts: Option<Vec<Option<SavedAccount>>>,
    pub active_server_id: Option<String>,
    pub active_account_id: Option<String>,
    pub approved_http_origins: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct V1Server {
    pub id: String,
    pub url: String,
    pub credential_key: String,
    #[serde(default)]
    pub fetched_name: Option<String>,
    #[serde(default)]
    pub profile_id: Option<String>,
    #[serde(default)]
    pub profile_name: Option<String>,
    #[serde(default)]
    pub profile_avatar: Option<String>,
    #[serde(default)]
    pub account_name: Option<String>,
    #[serde(default)]
    pub access_token_expires_at: Option<String>,
    #[serde(default)]
    pub last_used_at_epoch_ms: i64,
    #[serde(default)]
    pub verified_server_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct V1State {
    pub entries: Vec<V1Server>,
    pub active_server_id: Option<String>,
    pub approved_http_origins: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawV1Server {
    id: Option<String>,
    url: Option<String>,
    credential_key: Option<String>,
    fetched_name: Option<String>,
    profile_id: Option<String>,
    profile_name: Option<String>,
    profile_avatar: Option<String>,
    account_name: Option<String>,
    access_token_expires_at: Option<String>,
    #[serde(default)]
    last_used_at_epoch_ms: i64,
    verified_server_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawV1State {
    entries: Option<Vec<Option<RawV1Server>>>,
    active_server_id: Option<String>,
    approved_http_origins: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct LegacyServerSession {
    pub server_url: Option<String>,
    pub fetched_name: Option<String>,
    pub profile_id: Option<String>,
    pub profile_name: Option<String>,
    pub profile_avatar: Option<String>,
    pub account_name: Option<String>,
    pub access_token_expires_at: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountRoute {
    ServerEntry,
    Restore,
    SignIn,
    ChangeAccount,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountServerGroup {
    pub server: SavedServer,
    pub accounts: Vec<SavedAccount>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdoptSignInResult {
    pub state: SavedServerState,
    pub account: SavedAccount,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoveResult {
    pub state: SavedServerState,
    pub removed: Vec<SavedAccount>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoveAccountlessResult {
    pub state: SavedServerState,
    pub removed_count: i32,
}

/// Parses and normalizes a Silo server address like `ServerAddress.TryParse`.
///
/// Accepts `"silo.example.com"`, `"https://silo.example.com/"` or `"http://192.168.1.10:8080"`.
/// A missing scheme means `https`. The result never ends in a slash.
pub fn try_parse_server_address(input: Option<&str>) -> Option<String> {
    let text = input?.trim();
    if text.is_empty() {
        return None;
    }
    let with_scheme = if text.contains("://") {
        text.to_owned()
    } else {
        format!("https://{text}")
    };
    let parsed = parse_http_url(&with_scheme)?;
    let mut out = String::with_capacity(with_scheme.len());
    out.push_str(parsed.scheme);
    out.push_str("://");
    if let Some(userinfo) = parsed.userinfo {
        out.push_str(userinfo);
        out.push('@');
    }
    out.push_str(&parsed.authority);
    out.push_str(parsed.path.trim_end_matches('/'));
    Some(out)
}

/// The form that every request's address begins with: no trailing slash.
pub fn to_base_url(url: &str) -> String {
    url.trim_end_matches('/').to_owned()
}

/// Matches `.NET new Uri(url).Authority` (host + optional `:port` when non-default).
pub fn authority(url: &str) -> Option<String> {
    parse_http_url(url).map(|p| p.authority)
}

/// `SavedServer.DisplayName`: viewer's override name, else server's fetched name, else `Uri.Authority`.
pub fn server_display_name(
    url: &str,
    fetched_name: Option<&str>,
    user_override_name: Option<&str>,
) -> String {
    if let Some(name) = user_override_name.filter(|s| !is_whitespace(s)) {
        return name.to_owned();
    }
    if let Some(name) = fetched_name.filter(|s| !is_whitespace(s)) {
        return name.to_owned();
    }
    authority(url).unwrap_or_else(|| host_label(url))
}

/// Fallback display address without its scheme and trailing slashes.
fn host_label(url: &str) -> String {
    match url.find("://") {
        Some(pos) => url[pos + 3..].trim_end_matches('/').to_owned(),
        None => url.trim_end_matches('/').to_owned(),
    }
}

/// `SavedAccount.DisplayName`: `"Account"` when username is blank.
pub fn account_display_name(username: Option<&str>) -> String {
    match username.filter(|s| !is_whitespace(s)) {
        Some(name) => name.to_owned(),
        None => "Account".to_owned(),
    }
}

/// `SavedServerRegistry.IdFor`: unpadded base64url of UTF-8 bytes of `ToBaseUrl(server)`.
pub fn id_for(url: &str) -> String {
    let base = to_base_url(url);
    base64url_encode_no_pad(base.as_bytes())
}

struct ParsedUrl<'a> {
    scheme: &'static str,
    userinfo: Option<&'a str>,
    authority: String,
    path: &'a str,
}

fn parse_http_url(input: &str) -> Option<ParsedUrl<'_>> {
    let sep = input.find("://")?;
    let raw_scheme = &input[..sep];
    let scheme = if raw_scheme.eq_ignore_ascii_case("https") {
        "https"
    } else if raw_scheme.eq_ignore_ascii_case("http") {
        "http"
    } else {
        return None;
    };
    let rest = &input[sep + 3..];
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let raw_authority = &rest[..authority_end];
    if raw_authority.is_empty() {
        return None;
    }
    let after_authority = &rest[authority_end..];
    let path_end = after_authority
        .find(['?', '#'])
        .unwrap_or(after_authority.len());
    let path = &after_authority[..path_end];

    let (userinfo, host_port) = match raw_authority.rfind('@') {
        Some(at) => (Some(&raw_authority[..at]), &raw_authority[at + 1..]),
        None => (None, raw_authority),
    };
    if host_port.is_empty() {
        return None;
    }

    let (raw_host, port_str) = if host_port.starts_with('[') {
        let close = host_port.find(']')?;
        let host = &host_port[..=close];
        let after = &host_port[close + 1..];
        if after.is_empty() {
            (host, None)
        } else {
            let p = after.strip_prefix(':')?;
            (host, Some(p))
        }
    } else if let Some(colon) = host_port.rfind(':') {
        (&host_port[..colon], Some(&host_port[colon + 1..]))
    } else {
        (host_port, None)
    };

    if raw_host.is_empty() || raw_host == "[]" {
        return None;
    }
    if raw_host
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || c == '\\')
    {
        return None;
    }
    if raw_host.starts_with('[') {
        let inner = &raw_host[1..raw_host.len() - 1];
        if inner.is_empty()
            || !inner
                .bytes()
                .all(|b| b.is_ascii_hexdigit() || b == b':' || b == b'.')
        {
            return None;
        }
    } else if raw_host.contains(':') {
        return None;
    }

    let port: Option<u16> = match port_str {
        None | Some("") => None,
        Some(p) => {
            if !p.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let parsed = p.parse::<u16>().ok()?;
            let is_default =
                (scheme == "http" && parsed == 80) || (scheme == "https" && parsed == 443);
            if is_default { None } else { Some(parsed) }
        }
    };

    let host_lower = raw_host.to_ascii_lowercase();
    let authority = match port {
        Some(p) => format!("{host_lower}:{p}"),
        None => host_lower,
    };

    Some(ParsedUrl {
        scheme,
        userinfo,
        authority,
        path,
    })
}

fn base64url_encode_no_pad(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    let mut i = 0;
    while i + 3 <= bytes.len() {
        let n = ((bytes[i] as u32) << 16) | ((bytes[i + 1] as u32) << 8) | (bytes[i + 2] as u32);
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 6) & 0x3F) as usize] as char);
        out.push(TABLE[(n & 0x3F) as usize] as char);
        i += 3;
    }
    match bytes.len() - i {
        1 => {
            let n = (bytes[i] as u32) << 16;
            out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
            out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        }
        2 => {
            let n = ((bytes[i] as u32) << 16) | ((bytes[i + 1] as u32) << 8);
            out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
            out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
            out.push(TABLE[((n >> 6) & 0x3F) as usize] as char);
        }
        _ => {}
    }
    out
}

fn is_whitespace(s: &str) -> bool {
    s.chars().all(char::is_whitespace)
}

fn is_canonical(url: Option<&str>, id: Option<&str>) -> bool {
    let (Some(url), Some(id)) = (url, id) else {
        return false;
    };
    let Some(parsed) = try_parse_server_address(Some(url)) else {
        return false;
    };
    url == parsed && id == id_for(&parsed)
}

pub fn validate(raw: Option<RawSavedServerState>) -> Result<SavedServerState, &'static str> {
    let raw = raw.ok_or(UNREADABLE_MSG)?;
    let raw_entries = raw.entries.ok_or(UNREADABLE_MSG)?;
    let raw_accounts = raw.accounts.ok_or(UNREADABLE_MSG)?;
    let approved_http_origins = raw.approved_http_origins.ok_or(UNREADABLE_MSG)?;

    let mut entries = Vec::with_capacity(raw_entries.len());
    let mut entry_ids = HashSet::with_capacity(raw_entries.len());
    for entry in raw_entries {
        let entry = entry.ok_or(UNREADABLE_MSG)?;
        if !is_canonical(Some(&entry.url), Some(&entry.id)) || !entry_ids.insert(entry.id.clone()) {
            return Err(UNREADABLE_MSG);
        }
        entries.push(entry);
    }

    if entries.is_empty() {
        if raw.active_server_id.is_some() {
            return Err(UNREADABLE_MSG);
        }
    } else if !raw
        .active_server_id
        .as_deref()
        .is_some_and(|id| entry_ids.contains(id))
    {
        return Err(UNREADABLE_MSG);
    }

    let mut accounts = Vec::with_capacity(raw_accounts.len());
    let mut account_ids = HashSet::with_capacity(raw_accounts.len());
    let mut cred_keys = HashSet::with_capacity(raw_accounts.len());
    for account in raw_accounts {
        let account = account.ok_or(UNREADABLE_MSG)?;
        if is_whitespace(&account.id)
            || is_whitespace(&account.credential_key)
            || !entry_ids.contains(&account.server_id)
            || !account_ids.insert(account.id.clone())
            || !cred_keys.insert(account.credential_key.clone())
        {
            return Err(UNREADABLE_MSG);
        }
        accounts.push(account);
    }

    if let Some(open) = raw.active_account_id.as_deref() {
        let ok = accounts
            .iter()
            .any(|a| a.id == open && raw.active_server_id.as_deref() == Some(a.server_id.as_str()));
        if !ok {
            return Err(UNREADABLE_MSG);
        }
    }

    Ok(SavedServerState {
        entries,
        accounts,
        active_server_id: raw.active_server_id,
        active_account_id: raw.active_account_id,
        approved_http_origins,
    })
}

pub fn migrate_parse_v1(v1_json: &str) -> Result<V1State, &'static str> {
    let raw: RawV1State = serde_json::from_str(v1_json).map_err(|_| UNREADABLE_MSG)?;
    let raw_entries = raw.entries.ok_or(UNREADABLE_MSG)?;
    let approved_http_origins = raw.approved_http_origins.ok_or(UNREADABLE_MSG)?;

    let mut entries = Vec::with_capacity(raw_entries.len());
    let mut ids = HashSet::with_capacity(raw_entries.len());
    for item in raw_entries {
        let item = item.ok_or(UNREADABLE_MSG)?;
        let (Some(id), Some(url), Some(credential_key)) = (item.id, item.url, item.credential_key)
        else {
            return Err(UNREADABLE_MSG);
        };
        if !is_canonical(Some(&url), Some(&id))
            || is_whitespace(&credential_key)
            || !ids.insert(id.clone())
        {
            return Err(UNREADABLE_MSG);
        }
        entries.push(V1Server {
            id,
            url,
            credential_key,
            fetched_name: item.fetched_name,
            profile_id: item.profile_id,
            profile_name: item.profile_name,
            profile_avatar: item.profile_avatar,
            account_name: item.account_name,
            access_token_expires_at: item.access_token_expires_at,
            last_used_at_epoch_ms: item.last_used_at_epoch_ms,
            verified_server_id: item.verified_server_id,
        });
    }

    if entries.is_empty() {
        if raw.active_server_id.is_some() {
            return Err(UNREADABLE_MSG);
        }
    } else if !raw
        .active_server_id
        .as_deref()
        .is_some_and(|id| ids.contains(id))
    {
        return Err(UNREADABLE_MSG);
    }

    Ok(V1State {
        entries,
        active_server_id: raw.active_server_id,
        approved_http_origins,
    })
}

pub fn migrate_from_legacy(legacy: &LegacyServerSession, now_ms: i64) -> Option<V1State> {
    let raw_url = legacy.server_url.as_deref()?;
    let base_url = try_parse_server_address(Some(raw_url))?;
    let id = id_for(&base_url);
    let entry = V1Server {
        id: id.clone(),
        url: base_url,
        // Keep the EXACT old vault username even if normalization changes the spelling.
        credential_key: raw_url.to_owned(),
        fetched_name: legacy.fetched_name.clone(),
        profile_id: legacy.profile_id.clone(),
        profile_name: legacy.profile_name.clone(),
        profile_avatar: legacy.profile_avatar.clone(),
        account_name: legacy.account_name.clone(),
        access_token_expires_at: legacy.access_token_expires_at.clone(),
        last_used_at_epoch_ms: now_ms,
        verified_server_id: None,
    };
    Some(V1State {
        entries: vec![entry],
        active_server_id: Some(id),
        approved_http_origins: Vec::new(),
    })
}

pub fn migrate_finish(
    v1: V1State,
    signed_in: &[bool],
    new_account_ids: &[String],
) -> SavedServerState {
    let mut servers = Vec::with_capacity(v1.entries.len());
    let mut accounts = Vec::new();
    let mut id_cursor = 0;
    for (idx, entry) in v1.entries.into_iter().enumerate() {
        let has_creds = signed_in.get(idx).copied().unwrap_or(false);
        servers.push(SavedServer {
            id: entry.id.clone(),
            url: entry.url,
            fetched_name: entry.fetched_name,
            last_used_at_epoch_ms: entry.last_used_at_epoch_ms,
            verified_server_id: entry.verified_server_id,
            legacy_data_unclaimed: !has_creds,
            user_override_name: None,
        });
        if !has_creds {
            continue;
        }
        let account_id = new_account_ids.get(id_cursor).cloned().unwrap_or_default();
        id_cursor += 1;
        accounts.push(SavedAccount {
            id: account_id,
            server_id: entry.id,
            credential_key: entry.credential_key,
            server_user_id: None,
            username: entry.account_name,
            profile_id: entry.profile_id,
            profile_name: entry.profile_name,
            profile_avatar: entry.profile_avatar,
            access_token_expires_at: entry.access_token_expires_at,
            profile_count: None,
            added_at_epoch_ms: entry.last_used_at_epoch_ms,
            last_used_at_epoch_ms: entry.last_used_at_epoch_ms,
            needs_sign_in: false,
            adopts_legacy_data: true,
        });
    }
    let active_account_id = v1.active_server_id.as_deref().and_then(|active| {
        accounts
            .iter()
            .find(|a| a.server_id == active)
            .map(|a| a.id.clone())
    });
    SavedServerState {
        entries: servers,
        accounts,
        active_server_id: v1.active_server_id,
        active_account_id,
        approved_http_origins: v1.approved_http_origins,
    }
}

/// Active server first, then by last use descending.
pub fn sorted(state: &SavedServerState) -> Vec<SavedServer> {
    let mut list = state.entries.clone();
    list.sort_by(|a, b| {
        let a_active = state.active_server_id.as_deref() == Some(a.id.as_str());
        let b_active = state.active_server_id.as_deref() == Some(b.id.as_str());
        b_active
            .cmp(&a_active)
            .then_with(|| b.last_used_at_epoch_ms.cmp(&a.last_used_at_epoch_ms))
    });
    list
}

/// A server's accounts in the order they were added.
pub fn accounts_on(state: &SavedServerState, server_id: &str) -> Vec<SavedAccount> {
    let mut list: Vec<SavedAccount> = state
        .accounts
        .iter()
        .filter(|a| a.server_id == server_id)
        .cloned()
        .collect();
    list.sort_by_key(|a| a.added_at_epoch_ms);
    list
}

/// Change Account and Settings › Accounts order.
pub fn groups(state: &SavedServerState) -> Vec<AccountServerGroup> {
    sorted(state)
        .into_iter()
        .map(|server| {
            let accounts = accounts_on(state, &server.id);
            AccountServerGroup { server, accounts }
        })
        .collect()
}

fn current_account_id(state: &SavedServerState, server_id: &str) -> Option<String> {
    let mut list: Vec<&SavedAccount> = state
        .accounts
        .iter()
        .filter(|a| a.server_id == server_id)
        .collect();
    list.sort_by(|a, b| {
        a.needs_sign_in
            .cmp(&b.needs_sign_in)
            .then_with(|| b.last_used_at_epoch_ms.cmp(&a.last_used_at_epoch_ms))
    });
    list.first().map(|a| a.id.clone())
}

pub fn add_and_activate(
    mut state: SavedServerState,
    base_url: &str,
    name: Option<String>,
    verified_server_id: Option<String>,
    now_ms: i64,
) -> SavedServerState {
    let base = to_base_url(base_url);
    let id = id_for(&base);
    let old = state.entries.iter().find(|s| s.id == id).cloned();
    let mut entry = old.clone().unwrap_or_else(|| SavedServer {
        id: id.clone(),
        url: base,
        fetched_name: None,
        last_used_at_epoch_ms: 0,
        verified_server_id: None,
        legacy_data_unclaimed: false,
        user_override_name: None,
    });
    entry.fetched_name = name.or_else(|| old.as_ref().and_then(|o| o.fetched_name.clone()));
    entry.verified_server_id =
        verified_server_id.or_else(|| old.as_ref().and_then(|o| o.verified_server_id.clone()));
    entry.last_used_at_epoch_ms = now_ms;

    state.entries.retain(|s| s.id != id);
    state.entries.push(entry);
    state.active_server_id = Some(id.clone());
    state.active_account_id = current_account_id(&state, &id);
    state
}

fn activate_locked(
    mut state: SavedServerState,
    server_id: &str,
    account_id: Option<String>,
    now_ms: i64,
) -> SavedServerState {
    for entry in &mut state.entries {
        if entry.id == server_id {
            entry.last_used_at_epoch_ms = now_ms;
        }
    }
    if let Some(ref acct_id) = account_id {
        for account in &mut state.accounts {
            if account.id == *acct_id {
                account.last_used_at_epoch_ms = now_ms;
            }
        }
    }
    state.active_server_id = Some(server_id.to_owned());
    state.active_account_id = account_id;
    state
}

pub fn activate_account(
    state: SavedServerState,
    server_id: &str,
    account_id: Option<String>,
    now_ms: i64,
) -> Result<SavedServerState, &'static str> {
    if !state.entries.iter().any(|s| s.id == server_id) {
        return Err("Saved server was not found.");
    }
    if let Some(ref acct_id) = account_id
        && !state
            .accounts
            .iter()
            .any(|a| a.id == *acct_id && a.server_id == server_id)
    {
        return Err("Saved account was not found.");
    }
    Ok(activate_locked(state, server_id, account_id, now_ms))
}

/// Identity fields (`id`, `url`) never change through an update.
pub fn update_active(mut state: SavedServerState, updated: SavedServer) -> SavedServerState {
    if let Some(ref active_id) = state.active_server_id {
        for entry in &mut state.entries {
            if entry.id == *active_id {
                let mut pinned = updated.clone();
                pinned.id = entry.id.clone();
                pinned.url = entry.url.clone();
                *entry = pinned;
            }
        }
    }
    state
}

fn pin_account(old: &SavedAccount, mut updated: SavedAccount) -> SavedAccount {
    updated.id = old.id.clone();
    updated.server_id = old.server_id.clone();
    updated.credential_key = old.credential_key.clone();
    updated.adopts_legacy_data = old.adopts_legacy_data;
    updated
}

pub fn update_account(
    mut state: SavedServerState,
    account_id: &str,
    updated: SavedAccount,
) -> Option<SavedServerState> {
    if !state.accounts.iter().any(|a| a.id == account_id) {
        return None;
    }
    for account in &mut state.accounts {
        if account.id == account_id {
            *account = pin_account(account, updated.clone());
        }
    }
    Some(state)
}

pub fn record_profile_count(
    mut state: SavedServerState,
    account_id: &str,
    count: i32,
) -> Option<SavedServerState> {
    let existing = state.accounts.iter().find(|a| a.id == account_id)?;
    if existing.profile_count == Some(count) {
        return None;
    }
    for account in &mut state.accounts {
        if account.id == account_id {
            account.profile_count = Some(count);
        }
    }
    Some(state)
}

fn same_user(
    account: &SavedAccount,
    server_user_id: Option<&str>,
    username: Option<&str>,
) -> Option<bool> {
    if let (Some(a), Some(b)) = (
        account.server_user_id.as_deref().filter(|s| !s.is_empty()),
        server_user_id.filter(|s| !s.is_empty()),
    ) {
        return Some(a == b);
    }
    if let (Some(a), Some(b)) = (
        account.username.as_deref().filter(|s| !is_whitespace(s)),
        username.filter(|s| !is_whitespace(s)),
    ) {
        return Some(dotnet::eq_ignore_case(Some(a), b));
    }
    None
}

pub fn adopt_sign_in(
    mut state: SavedServerState,
    server_user_id: Option<String>,
    username: Option<String>,
    now_ms: i64,
    new_account_id: String,
) -> Result<AdoptSignInResult, &'static str> {
    let server = state
        .active_server_id
        .as_deref()
        .and_then(|id| state.entries.iter().find(|s| s.id == id))
        .cloned()
        .ok_or("Sign-in needs an active server.")?;

    let server_accounts: Vec<&SavedAccount> = state
        .accounts
        .iter()
        .filter(|a| a.server_id == server.id)
        .collect();
    let open = state
        .active_account_id
        .as_deref()
        .and_then(|id| server_accounts.iter().find(|a| a.id == id).copied());

    let matched = server_accounts
        .iter()
        .copied()
        .find(|a| same_user(a, server_user_id.as_deref(), username.as_deref()) == Some(true))
        .or_else(|| {
            open.filter(|a| {
                same_user(a, server_user_id.as_deref(), username.as_deref()) != Some(false)
            })
        })
        .cloned();

    let account = if let Some(mut m) = matched {
        m.server_user_id = server_user_id.or(m.server_user_id);
        if let Some(ref u) = username
            && !is_whitespace(u)
        {
            m.username = Some(u.clone());
        }
        m.needs_sign_in = false;
        m.last_used_at_epoch_ms = now_ms;
        m
    } else {
        let acct = SavedAccount {
            id: new_account_id.clone(),
            server_id: server.id.clone(),
            credential_key: format!("{}#{new_account_id}", server.url),
            server_user_id,
            username: username.filter(|u| !is_whitespace(u)),
            profile_id: None,
            profile_name: None,
            profile_avatar: None,
            access_token_expires_at: None,
            profile_count: None,
            added_at_epoch_ms: now_ms,
            last_used_at_epoch_ms: now_ms,
            needs_sign_in: false,
            adopts_legacy_data: server.legacy_data_unclaimed,
        };
        if server.legacy_data_unclaimed {
            for entry in &mut state.entries {
                if entry.id == server.id {
                    entry.legacy_data_unclaimed = false;
                }
            }
        }
        acct
    };

    for entry in &mut state.entries {
        if entry.id == server.id {
            entry.last_used_at_epoch_ms = now_ms;
        }
    }
    state.accounts.retain(|a| a.id != account.id);
    state.accounts.push(account.clone());
    state.active_account_id = Some(account.id.clone());

    Ok(AdoptSignInResult { state, account })
}

pub fn mark_needs_sign_in(mut state: SavedServerState, account_id: &str) -> SavedServerState {
    for account in &mut state.accounts {
        if account.id == account_id {
            account.needs_sign_in = true;
            account.access_token_expires_at = None;
        }
    }
    state
}

pub fn remove_server(mut state: SavedServerState, id: &str) -> RemoveResult {
    let removed: Vec<SavedAccount> = state
        .accounts
        .iter()
        .filter(|a| a.server_id == id)
        .cloned()
        .collect();
    state.entries.retain(|s| s.id != id);
    state.accounts.retain(|a| a.server_id != id);
    if state.active_server_id.as_deref() == Some(id) {
        let next = state
            .entries
            .iter()
            .max_by(|a, b| a.last_used_at_epoch_ms.cmp(&b.last_used_at_epoch_ms))
            .map(|s| s.id.clone());
        // Match LINQ OrderByDescending(s => s.LastUsedAtEpochMs).FirstOrDefault(): first on ties.
        let next = if next.is_some() {
            let mut ordered = state.entries.clone();
            ordered.sort_by_key(|a| std::cmp::Reverse(a.last_used_at_epoch_ms));
            ordered.first().map(|s| s.id.clone())
        } else {
            None
        };
        let next_account = next
            .as_deref()
            .and_then(|srv_id| current_account_id(&state, srv_id));
        state.active_server_id = next;
        state.active_account_id = next_account;
    }
    RemoveResult { state, removed }
}

pub fn remove_account(
    mut state: SavedServerState,
    account_id: &str,
    remove_server_flag: bool,
) -> Result<RemoveResult, &'static str> {
    let account = state
        .accounts
        .iter()
        .find(|a| a.id == account_id)
        .cloned()
        .ok_or("Saved account was not found.")?;
    if remove_server_flag {
        return Ok(remove_server(state, &account.server_id));
    }
    state.accounts.retain(|a| a.id != account_id);
    if state.active_account_id.as_deref() == Some(account_id) {
        state.active_account_id = None;
    }
    Ok(RemoveResult {
        state,
        removed: vec![account],
    })
}

pub fn remove_accountless_servers(mut state: SavedServerState) -> RemoveAccountlessResult {
    let before = state.entries.len();
    let active = state.active_server_id.clone();
    let accounts = &state.accounts;
    state.entries.retain(|s| {
        active.as_deref() == Some(s.id.as_str()) || accounts.iter().any(|a| a.server_id == s.id)
    });
    let removed_count = (before - state.entries.len()) as i32;
    RemoveAccountlessResult {
        state,
        removed_count,
    }
}

pub fn route(
    state: &SavedServerState,
    selection_required: bool,
    session_account_ids: &[String],
) -> AccountRoute {
    if state.entries.is_empty() || state.active_server_id.is_none() {
        return AccountRoute::ServerEntry;
    }
    let has_session = |id: &str| session_account_ids.iter().any(|s| s == id);
    let open = state
        .active_account_id
        .as_deref()
        .and_then(|id| state.accounts.iter().find(|a| a.id == id));
    if let Some(open) = open
        && !open.needs_sign_in
        && has_session(&open.id)
    {
        return if selection_required && state.accounts.len() >= 2 {
            AccountRoute::ChangeAccount
        } else {
            AccountRoute::Restore
        };
    }
    let open_id = open.map(|a| a.id.as_str());
    let any_other = state
        .accounts
        .iter()
        .any(|a| Some(a.id.as_str()) != open_id && !a.needs_sign_in && has_session(&a.id));
    if any_other {
        AccountRoute::ChangeAccount
    } else {
        AccountRoute::SignIn
    }
}

/// Nothing may be sent to this address before the viewer agreed to do without encryption.
pub fn requires_http_approval(state: &SavedServerState, server: &str) -> bool {
    http_origin_digest(server).is_some_and(|digest| !state.approved_http_origins.contains(&digest))
}

/// The viewer agreed. An address that is encrypted needs it as little as one they agreed to before.
pub fn approve_http(mut state: SavedServerState, server: &str) -> SavedServerState {
    let digest = http_origin_digest(server);
    let digest = digest.filter(|digest| !state.approved_http_origins.contains(digest));
    state.approved_http_origins.extend(digest);
    state
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_normalizes_server_addresses() {
        assert_eq!(
            try_parse_server_address(Some("silo.example.com")).as_deref(),
            Some("https://silo.example.com")
        );
        assert_eq!(
            try_parse_server_address(Some("  https://EXAMPLE.com:443/silo/  ")).as_deref(),
            Some("https://example.com/silo")
        );
        assert_eq!(
            try_parse_server_address(Some("http://192.168.1.10:8080")).as_deref(),
            Some("http://192.168.1.10:8080")
        );
        assert_eq!(
            try_parse_server_address(Some("http://EXAMPLE.com:80/")).as_deref(),
            Some("http://example.com")
        );
        assert_eq!(try_parse_server_address(None), None);
        assert_eq!(try_parse_server_address(Some("")), None);
        assert_eq!(
            try_parse_server_address(Some("ftp://silo.example.com")),
            None
        );
        assert_eq!(try_parse_server_address(Some("https://")), None);
    }

    #[test]
    fn a_profiles_scope_names_its_account() {
        let account = |adopts_legacy_data| -> SavedAccount {
            serde_json::from_value(
                serde_json::json!({ "id": "sam", "server_id": "s", "credential_key": "k",
                "adopts_legacy_data": adopts_legacy_data }),
            )
            .unwrap()
        };
        assert_eq!(account(false).profile_scope("1"), "sam/1");
        // It was there before there were accounts.
        assert_eq!(account(true).profile_scope("1"), "1");
    }

    #[test]
    fn computes_authority_host_label_and_id() {
        assert_eq!(
            authority("https://example.com/silo").as_deref(),
            Some("example.com")
        );
        assert_eq!(
            authority("http://192.168.1.10:8080/silo").as_deref(),
            Some("192.168.1.10:8080")
        );
        assert_eq!(host_label("https://example.com/silo/"), "example.com/silo");
        assert_eq!(id_for("https://example.com"), "aHR0cHM6Ly9leGFtcGxlLmNvbQ");
    }
}
