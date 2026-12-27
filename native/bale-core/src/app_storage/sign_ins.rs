//! The secrets of a saved account, by its `credential_key`.

use super::names::{ACCESS_TOKEN, PROFILE_PROOF, REFRESH_TOKEN, SECRETS};
use super::{StoreError, Stores};

/// Whether the account can be opened without signing in again. Its secret isn't read.
pub fn has_session(stores: &Stores, key: &str) -> bool {
    stores.secrets.has(REFRESH_TOKEN, key)
}

pub fn refresh_token(stores: &Stores, key: &str) -> Option<String> {
    stores.secrets.read(REFRESH_TOKEN, key)
}

pub fn access_token(stores: &Stores, key: &str) -> Option<String> {
    stores.secrets.read(ACCESS_TOKEN, key)
}

pub fn profile_proof(stores: &Stores, key: &str) -> Option<String> {
    stores.secrets.read(PROFILE_PROOF, key)
}

pub fn keep_refresh_token(stores: &Stores, key: &str, token: &str) -> Result<(), StoreError> {
    keep(stores, REFRESH_TOKEN, key, Some(token))
}

pub fn keep_access_token(
    stores: &Stores,
    key: &str,
    token: Option<&str>,
) -> Result<(), StoreError> {
    keep(stores, ACCESS_TOKEN, key, token)
}

pub fn keep_profile_proof(
    stores: &Stores,
    key: &str,
    proof: Option<&str>,
) -> Result<(), StoreError> {
    keep(stores, PROFILE_PROOF, key, proof)
}

/// No secret, or an empty one, leaves none stored.
fn keep(
    stores: &Stores,
    resource: &str,
    key: &str,
    secret: Option<&str>,
) -> Result<(), StoreError> {
    match secret.filter(|secret| !secret.is_empty()) {
        Some(secret) => stores.secrets.write(resource, key, secret),
        None => {
            stores.secrets.forget(resource, key);
            Ok(())
        }
    }
}

/// The account left this device, or the server refused its sign-in. The list of the films' servers names hosts the viewer
/// uses, so it goes too.
pub fn forget(stores: &Stores, key: &str) {
    for resource in SECRETS {
        stores.secrets.forget(resource, key);
    }
    crate::film_reader::known_servers::forget();
}
