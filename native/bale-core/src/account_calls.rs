//! Who uses Bale, as calls of `abi_api.rs`: signing in, the login's renewal and its end, the account and its profiles (in
//! C#: `PasswordSignIn`, `DeviceLoginFlow`, `SiloClient`, `ProfileRepository`). C# keeps the login and decides when it is
//! over.
//!
//! What these calls send and get holds tokens, passwords and PINs. So nothing here has a `Debug`, and an error says no more than the
//! server's own problem document.

pub mod device;
pub mod profiles;
pub mod session;
pub mod sign_in;
#[cfg(test)]
mod tests;

use crate::api::answer::{self, Document};
use crate::api::{Api, ApiError, Rules};

/// Sends a request by `rules` and reads its answer. An empty `body` is none.
/// `problems`: as [`answer::read`] takes them.
fn ask(
    api: Api,
    rules: &Rules,
    method: &str,
    path: &str,
    body: &[u8],
    problems: &[u16],
) -> Result<Option<Document>, ApiError> {
    answer::read(&api.answer(rules, method, path, &[], body)?, problems)
}
