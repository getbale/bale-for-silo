//! When the drawing layer hears where the film is. Its own thread goes on from the last place at the film's rate, so it needs
//! a new one only when that changes (play, pause, buffering, rate, a seek), and about once a second against drift.

pub const DRIFT_INTERVAL_MS: i64 = 1000;

/// What the layer was last told.
#[derive(Default)]
pub struct ClockPush {
    /// At this time of the console, that the film played or not, at this rate.
    told: Option<(i64, bool, f64)>,
}

impl ClockPush {
    /// Whether the layer has to hear it now; it then counts as told.
    pub fn is_due(&mut self, is_playing: bool, rate: f64, now_ms: i64, force: bool) -> bool {
        let is_due = force
            || self.told.is_none_or(|(at, was_playing, old_rate)| {
                // A clock that stands still doesn't drift: only a seek moves it, and that is a push by force.
                let has_drifted = is_playing && now_ms.wrapping_sub(at) >= DRIFT_INTERVAL_MS;
                is_playing != was_playing || rate != old_rate || has_drifted
            });
        if is_due {
            self.told = Some((now_ms, is_playing, rate));
        }
        is_due
    }

    /// A new layer knows no clock yet.
    pub fn reset(&mut self) {
        self.told = None;
    }
}

/// Seconds of the film as the layer's whole milliseconds. A place that is unknown or before the start is 0.
pub fn milliseconds(seconds: f64) -> i64 {
    if !seconds.is_finite() || seconds <= 0.0 {
        return 0;
    }
    ((seconds * 1000.0).round_ties_even() as i64).min(i64::MAX / 2)
}

/// The player's rate, or 1 when it isn't one that goes forward.
pub fn usable_rate(rate: f64) -> f64 {
    if rate.is_finite() && rate > 0.0 {
        rate
    } else {
        1.0
    }
}
