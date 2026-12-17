//! Fixed-layout C ABI for closed caption channel state (`playback_closed_captions.rs`).

use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::playback_closed_captions::{
    ClosedCaptionsState, channel_of, is_channel, taps, track_index_of,
};

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_cc_is_channel(channel: u32) -> u8 {
    catch_unwind(AssertUnwindSafe(|| u8::from(is_channel(channel)))).unwrap_or(0)
}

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
/// `video_codec` must be valid for `len` reads when `len > 0`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_cc_taps(
    use_ffmpeg: u8,
    video_codec: *const u8,
    len: usize,
) -> u8 {
    catch_unwind(AssertUnwindSafe(|| {
        let bytes = if len == 0 || video_codec.is_null() {
            &[]
        } else {
            // SAFETY: `video_codec` is non-null and `len` is non-zero (checked above); the caller guarantees `len`
            // elements at `video_codec` for this call (# Safety).
            unsafe { std::slice::from_raw_parts(video_codec, len) }
        };
        u8::from(taps(use_ffmpeg != 0, bytes))
    }))
    .unwrap_or(0)
}

/// # Safety
/// `state` must be valid for writes if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_cc_state_init(state: *mut ClosedCaptionsState) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `state` null or pointing to a writable value no one else touches during this call
        // (# Safety); as_mut() turns null into None.
        if let Some(s) = unsafe { state.as_mut() } {
            *s = ClosedCaptionsState::new();
        }
    }));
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
pub unsafe extern "C" fn bale_core_cc_state_offers(
    state: *const ClosedCaptionsState,
    channel: u32,
) -> u8 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `state` null or pointing to a readable value for the length of this call (#
        // Safety); as_ref() turns null into None.
        u8::from(unsafe { state.as_ref() }.is_some_and(|s| s.offers(channel)))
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

/// # Safety
/// `state` must be valid for writes if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_cc_state_observe(
    state: *mut ClosedCaptionsState,
    seen: u32,
) -> u32 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `state` null or pointing to a writable value no one else touches during this call
        // (# Safety); as_mut() turns null into None.
        unsafe { state.as_mut() }.map_or(0, |s| s.observe(seen))
    }))
    .unwrap_or(0)
}

/// # Safety
/// `state` and `out_needs_off` must be valid for writes if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_cc_state_pick(
    state: *mut ClosedCaptionsState,
    channel: u32,
    server_subtitle_shows: u8,
    out_needs_off: *mut u8,
) -> u8 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `state` null or pointing to a writable value no one else touches during this call
        // (# Safety); as_mut() turns null into None.
        let Some(s) = (unsafe { state.as_mut() }) else {
            return 0;
        };
        match s.pick(channel, server_subtitle_shows != 0) {
            Some(needs_off) => {
                // SAFETY: the caller passes `out_needs_off` null or pointing to a writable value no one else touches
                // during this call (# Safety); as_mut() turns null into None.
                if let Some(out) = unsafe { out_needs_off.as_mut() } {
                    *out = u8::from(needs_off);
                }
                1
            }
            None => 0,
        }
    }))
    .unwrap_or(0)
}

/// # Safety
/// `state` and `out_detach` must be valid for writes if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_cc_state_pick_track(
    state: *mut ClosedCaptionsState,
    index: i32,
    out_detach: *mut u8,
) -> u8 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `state` null or pointing to a writable value no one else touches during this call
        // (# Safety); as_mut() turns null into None.
        let Some(s) = (unsafe { state.as_mut() }) else {
            return 0;
        };
        match s.pick_track(index) {
            Some(detach) => {
                // SAFETY: the caller passes `out_detach` null or pointing to a writable value no one else touches
                // during this call (# Safety); as_mut() turns null into None.
                if let Some(out) = unsafe { out_detach.as_mut() } {
                    *out = u8::from(detach);
                }
                1
            }
            None => 0,
        }
    }))
    .unwrap_or(0)
}

/// # Safety
/// `state` must be valid for writes if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_cc_state_plan_plays(
    state: *mut ClosedCaptionsState,
    server_subtitle_shows: u8,
) -> u8 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `state` null or pointing to a writable value no one else touches during this call
        // (# Safety); as_mut() turns null into None.
        let Some(s) = (unsafe { state.as_mut() }) else {
            return 0;
        };
        u8::from(s.plan_plays(server_subtitle_shows != 0))
    }))
    .unwrap_or(0)
}
