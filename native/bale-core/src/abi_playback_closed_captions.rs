//! The number that the subtitle menu gives a channel of the closed captions, for the debug server's command. Everything else
//! about them is `player_subtitles/captions.rs`.

use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::playback_closed_captions::track_index_of;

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
