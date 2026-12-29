//! The debug server's way into the player that is open. Only in test builds (`debug-probes`).

use bale_app::player_host::debug::HostSettings;
use serde::de::DeserializeOwned;

use super::super::{E_HANDLE, E_INVALIDARG, OK, S_FALSE, text};
use super::with;

/// 0 puts the pane of figures up or away (S_FALSE: it is up), 1 scrolls it by `value`.
#[unsafe(no_mangle)]
pub extern "C" fn bale_player_debug_do(player: u64, action: u32, value: f64) -> i32 {
    match action {
        0 => {
            let toggled = with(player, |visit| {
                visit.at_once(|visit| visit.toggle_pane()).flatten()
            });
            match toggled.flatten() {
                Some(true) => S_FALSE,
                Some(false) => OK,
                None => E_HANDLE,
            }
        }
        1 => with(player, |visit| visit.scroll_pane(value)).map_or(E_HANDLE, |()| OK),
        _ => E_INVALIDARG,
    }
}

/// # Safety
/// `json` points to `length` bytes.
unsafe fn parsed<T: DeserializeOwned>(json: *const u8, length: usize) -> Option<T> {
    // SAFETY: the caller's promise.
    let json = unsafe { text(json, length) }?;
    serde_json::from_str(json).ok()
}

/// The host's own switches ([`HostSettings`]), from inside `Ask::DebugSettings`.
///
/// # Safety
/// `json` points to `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_player_debug_settings(
    player: u64,
    json: *const u8,
    length: usize,
) -> i32 {
    // SAFETY: the caller's promise.
    let Some(settings) = (unsafe { parsed::<HostSettings>(json, length) }) else {
        return E_INVALIDARG;
    };
    with(player, |visit| visit.attempts.hear_settings(settings)).map_or(E_HANDLE, |()| OK)
}
