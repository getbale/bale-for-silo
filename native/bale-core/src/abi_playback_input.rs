//! Fixed-layout C ABI for the player's keys (`playback_input.rs`): what a key does, a held trigger's scan and the chapter that
//! a bumper goes to. A scan lives in a `#[repr(C)]` struct that C# owns and passes by pointer; no heap handles, no JSON, and
//! no allocations on a key press or scan tick.

use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::playback_input::{HoldScanState, KeyAction, chapter_target, remote_key_action};

// --- PlaybackHoldScan ---

/// # Safety
/// `state` must be valid for writes if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_hold_scan_init(
    state: *mut HoldScanState,
    delay_ms: i64,
    rate: f64,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `state` null or pointing to a writable value no one else touches during this call
        // (# Safety); as_mut() turns null into None.
        if let Some(s) = unsafe { state.as_mut() } {
            *s = HoldScanState::new(delay_ms, rate);
        }
    }));
}

/// # Safety
/// `state` must be valid for writes if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_hold_scan_press(
    state: *mut HoldScanState,
    forward: u8,
    now_ms: i64,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `state` null or pointing to a writable value no one else touches during this call
        // (# Safety); as_mut() turns null into None.
        if let Some(s) = unsafe { state.as_mut() } {
            s.press(forward != 0, now_ms);
        }
    }));
}

/// # Safety
/// `state` must be valid for writes if non-null; `out_target` must be valid for writes if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_hold_scan_tick(
    state: *mut HoldScanState,
    now_ms: i64,
    origin: f64,
    has_duration: u8,
    duration: f64,
    out_target: *mut f64,
) -> u8 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `state` null or pointing to a writable value no one else touches during this call
        // (# Safety); as_mut() turns null into None.
        let Some(s) = (unsafe { state.as_mut() }) else {
            return 0;
        };
        match s.tick(now_ms, origin, (has_duration != 0).then_some(duration)) {
            Some(target) => {
                if !out_target.is_null() {
                    // SAFETY: `out_target` was checked non-null just above; the caller guarantees it is writable (#
                    // Safety).
                    unsafe { *out_target = target };
                }
                1
            }
            None => 0,
        }
    }))
    .unwrap_or(0)
}

/// # Safety
/// `state` must be valid for writes if non-null; `out_target` must be valid for writes if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_hold_scan_release(
    state: *mut HoldScanState,
    out_target: *mut f64,
) -> u8 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `state` null or pointing to a writable value no one else touches during this call
        // (# Safety); as_mut() turns null into None.
        let Some(s) = (unsafe { state.as_mut() }) else {
            return 0;
        };
        match s.release() {
            Some(target) => {
                if !out_target.is_null() {
                    // SAFETY: `out_target` was checked non-null just above; the caller guarantees it is writable (#
                    // Safety).
                    unsafe { *out_target = target };
                }
                1
            }
            None => 0,
        }
    }))
    .unwrap_or(0)
}

// --- PlaybackRemoteKeys ---

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_remote_key_action(
    key: i32,
    key_down: u8,
    first_down: u8,
    clean_playback: u8,
    modifier: u8,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        remote_key_action(
            key,
            key_down != 0,
            first_down != 0,
            clean_playback != 0,
            modifier != 0,
        ) as i32
    }))
    .unwrap_or(KeyAction::None as i32)
}

// --- PlaybackChapters ---

/// # Safety
/// `starts` must be valid for `starts_len` `f64` elements when `starts_len > 0`; `out_target`
/// must be valid for writes if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_chapters_target(
    starts: *const f64,
    starts_len: usize,
    position: f64,
    forward: u8,
    out_target: *mut f64,
) -> u8 {
    catch_unwind(AssertUnwindSafe(|| {
        let slice = if starts_len == 0 || starts.is_null() {
            &[]
        } else {
            // SAFETY: `starts` is non-null and `starts_len` is non-zero (checked above); the caller guarantees
            // `starts_len` elements at `starts` for this call (# Safety).
            unsafe { std::slice::from_raw_parts(starts, starts_len) }
        };
        match chapter_target(slice, position, forward != 0) {
            Some(target) => {
                if !out_target.is_null() {
                    // SAFETY: `out_target` was checked non-null just above; the caller guarantees it is writable (#
                    // Safety).
                    unsafe { *out_target = target };
                }
                1
            }
            None => 0,
        }
    }))
    .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{align_of, size_of};

    #[test]
    fn abi_struct_layouts_match_csharp() {
        assert_eq!(size_of::<HoldScanState>(), 48);
        assert_eq!(align_of::<HoldScanState>(), 8);
    }

    #[test]
    fn abi_roundtrip_and_null_safety() {
        // SAFETY: test: every state pointer is a reference to a local that outlives the call, and the null cases are
        // passed on purpose, which the functions allow.
        unsafe {
            let mut hold = HoldScanState::new(0, 0.0);
            bale_core_hold_scan_init(&mut hold, 250, 60.0);
            bale_core_hold_scan_press(&mut hold, 1, 1_000);
            let mut target = 0.0;
            assert_eq!(
                bale_core_hold_scan_tick(&mut hold, 1_249, 10.0, 0, 0.0, &mut target),
                0
            );
            assert_eq!(
                bale_core_hold_scan_tick(&mut hold, 1_250, 10.0, 0, 0.0, &mut target),
                1
            );
            assert_eq!(target, 10.0);
            assert_eq!(bale_core_hold_scan_release(&mut hold, &mut target), 1);
            assert_eq!(target, 10.0);
            assert_eq!(
                bale_core_hold_scan_release(std::ptr::null_mut(), &mut target),
                0
            );

            assert_eq!(
                bale_core_remote_key_action(32, 1, 1, 1, 0),
                KeyAction::PlayPause as i32
            );

            let starts = [0.0, 60.0];
            assert_eq!(
                bale_core_chapters_target(starts.as_ptr(), starts.len(), 10.0, 1, &mut target),
                1
            );
            assert_eq!(target, 60.0);
            assert_eq!(
                bale_core_chapters_target(std::ptr::null(), 0, 10.0, 1, &mut target),
                0
            );
        }
    }
}
