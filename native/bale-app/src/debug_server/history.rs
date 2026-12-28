//! What happened of late: pages, keys, focus, commands and the player's steps (`navlog`). In memory only, and bounded. Who adds to it
//! gives ids and names ([`super::ids::identity`]), never a text from the screen or a raw request.

use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, PoisonError};

use bale_core::app_log::Moment;

pub const KEEPS: usize = 200;

#[derive(Default)]
pub struct History {
    entries: Mutex<VecDeque<String>>,
}

impl History {
    pub const fn new() -> Self {
        Self {
            entries: Mutex::new(VecDeque::new()),
        }
    }

    fn entries(&self) -> MutexGuard<'_, VecDeque<String>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn add(&self, at: Moment, kind: &str, detail: &str) {
        let mut entries = self.entries();
        entries.push_back(format!("{} {kind} {detail}", at.text()));
        if entries.len() > KEEPS {
            entries.pop_front();
        }
    }

    /// The newest `count` entries, a line for each.
    pub fn last(&self, count: usize) -> String {
        let entries = self.entries();
        let skipped = entries.len().saturating_sub(count.clamp(1, KEEPS));
        entries
            .iter()
            .skip(skipped)
            .map(|entry| format!("{entry}\n"))
            .collect()
    }
}

/// What a line of the app's log says of the player's visit. No other line gets in: a failure's may have a stream's address in it.
pub fn player_step(line: &str) -> Option<&'static str> {
    match line {
        "player: start" => Some("opening"),
        "player: opened" => Some("open"),
        "player: stop" => Some("stop"),
        // A film's start goes on with its times, a debug file's doesn't.
        _ => line.starts_with("player: start |").then_some("opening"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: Moment = Moment {
        ticks: 17_984_451_091_234_567,
        offset_minutes: 0,
    };

    #[test]
    fn the_oldest_entries_go_and_the_order_stays() {
        let history = History::new();
        assert_eq!(history.last(50), "");
        for i in 0..240 {
            history.add(AT, "page", &format!("DetailPage content=movie-{i}"));
        }
        let text = history.last(200);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 200);
        assert_eq!(
            lines[0],
            "2026-12-28T08:05:09.1234567+00:00 page DetailPage content=movie-40"
        );
        assert!(lines[199].ends_with("content=movie-239"));
        assert!(text.ends_with('\n'));
        assert_eq!(history.last(2), lines[198..].join("\n") + "\n");
        // The count is held to what there can be.
        assert_eq!(history.last(0).lines().count(), 1);
        assert_eq!(history.last(1000).lines().count(), 200);
    }

    #[test]
    fn every_thread_may_add() {
        let history = History::new();
        std::thread::scope(|threads| {
            for _ in 0..10 {
                threads.spawn(|| {
                    for _ in 0..50 {
                        history.add(AT, "command", "key enter HTTP=200 focus=Button#PlayButton");
                    }
                });
            }
        });
        assert_eq!(history.last(200).lines().count(), 200);
    }

    #[test]
    fn only_the_players_own_steps_are_taken_from_the_log() {
        for (line, step) in [
            ("player: start", Some("opening")),
            ("player: start | prepare=3ms", Some("opening")),
            ("player: opened", Some("open")),
            ("player: stop", Some("stop")),
            ("player: start timeline request=0", None),
            ("player: stopped", None),
            ("native failure https://example.org/?token=private", None),
        ] {
            assert_eq!(player_step(line), step, "{line}");
        }
    }
}
