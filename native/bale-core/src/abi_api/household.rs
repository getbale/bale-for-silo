//! The part of the C ABI about the account's profiles (household.rs), which the pages of native/bale-app share.

use super::ApiSession;

/// Another account comes, or nobody is signed in any more: its profiles are not known, and nobody manages them. An answer
/// that is still on its way changes nothing.
///
/// # Safety
///
/// A non-null `session` must be open.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_household_forget(session: *const ApiSession) {
    // SAFETY: a non-null session is open by the ABI contract.
    if let Some(session) = unsafe { session.as_ref() } {
        session.memory.household.forget();
    }
}
