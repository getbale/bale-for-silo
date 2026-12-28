//! When Home rests: some time after it asked, and after the last press of a button anywhere in the app.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// How often to look.
pub const LOOKS_EVERY: Duration = Duration::from_millis(500);

/// When a button was pressed last, in milliseconds since the process started; 0: never.
static PRESSED: AtomicU64 = AtomicU64::new(0);

pub fn pressed(now_ms: u64) {
    PRESSED.store(now_ms, Ordering::Relaxed);
}

pub fn last_press() -> u64 {
    PRESSED.load(Ordering::Relaxed)
}

/// Home asked at `since_ms` to hear of it after `after_ms` of rest.
#[derive(Clone, Copy, Debug)]
pub struct Rest {
    pub since_ms: u64,
    pub after_ms: u64,
}

impl Rest {
    pub fn is_reached(self, now_ms: u64, last_press_ms: u64) -> bool {
        now_ms.saturating_sub(self.since_ms.max(last_press_ms)) >= self.after_ms
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_rests_once_nobody_presses_a_button() {
        let rest = Rest {
            since_ms: 10_000,
            after_ms: 3_000,
        };
        assert!(!rest.is_reached(12_999, 0));
        assert!(rest.is_reached(13_000, 0));
        // A press before Home asked doesn't count; one after it does.
        assert!(rest.is_reached(13_000, 9_000));
        assert!(!rest.is_reached(13_000, 10_001));
        assert!(rest.is_reached(15_500, 12_500));
        assert!(!rest.is_reached(12_000, 12_500));
    }
}
