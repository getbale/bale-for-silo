//! What the system said of the app's memory since the program began.

use std::sync::{Mutex, PoisonError};

use crate::debug_server::memory::{AppMemory, mib};

#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Up,
    Down,
    Limit,
}

impl Kind {
    pub fn of_level(is_up: bool) -> Self {
        if is_up { Self::Up } else { Self::Down }
    }
}

#[derive(Default)]
pub struct EventLog(Mutex<Events>);

#[derive(Default)]
struct Events {
    counts: [u32; 3],
    last: Option<(String, u64)>,
}

impl EventLog {
    pub fn add(&self, kind: Kind, detail: &str, now_ms: u64) {
        let mut events = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        events.counts[kind as usize] += 1;
        events.last = Some((detail.to_owned(), now_ms));
    }

    pub fn limits_and_rises(&self) -> (u32, u32) {
        let events = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let of = |kind| events.counts[kind as usize];
        (of(Kind::Limit), of(Kind::Up))
    }

    pub fn describe(&self, now_ms: u64) -> String {
        let events = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let [up, down, limit] = events.counts;
        let counts = format!("increased={up} decreased={down} limit-changing={limit}");
        match &events.last {
            None => counts,
            Some((detail, at)) => {
                let ago = now_ms.saturating_sub(*at) / 1000;
                format!("{counts} · last: {detail}, {ago} s ago")
            }
        }
    }
}

pub fn level(is_up: bool, memory: &AppMemory, held: u64) -> String {
    let way = if is_up { "increased" } else { "decreased" };
    format!(
        "usage {way} to {} at {} of {} (pressure {}, without it {})",
        memory.level_name(),
        mib(memory.usage),
        mib(memory.limit),
        mib(held),
        mib(memory.usage.saturating_sub(held))
    )
}

pub fn limit(from: u64, to: u64, memory: &AppMemory, held: u64) -> String {
    format!(
        "limit changing {} -> {} at {}, level {} (pressure {})",
        mib(from),
        mib(to),
        mib(memory.usage),
        memory.level_name(),
        mib(held)
    )
}

#[cfg(test)]
mod tests {
    use super::super::MIB;
    use super::*;

    #[test]
    fn each_kind_is_counted_and_the_last_has_an_age() {
        let log = EventLog::default();
        let none = "increased=0 decreased=0 limit-changing=0";
        assert_eq!(log.describe(1_000), none);
        log.add(Kind::Up, "usage increased to Medium", 10_000);
        log.add(Kind::Up, "usage increased to High", 20_000);
        log.add(Kind::Down, "usage decreased to Medium", 30_000);
        log.add(Kind::Limit, "limit changing", 40_000);
        assert_eq!(
            log.describe(42_999),
            "increased=2 decreased=1 limit-changing=1 · last: limit changing, 2 s ago"
        );
        // Read before the event, and said after it.
        assert!(log.describe(39_000).ends_with("limit changing, 0 s ago"));
    }

    #[test]
    fn an_event_says_what_the_app_has_of_its_own() {
        let limit_now = 3328 * MIB;
        let high = AppMemory {
            level: 2,
            ..AppMemory::of(3100 * MIB, limit_now)
        };
        assert_eq!(
            level(true, &high, 2600 * MIB),
            "usage increased to High at 3100.0 MiB of 3328.0 MiB (pressure 2600.0 MiB, without it 500.0 MiB)"
        );
        let medium = AppMemory {
            level: 1,
            ..AppMemory::of(3000 * MIB + MIB / 2, limit_now)
        };
        assert_eq!(
            level(false, &medium, 2600 * MIB),
            "usage decreased to Medium at 3000.5 MiB of 3328.0 MiB (pressure 2600.0 MiB, without it 400.5 MiB)"
        );
        assert_eq!(
            limit(
                limit_now,
                256 * MIB,
                &AppMemory::of(470 * MIB, limit_now),
                0
            ),
            "limit changing 3328.0 MiB -> 256.0 MiB at 470.0 MiB, level Low (pressure 0.0 MiB)"
        );
    }
}
