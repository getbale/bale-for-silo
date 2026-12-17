//! Fixed-layout C ABI for playback remote/hold-key input state (`playback_input.rs`).
//!
//! The small state machines (`ControlsState`, `ScrubState`, `HoldScanState`, `TransportDedupState`)
//! live in `#[repr(C)]` structs owned by the C# wrapper classes and passed by pointer; no heap
//! handles, no JSON, and no per-call allocations on key press or scan tick.

use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::playback_input::{
    ControlsState, HoldScanState, KeyAction, ScrubState, TransportDedupState, chapter_target,
    remote_key_action,
};

// --- PlaybackControlsState ---

/// # Safety
/// `state` must be valid for writes if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_controls_state_init(
    state: *mut ControlsState,
    hide_after_ms: i64,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `state` null or pointing to a writable value no one else touches during this call
        // (# Safety); as_mut() turns null into None.
        if let Some(s) = unsafe { state.as_mut() } {
            *s = ControlsState::new(hide_after_ms);
        }
    }));
}

/// # Safety
/// `state` must be valid for writes if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_controls_state_show(state: *mut ControlsState, now_ms: i64) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `state` null or pointing to a writable value no one else touches during this call
        // (# Safety); as_mut() turns null into None.
        if let Some(s) = unsafe { state.as_mut() } {
            s.show(now_ms);
        }
    }));
}

/// # Safety
/// `state` must be valid for writes if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_controls_state_input(state: *mut ControlsState, now_ms: i64) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `state` null or pointing to a writable value no one else touches during this call
        // (# Safety); as_mut() turns null into None.
        if let Some(s) = unsafe { state.as_mut() } {
            s.input(now_ms);
        }
    }));
}

/// # Safety
/// `state` must be valid for writes if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_controls_state_hide(state: *mut ControlsState) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `state` null or pointing to a writable value no one else touches during this call
        // (# Safety); as_mut() turns null into None.
        if let Some(s) = unsafe { state.as_mut() } {
            s.hide();
        }
    }));
}

/// # Safety
/// `state` must be valid for reads if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_controls_state_should_hide(
    state: *const ControlsState,
    now_ms: i64,
    scrubbing: u8,
) -> u8 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `state` null or pointing to a readable value for the length of this call (#
        // Safety); as_ref() turns null into None.
        let Some(s) = (unsafe { state.as_ref() }) else {
            return 0;
        };
        u8::from(s.should_hide(now_ms, scrubbing != 0))
    }))
    .unwrap_or(0)
}

// --- PlaybackScrub ---

/// # Safety
/// `state` must be valid for writes if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_scrub_init(state: *mut ScrubState) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `state` null or pointing to a writable value no one else touches during this call
        // (# Safety); as_mut() turns null into None.
        if let Some(s) = unsafe { state.as_mut() } {
            *s = ScrubState::new();
        }
    }));
}

/// # Safety
/// `state` must be valid for writes if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_scrub_nudge(
    state: *mut ScrubState,
    position: f64,
    has_duration: u8,
    duration: f64,
    forward: u8,
) -> f64 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `state` null or pointing to a writable value no one else touches during this call
        // (# Safety); as_mut() turns null into None.
        let Some(s) = (unsafe { state.as_mut() }) else {
            return 0.0;
        };
        s.nudge(
            position,
            (has_duration != 0).then_some(duration),
            forward != 0,
        )
    }))
    .unwrap_or(0.0)
}

/// # Safety
/// `state` must be valid for writes if non-null; `out_target` must be valid for writes if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_scrub_commit(
    state: *mut ScrubState,
    out_target: *mut f64,
) -> u8 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `state` null or pointing to a writable value no one else touches during this call
        // (# Safety); as_mut() turns null into None.
        let Some(s) = (unsafe { state.as_mut() }) else {
            return 0;
        };
        match s.commit() {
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
/// `state` must be valid for writes if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_scrub_cancel(state: *mut ScrubState) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `state` null or pointing to a writable value no one else touches during this call
        // (# Safety); as_mut() turns null into None.
        if let Some(s) = unsafe { state.as_mut() } {
            s.cancel();
        }
    }));
}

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

// --- PlaybackTransportDedup ---

/// # Safety
/// `state` must be valid for writes if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_transport_dedup_init(
    state: *mut TransportDedupState,
    window_ms: i64,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `state` null or pointing to a writable value no one else touches during this call
        // (# Safety); as_mut() turns null into None.
        if let Some(s) = unsafe { state.as_mut() } {
            *s = TransportDedupState::new(window_ms);
        }
    }));
}

/// # Safety
/// `state` must be valid for writes if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_transport_dedup_accept_key(
    state: *mut TransportDedupState,
    now_ms: i64,
) -> u8 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `state` null or pointing to a writable value no one else touches during this call
        // (# Safety); as_mut() turns null into None.
        let Some(s) = (unsafe { state.as_mut() }) else {
            return 0;
        };
        u8::from(s.accept_key(now_ms))
    }))
    .unwrap_or(0)
}

/// # Safety
/// `state` must be valid for writes if non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_transport_dedup_accept_system(
    state: *mut TransportDedupState,
    now_ms: i64,
) -> u8 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller passes `state` null or pointing to a writable value no one else touches during this call
        // (# Safety); as_mut() turns null into None.
        let Some(s) = (unsafe { state.as_mut() }) else {
            return 0;
        };
        u8::from(s.accept_system(now_ms))
    }))
    .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{align_of, size_of};

    #[test]
    fn abi_struct_layouts_match_csharp() {
        assert_eq!(size_of::<ControlsState>(), 24);
        assert_eq!(align_of::<ControlsState>(), 8);
        assert_eq!(size_of::<ScrubState>(), 16);
        assert_eq!(align_of::<ScrubState>(), 8);
        assert_eq!(size_of::<HoldScanState>(), 48);
        assert_eq!(align_of::<HoldScanState>(), 8);
        assert_eq!(size_of::<TransportDedupState>(), 24);
        assert_eq!(align_of::<TransportDedupState>(), 8);
    }

    #[test]
    fn abi_roundtrip_and_null_safety() {
        // SAFETY: test: every state pointer is a reference to a local that outlives the call, and the null cases are
        // passed on purpose, which the functions allow.
        unsafe {
            let mut controls = ControlsState::new(0);
            bale_core_controls_state_init(&mut controls, 5_000);
            bale_core_controls_state_show(&mut controls, 100);
            assert_eq!(bale_core_controls_state_should_hide(&controls, 5_100, 0), 1);
            bale_core_controls_state_hide(&mut controls);
            assert_eq!(controls.visible, 0);
            assert_eq!(
                bale_core_controls_state_should_hide(std::ptr::null(), 0, 0),
                0
            );

            let mut scrub = ScrubState::default();
            bale_core_scrub_init(&mut scrub);
            let nudged = bale_core_scrub_nudge(&mut scrub, 15.0, 1, 100.0, 1);
            assert_eq!(nudged, 25.0);
            let mut committed = 0.0;
            assert_eq!(bale_core_scrub_commit(&mut scrub, &mut committed), 1);
            assert_eq!(committed, 25.0);
            assert_eq!(
                bale_core_scrub_commit(std::ptr::null_mut(), &mut committed),
                0
            );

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

            let mut dedup = TransportDedupState::new(0);
            bale_core_transport_dedup_init(&mut dedup, 500);
            assert_eq!(bale_core_transport_dedup_accept_key(&mut dedup, 1_000), 1);
            assert_eq!(
                bale_core_transport_dedup_accept_system(&mut dedup, 1_200),
                0
            );
            assert_eq!(
                bale_core_transport_dedup_accept_key(std::ptr::null_mut(), 1_000),
                0
            );
        }
    }
}
