//! Allocation-free C ABI for PGS subtitle window range and refresh scheduling.
//! Mirrors `BaleCorePgsSchedule.cs`.

use std::panic::catch_unwind;

use crate::pgs_schedule::{self as pgs, PgsRange};

#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct PgsRangeValue {
    pub start: f64,
    pub end: f64,
}

impl From<PgsRange> for PgsRangeValue {
    fn from(value: PgsRange) -> Self {
        Self {
            start: value.start,
            end: value.end,
        }
    }
}

#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct PgsOptionalRange {
    pub start: f64,
    pub end: f64,
    pub has_value: u8,
    pub _pad: [u8; 7],
}

impl From<PgsOptionalRange> for Option<PgsRange> {
    fn from(value: PgsOptionalRange) -> Self {
        (value.has_value != 0).then_some(PgsRange {
            start: value.start,
            end: value.end,
        })
    }
}

#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct PgsRefreshPlanResult {
    pub fetch_start: f64,
    pub fetch_end: f64,
    pub cancel_loading: u8,
    pub clear_loaded: u8,
    pub start_fetch: u8,
    pub _pad: [u8; 5],
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_pgs_abi_version() -> u32 {
    1
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_pgs_range_at(source_seconds: f64) -> PgsRangeValue {
    catch_unwind(|| pgs::range_at(source_seconds).into()).unwrap_or_default()
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_pgs_range_contains(start: f64, end: f64, source_seconds: f64) -> u8 {
    catch_unwind(|| u8::from(pgs::range_contains(PgsRange { start, end }, source_seconds)))
        .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_pgs_range_needs_refresh(
    start: f64,
    end: f64,
    source_seconds: f64,
    duration: f64,
    has_duration: u8,
) -> u8 {
    catch_unwind(|| {
        let dur = (has_duration != 0).then_some(duration);
        u8::from(pgs::range_needs_refresh(
            PgsRange { start, end },
            source_seconds,
            dur,
        ))
    })
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_pgs_plan_refresh(
    source_seconds: f64,
    duration: f64,
    has_duration: u8,
    loaded: PgsOptionalRange,
    loading: PgsOptionalRange,
    now_ms: i64,
    retry_after_ms: i64,
) -> PgsRefreshPlanResult {
    catch_unwind(|| {
        let dur = (has_duration != 0).then_some(duration);
        let plan = pgs::plan_refresh(
            source_seconds,
            dur,
            loaded.into(),
            loading.into(),
            now_ms,
            retry_after_ms,
        );
        PgsRefreshPlanResult {
            fetch_start: plan.fetch_range.start,
            fetch_end: plan.fetch_range.end,
            cancel_loading: u8::from(plan.cancel_loading),
            clear_loaded: u8::from(plan.clear_loaded),
            start_fetch: u8::from(plan.start_fetch),
            _pad: [0; 5],
        }
    })
    .unwrap_or_default()
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_pgs_video_dimension(size: i64, has_size: u8) -> u32 {
    catch_unwind(|| pgs::video_dimension((has_size != 0).then_some(size))).unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_pgs_retry_after_ms(now_ms: i64) -> i64 {
    catch_unwind(|| pgs::retry_after_ms(now_ms)).unwrap_or(0)
}
