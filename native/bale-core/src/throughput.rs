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
///
/// Design, kept from the C# it was ported from:
///
/// One plan's media throughput, the `plan_summary` `throughput_kbps` and a lowering's
/// `observed_throughput_kbps` (silo-server buffering-quality design, "Playback samples"). The server keeps the highest
/// sample per device and connection and takes one at or above the target as proof the link carries it, so this must
/// never read high.
///
/// It follows silo-apple's `UpstreamReadMeter.swift`, which the spec names: the transports' cumulative body-byte count
/// is taken in windows of about a second, and a window that saw any bytes counts as receiving for its whole length. The
/// rate is therefore a lower bound: a reader that filled its buffer in part of a second and then parked reads low, never
/// high. Bale's range transports fetch 1 MiB blocks, and each on a warm connection arrives at burst rate, which the spec
/// warns reads up to twice the sustained link; timing only the reads themselves (the transports' `DownloadTime`,
/// still used by the HUD) overstated it for exactly that reason.
///
/// The page calls `Observe` on every UI tick (100 ms) and on state changes, so calls are gathered into
/// windows: one closes at the first call at least `WindowMs` after it opened and is charged its whole elapsed
/// time, so a second's bytes are never charged to a fraction of one (Apple charges each tick at least its nominal
/// interval). A window longer than `MaxWindowMs` (a held-up UI thread, a suspension) says nothing about how
/// long its bytes took and stays out, as Apple's `maxTickIntervalMs`. A window still open does not count.
///
/// A new mount (seek remount, reconnect) brings a new stream whose counters start at zero: inside an open window its bytes
/// from zero join that window, which keeps running, since the mount opened after the window's last call and its bytes
/// arrived within the window's time. The first stream seen with no window open (the first call after
/// `Reset`, which the page calls at adoption, before the plan's mount has read much) is only a baseline: its
/// earlier bytes took an unknown time, and Apple likewise drops a new reader's first total. Counters that go back on the
/// same stream (a reused stream object) become the new baseline; the open window keeps what it had.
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
///
/// Design, kept from the C# it was ported from:
///
/// On HLS, the rate the playing plan's segments arrived at while they were arriving: the buffering controller's evidence
/// of a slow link there, and the figure a lowering sends as `observed_throughput_kbps` (silo-server buffering-quality
/// design, "Slow-link evidence"; silo-apple 3709c5fb `RelayPlanThroughput`, which takes the same share of
/// AetherEngine's relay timing). Never a `plan_summary` `throughput_kbps` sample: Apple sends none on server
/// HLS either, and the server keeps the highest sample as proof of what the link carries.
///
/// `PlanThroughput`'s one-second windows read HLS wrong: a Silo transcode answers a segment only once its
/// encoder has written all of it, so a slow encoder looks like a slow link to any clock that runs while the request
/// waits. The Rust reader instead times each segment body inside its reads (`MediaProgressiveStream.BodyTransfer`):
/// a body's first read, which waited for the server, the time between bodies and a pause on its full buffer never count,
/// and a body that received for under a second counts nothing. This takes the plan's share of those running totals. It
/// holds no clock and performs no I/O.
///
/// Each mount brings its own stream, counting from zero (a seek remount, a reconnect, the replacement a replan mounts),
/// and all of a new stream's totals are the plan's. The stream that was playing when `Reset` started a new
/// plan is only a baseline: what it counted so far was the old plan's, as Apple ties the relay's totals to the load that
/// counted them. Totals that go back on the same stream object become the new baseline.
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
