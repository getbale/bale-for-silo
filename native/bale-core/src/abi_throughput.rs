//! Allocation-free C ABI for throughput evidence (`PlanThroughput` and `SegmentThroughput`).
//! Mirrors `BaleCoreThroughput.cs`.

#![allow(clippy::missing_safety_doc)]

use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::throughput;
pub use crate::throughput::{PlanThroughputState, SegmentThroughputState};

#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct ThroughputKbpsResult {
    pub kbps: i32,
    pub has_value: u8,
    pub _pad: [u8; 3],
}

impl From<Option<i32>> for ThroughputKbpsResult {
    fn from(value: Option<i32>) -> Self {
        Self {
            kbps: value.unwrap_or(0),
            has_value: u8::from(value.is_some()),
            _pad: [0; 3],
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_throughput_abi_version() -> u32 {
    1
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_plan_throughput_reset(state: *mut PlanThroughputState) {
    if state.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: caller passes a valid non-null pointer to `PlanThroughputState`.
        throughput::plan_reset(unsafe { &mut *state });
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_plan_throughput_observe(
    state: *mut PlanThroughputState,
    same_source: u8,
    downloaded_bytes: i64,
    now_ms: i64,
) {
    if state.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: caller passes a valid non-null pointer to `PlanThroughputState`.
        throughput::plan_observe(
            unsafe { &mut *state },
            same_source != 0,
            downloaded_bytes,
            now_ms,
        );
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_plan_throughput_kbps(
    state: *const PlanThroughputState,
) -> ThroughputKbpsResult {
    if state.is_null() {
        return ThroughputKbpsResult::default();
    }
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: caller passes a valid non-null pointer to `PlanThroughputState`.
        throughput::plan_kbps(unsafe { &*state }).into()
    }))
    .unwrap_or_default()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_segment_throughput_reset(state: *mut SegmentThroughputState) {
    if state.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: caller passes a valid non-null pointer to `SegmentThroughputState`.
        throughput::segment_reset(unsafe { &mut *state });
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_segment_throughput_observe(
    state: *mut SegmentThroughputState,
    same_source: u8,
    transfer_bytes: i64,
    transfer_time_ticks: i64,
) {
    if state.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: caller passes a valid non-null pointer to `SegmentThroughputState`.
        throughput::segment_observe(
            unsafe { &mut *state },
            same_source != 0,
            transfer_bytes,
            transfer_time_ticks,
        );
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_segment_throughput_kbps(
    state: *const SegmentThroughputState,
) -> ThroughputKbpsResult {
    if state.is_null() {
        return ThroughputKbpsResult::default();
    }
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: caller passes a valid non-null pointer to `SegmentThroughputState`.
        throughput::segment_kbps(unsafe { &*state }).into()
    }))
    .unwrap_or_default()
}
