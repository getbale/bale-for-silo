//! The part of the C ABI about the settings a session remembers (viewer_settings.rs), asked without a call.

use super::ApiSession;
use crate::abi::hand_out;

/// Gives C# the known settings as JSON when their version is another one than `version`, which then takes the new one; 0
/// asks for them in any case. 1: `output` holds them, to be released with `bale_core_free`. 0: nothing changed, and
/// nothing was written. -1: a pointer is null.
///
/// # Safety
///
/// A non-null `session` must be open; `version`, `output` and `output_len` null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_settings_known(
    session: *const ApiSession,
    version: *mut u64,
    output: *mut *mut u8,
    output_len: *mut usize,
) -> i32 {
    // SAFETY: a non-null session is open and a non-null version readable by the ABI contract.
    let (Some(session), Some(version)) = (unsafe { (session.as_ref(), version.as_mut()) }) else {
        return -1;
    };
    if output.is_null() || output_len.is_null() {
        return -1;
    }
    let Some((now, known)) = session.memory.settings.changed_since(*version) else {
        return 0;
    };
    let Ok(json) = serde_json::to_vec(&known) else {
        return -1;
    };
    *version = now;
    // SAFETY: checked non-null above; the caller guarantees they are writable.
    unsafe { hand_out(json, output, output_len) };
    1
}

/// Another account or profile comes: its settings are not known yet.
///
/// # Safety
///
/// A non-null `session` must be open.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_settings_forget(session: *const ApiSession) {
    // SAFETY: a non-null session is open by the ABI contract.
    if let Some(session) = unsafe { session.as_ref() } {
        session.memory.settings.forget();
    }
}
