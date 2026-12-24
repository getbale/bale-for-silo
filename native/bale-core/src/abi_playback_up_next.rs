//! Fixed-layout C ABI for Up Next state and successor resolution (`playback_up_next.rs`).

use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::playback_up_next::{
    SeasonChoiceInfo, UpNextEnd, UpNextState, clamp_prompt_seconds, crosses_prompt_point,
    first_in_season, next_in_season, next_season,
};

/// # Safety
/// `episode_numbers` must be valid for `len` reads when `len > 0`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_up_next_next_in_season(
    episode_numbers: *const i64,
    len: usize,
    episode_number: i64,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if len == 0 || episode_numbers.is_null() {
            return -1;
        }
        // SAFETY: `episode_numbers` is non-null and `len` is non-zero (checked above); the caller guarantees `len`
        // elements at `episode_numbers` for this call (# Safety).
        let slice = unsafe { std::slice::from_raw_parts(episode_numbers, len) };
        next_in_season(slice, episode_number)
            .and_then(|i| i32::try_from(i).ok())
            .unwrap_or(-1)
    }))
    .unwrap_or(-1)
}

/// # Safety
/// `episode_numbers` must be valid for `len` reads when `len > 0`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_up_next_first_in_season(
    episode_numbers: *const i64,
    len: usize,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if len == 0 || episode_numbers.is_null() {
            return -1;
        }
        // SAFETY: `episode_numbers` is non-null and `len` is non-zero (checked above); the caller guarantees `len`
        // elements at `episode_numbers` for this call (# Safety).
        let slice = unsafe { std::slice::from_raw_parts(episode_numbers, len) };
        first_in_season(slice)
            .and_then(|i| i32::try_from(i).ok())
            .unwrap_or(-1)
    }))
    .unwrap_or(-1)
}

/// # Safety
/// `seasons` must be valid for `len` reads when `len > 0`; `out_next` must be valid for writes if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_up_next_next_season(
    seasons: *const SeasonChoiceInfo,
    len: usize,
    season: i64,
    out_next: *mut i64,
) -> u8 {
    catch_unwind(AssertUnwindSafe(|| {
        let slice = if len == 0 || seasons.is_null() {
            &[]
        } else {
            // SAFETY: `seasons` is non-null and `len` is non-zero (checked above); the caller guarantees `len` elements
            // at `seasons` for this call (# Safety).
            unsafe { std::slice::from_raw_parts(seasons, len) }
        };
        match next_season(slice, season) {
            Some(next) => {
                // SAFETY: the caller passes `out_next` null or pointing to a writable value no one else touches during
                // this call (# Safety); as_mut() turns null into None.
                if let Some(out) = unsafe { out_next.as_mut() } {
                    *out = next;
                }
                1
            }
            None => 0,
        }
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_up_next_prompt_clamp(seconds: i64) -> i32 {
    catch_unwind(AssertUnwindSafe(|| clamp_prompt_seconds(seconds))).unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_up_next_crosses_prompt_point(
    previous: f64,
    position: f64,
    has_duration: u8,
    duration: f64,
    prompt_seconds: i32,
) -> u8 {
    catch_unwind(AssertUnwindSafe(|| {
        u8::from(crosses_prompt_point(
            previous,
            position,
            (has_duration != 0).then_some(duration),
            prompt_seconds,
        ))
    }))
    .unwrap_or(0)
}

/// # Safety
/// `state` must be valid for writes if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_up_next_state_init(state: *mut UpNextState, auto_play: u8) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `state` null or pointing to a writable value no one else touches during this call
        // (# Safety); as_mut() turns null into None.
        if let Some(s) = unsafe { state.as_mut() } {
            *s = UpNextState::new(auto_play != 0);
        }
    }));
}

/// # Safety
/// `state` must be valid for writes if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_up_next_state_set_auto_play(
    state: *mut UpNextState,
    value: u8,
    now_ms: i64,
    position: f64,
    has_duration: u8,
    duration: f64,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `state` null or pointing to a writable value no one else touches during this call
        // (# Safety); as_mut() turns null into None.
        if let Some(s) = unsafe { state.as_mut() } {
            s.set_auto_play(
                value != 0,
                now_ms,
                position,
                (has_duration != 0).then_some(duration),
            );
        }
    }));
}

/// # Safety
/// `state` must be valid for writes if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_up_next_state_set_enabled(
    state: *mut UpNextState,
    value: u8,
) -> u8 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `state` null or pointing to a writable value no one else touches during this call
        // (# Safety); as_mut() turns null into None.
        let Some(s) = (unsafe { state.as_mut() }) else {
            return 0;
        };
        u8::from(s.set_enabled(value != 0))
    }))
    .unwrap_or(0)
}

/// # Safety
/// `state` must be valid for writes if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_up_next_state_show_now(state: *mut UpNextState) -> u8 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `state` null or pointing to a writable value no one else touches during this call
        // (# Safety); as_mut() turns null into None.
        let Some(s) = (unsafe { state.as_mut() }) else {
            return 0;
        };
        u8::from(s.show_now())
    }))
    .unwrap_or(0)
}

/// # Safety
/// `state` must be valid for writes if non-null.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn bale_core_up_next_state_on_position(
    state: *mut UpNextState,
    previous: f64,
    current: f64,
    has_duration: u8,
    duration: f64,
    has_credits: u8,
    credits_start: f64,
    prompt_seconds: i32,
    seeking: u8,
) -> u8 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `state` null or pointing to a writable value no one else touches during this call
        // (# Safety); as_mut() turns null into None.
        let Some(s) = (unsafe { state.as_mut() }) else {
            return 0;
        };
        u8::from(s.on_position(
            previous,
            current,
            (has_duration != 0).then_some(duration),
            (has_credits != 0).then_some(credits_start),
            prompt_seconds,
            seeking != 0,
        ))
    }))
    .unwrap_or(0)
}

/// # Safety
/// `state` must be valid for writes if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_up_next_state_note_credits(
    state: *mut UpNextState,
    position: f64,
    has_credits: u8,
    credits_start: f64,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `state` null or pointing to a writable value no one else touches during this call
        // (# Safety); as_mut() turns null into None.
        if let Some(s) = unsafe { state.as_mut() } {
            s.note_credits(position, (has_credits != 0).then_some(credits_start));
        }
    }));
}

/// # Safety
/// `state` must be valid for writes if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_up_next_state_note_ended(state: *mut UpNextState) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `state` null or pointing to a writable value no one else touches during this call
        // (# Safety); as_mut() turns null into None.
        if let Some(s) = unsafe { state.as_mut() } {
            s.note_ended();
        }
    }));
}

/// # Safety
/// `state` must be valid for writes if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_up_next_state_on_ended(
    state: *mut UpNextState,
    now_ms: i64,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `state` null or pointing to a writable value no one else touches during this call
        // (# Safety); as_mut() turns null into None.
        let Some(s) = (unsafe { state.as_mut() }) else {
            return UpNextEnd::Leave as i32;
        };
        s.on_ended(now_ms) as i32
    }))
    .unwrap_or(UpNextEnd::Leave as i32)
}

/// # Safety
/// `state` must be valid for writes if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_up_next_state_tick(
    state: *mut UpNextState,
    now_ms: i64,
    position: f64,
    has_duration: u8,
    duration: f64,
) -> u8 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `state` null or pointing to a writable value no one else touches during this call
        // (# Safety); as_mut() turns null into None.
        let Some(s) = (unsafe { state.as_mut() }) else {
            return 0;
        };
        u8::from(s.tick(now_ms, position, (has_duration != 0).then_some(duration)))
    }))
    .unwrap_or(0)
}

/// # Safety
/// `state` must be valid for writes if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_up_next_state_dismiss(state: *mut UpNextState) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `state` null or pointing to a writable value no one else touches during this call
        // (# Safety); as_mut() turns null into None.
        if let Some(s) = unsafe { state.as_mut() } {
            s.dismiss();
        }
    }));
}
