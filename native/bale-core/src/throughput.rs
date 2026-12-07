//! Throughput evidence for buffering quality: [`PlanThroughputState`] and [`SegmentThroughputState`].
//!
//! Ported from `src/Bale.Core/Playback/PlanThroughput.cs` and `SegmentThroughput.cs`.
//! Follows silo-apple's `UpstreamReadMeter.swift` and `RelayPlanThroughput` (silo-server
//! buffering-quality design, "Playback samples" and "Slow-link evidence").

use crate::dotnet::dotnet_min;

pub const MIN_KBPS: i32 = 100;
pub const MAX_KBPS: i32 = 1_000_000;
/// Less receiving time than this measures nothing (a short burst reads well above the link).
pub const MIN_RECEIVING_MS: f64 = 1_000.0;
/// A window closes at the first call this long after it opened (Apple's once-a-second tick).
pub const PLAN_WINDOW_MS: i64 = 1_000;
/// A window longer than this stays out of the rate (Apple's `maxTickIntervalMs`).
pub const PLAN_MAX_WINDOW_MS: i64 = 3_000;
/// .NET `TimeSpan.TicksPerMicrosecond`.
pub const TICKS_PER_MICROSECOND: i64 = 10;

/// Fixed-layout state for `PlanThroughput` (owned by the C# wrapper).
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct PlanThroughputState {
    pub last_bytes: i64,
    pub window_start_ms: i64,
    pub window_bytes: i64,
    pub bytes: i64,
    pub ms: i64,
    pub window_open: u8,
    pub _pad: [u8; 7],
}

/// Fixed-layout state for `SegmentThroughput` (owned by the C# wrapper).
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct SegmentThroughputState {
    pub last_bytes: i64,
    pub last_us: i64,
    pub bytes: i64,
    pub us: i64,
}

fn open_window(state: &mut PlanThroughputState, downloaded_bytes: i64, now_ms: i64) {
    state.last_bytes = downloaded_bytes;
    state.window_open = 1;
    state.window_start_ms = now_ms;
    state.window_bytes = 0;
}

pub fn plan_reset(state: &mut PlanThroughputState) {
    *state = PlanThroughputState::default();
}

pub fn plan_observe(
    state: &mut PlanThroughputState,
    same_source: bool,
    downloaded_bytes: i64,
    now_ms: i64,
) {
    if state.window_open == 0 {
        // First call of the plan, or after a gap: a baseline that opens the next window.
        open_window(state, downloaded_bytes, now_ms);
        return;
    }
    if now_ms < state.window_start_ms {
        // The clock went back: the window's length is unknown.
        open_window(state, downloaded_bytes, now_ms);
        return;
    }
    if !same_source {
        // A new mount inside the window: its counters began at zero with it.
        state.last_bytes = 0;
    }
    if downloaded_bytes < state.last_bytes {
        // Counters never go back; a reused stream object does. Start again from here.
        state.last_bytes = downloaded_bytes;
    } else {
        state.window_bytes = state
            .window_bytes
            .wrapping_add(downloaded_bytes.wrapping_sub(state.last_bytes));
        state.last_bytes = downloaded_bytes;
    }

    let elapsed = now_ms.wrapping_sub(state.window_start_ms);
    if elapsed < PLAN_WINDOW_MS {
        return;
    }
    if elapsed <= PLAN_MAX_WINDOW_MS && state.window_bytes > 0 {
        state.bytes = state.bytes.wrapping_add(state.window_bytes);
        state.ms = state.ms.wrapping_add(elapsed);
    }
    // Back to back: the next window opens where this one closed.
    state.window_start_ms = now_ms;
    state.window_bytes = 0;
}

pub fn plan_kbps(state: &PlanThroughputState) -> Option<i32> {
    if (state.ms as f64) < MIN_RECEIVING_MS || state.bytes <= 0 {
        return None;
    }
    let kbps = (state.bytes as f64) * 8.0 / (state.ms as f64);
    if !kbps.is_finite() || kbps < (MIN_KBPS as f64) {
        return None;
    }
    Some(dotnet_min(MAX_KBPS as f64, kbps.floor()) as i32)
}

pub fn segment_reset(state: &mut SegmentThroughputState) {
    state.bytes = 0;
    state.us = 0;
}

pub fn segment_observe(
    state: &mut SegmentThroughputState,
    same_source: bool,
    transfer_bytes: i64,
    transfer_time_ticks: i64,
) {
    let us = transfer_time_ticks / TICKS_PER_MICROSECOND;
    if !same_source {
        // A new mount: its counters began at zero with it.
        state.last_bytes = 0;
        state.last_us = 0;
    }
    if transfer_bytes >= state.last_bytes && us >= state.last_us {
        state.bytes = state
            .bytes
            .wrapping_add(transfer_bytes.wrapping_sub(state.last_bytes));
        state.us = state.us.wrapping_add(us.wrapping_sub(state.last_us));
    }
    // Counters never go back; a reused stream object does. Start again from here.
    state.last_bytes = transfer_bytes;
    state.last_us = us;
}

pub fn segment_kbps(state: &SegmentThroughputState) -> Option<i32> {
    if (state.us as f64) < MIN_RECEIVING_MS * 1_000.0 || state.bytes <= 0 {
        return None;
    }
    let kbps = (state.bytes as f64) * 8_000.0 / (state.us as f64);
    if !kbps.is_finite() || kbps < (MIN_KBPS as f64) {
        return None;
    }
    Some(dotnet_min(MAX_KBPS as f64, kbps.floor()) as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_window_closes_and_measures_kbps() {
        let mut s = PlanThroughputState::default();
        plan_observe(&mut s, false, 100_000, 1_000);
        assert_eq!(plan_kbps(&s), None);
        plan_observe(&mut s, true, 600_000, 1_500);
        assert_eq!(plan_kbps(&s), None);
        plan_observe(&mut s, true, 1_100_000, 2_000);
        assert_eq!(s.bytes, 1_000_000);
        assert_eq!(s.ms, 1_000);
        assert_eq!(plan_kbps(&s), Some(8_000));
    }

    #[test]
    fn plan_drops_overlong_window_and_backward_clock() {
        let mut s = PlanThroughputState::default();
        plan_observe(&mut s, false, 0, 1_000);
        plan_observe(&mut s, true, 500_000, 5_000); // 4000 ms > 3000 ms
        assert_eq!(s.bytes, 0);
        assert_eq!(plan_kbps(&s), None);
        plan_observe(&mut s, true, 1_000_000, 4_000); // clock went back
        assert_eq!(s.window_start_ms, 4_000);
        assert_eq!(s.bytes, 0);
    }

    #[test]
    fn segment_reset_keeps_stream_baseline() {
        let mut s = SegmentThroughputState::default();
        segment_observe(&mut s, false, 1_000_000, 1_000_000 * TICKS_PER_MICROSECOND);
        assert_eq!(segment_kbps(&s), Some(8_000));
        segment_reset(&mut s);
        assert_eq!(s.bytes, 0);
        assert_eq!(s.us, 0);
        assert_eq!(segment_kbps(&s), None);
        // Same stream continues from its previous baseline.
        segment_observe(&mut s, true, 1_500_000, 2_000_000 * TICKS_PER_MICROSECOND);
        assert_eq!(s.bytes, 500_000);
        assert_eq!(s.us, 1_000_000);
        assert_eq!(segment_kbps(&s), Some(4_000));
    }
}
