//! How fast the film's bytes come.

use bale_core::throughput::{
    PlanThroughputState, SegmentThroughputState, TICKS_PER_MICROSECOND, plan_observe, plan_reset,
    segment_observe, segment_reset,
};

/// No bytes for so long is an outage. HLS waits for each segment to be made.
const SILENT_AFTER: i64 = 4_000;
const SILENT_AFTER_IN_SEGMENTS: i64 = 15_000;

/// The rate of the plan that plays. A film is a source of its own, whose counters begin at 0.
#[derive(Default)]
pub struct Meters {
    pub plan: PlanThroughputState,
    plan_film: Option<u64>,
    pub segments: SegmentThroughputState,
    segments_film: Option<u64>,
    silence_film: Option<u64>,
    silence_bytes: i64,
    last_data_at: Option<i64>,
}

impl Meters {
    pub fn begin_plan(&mut self, now: i64) {
        plan_reset(&mut self.plan);
        segment_reset(&mut self.segments);
        (self.plan_film, self.silence_film) = (None, None);
        self.silence_bytes = 0;
        self.last_data_at = Some(now);
    }

    pub fn observe(&mut self, film: u64, bytes: i64, now: i64) {
        let is_same = self.plan_film.replace(film) == Some(film);
        plan_observe(&mut self.plan, is_same, bytes, now);
    }

    pub fn observe_segments(&mut self, film: u64, bytes: i64, time_us: i64) {
        let is_same = self.segments_film.replace(film) == Some(film);
        let ticks = time_us * TICKS_PER_MICROSECOND;
        segment_observe(&mut self.segments, is_same, bytes, ticks);
    }

    /// True: more has come.
    pub fn hear_data(&mut self, film: u64, bytes: i64, now: i64) -> bool {
        if self.silence_film.replace(film) != Some(film) {
            self.silence_bytes = 0;
        }
        let has_come = bytes > self.silence_bytes;
        self.silence_bytes = bytes;
        if has_come {
            self.last_data_at = Some(now);
        }
        has_come
    }

    pub fn is_silent(&self, now: i64, in_segments: bool) -> bool {
        let limit = if in_segments {
            SILENT_AFTER_IN_SEGMENTS
        } else {
            SILENT_AFTER
        };
        self.last_data_at.is_some_and(|last| now - last >= limit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_film_without_new_bytes_is_silent_after_its_ways_limit() {
        let mut meters = Meters::default();
        meters.begin_plan(0);
        assert!(meters.hear_data(1, 10, 100));
        assert!(!meters.hear_data(1, 10, 3_000));
        for (now, in_segments, is_silent) in [
            (4_099, false, false),
            (4_100, false, true),
            (15_099, true, false),
            (15_100, true, true),
        ] {
            assert_eq!(meters.is_silent(now, in_segments), is_silent, "{now}");
        }
        // Another film's counters begin at zero: its first bytes are news.
        assert!(meters.hear_data(2, 5, 16_000));
        assert!(!meters.is_silent(16_500, false));
    }
}
