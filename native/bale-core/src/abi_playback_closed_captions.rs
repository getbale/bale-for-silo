//! What the player's menus (C#) ask of the closed captions: which rows there are, and what they are called. Everything
//! else about them is `player_subtitles/captions.rs`.

use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::playback_closed_captions::{ClosedCaptionsState, channel_of, track_index_of};

/// # Safety
/// `out_index` must be valid for writes if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_cc_track_index_of(channel: u32, out_index: *mut i32) -> u8 {
    catch_unwind(AssertUnwindSafe(|| match track_index_of(channel) {
        Some(idx) => {
            // SAFETY: the caller passes `out_index` null or pointing to a writable value no one else touches during
            // this call (# Safety); as_mut() turns null into None.
            if let Some(out) = unsafe { out_index.as_mut() } {
                *out = idx;
            }
            1
        }
        None => 0,
    }))
    .unwrap_or(0)
}

/// # Safety
/// `out_channel` must be valid for writes if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_cc_channel_of(track_index: i32, out_channel: *mut u32) -> u8 {
    catch_unwind(AssertUnwindSafe(|| match channel_of(track_index) {
        Some(ch) => {
            // SAFETY: the caller passes `out_channel` null or pointing to a writable value no one else touches during
            // this call (# Safety); as_mut() turns null into None.
            if let Some(out) = unsafe { out_channel.as_mut() } {
                *out = ch;
            }
            1
        }
        None => 0,
    }))
    .unwrap_or(0)
}

/// # Safety
/// `state` must be valid for reads if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_cc_state_listed(state: *const ClosedCaptionsState) -> u32 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `state` null or pointing to a readable value for the length of this call (#
        // Safety); as_ref() turns null into None.
        unsafe { state.as_ref() }.map_or(0, ClosedCaptionsState::listed)
    }))
    .unwrap_or(0)
}

/// # Safety
/// `state` must be valid for reads if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_cc_state_uses_short_title(
    state: *const ClosedCaptionsState,
    channel: u32,
) -> u8 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `state` null or pointing to a readable value for the length of this call (#
        // Safety); as_ref() turns null into None.
        u8::from(unsafe { state.as_ref() }.is_some_and(|s| s.uses_short_title(channel)))
    }))
    .unwrap_or(0)
}
