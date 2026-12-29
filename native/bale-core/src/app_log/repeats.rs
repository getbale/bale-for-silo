//! How often one failure may be in the log: a timer or a page that fails again and again must not push everything else out of
//! the file.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

/// So often each line is written while the app runs.
const TIMES: u32 = 5;
/// So many different lines are counted. Past that a new one is dropped: something that is never the same twice is in them.
const LINES: usize = 200;

#[derive(Default)]
pub struct Repeats(Mutex<HashMap<String, u32>>);

impl Repeats {
    /// The line as it goes into the log, or None: it was there often enough.
    pub fn admit(&self, line: &str) -> Option<String> {
        let mut counts = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if !counts.contains_key(line) {
            if counts.len() >= LINES {
                return None;
            }
            counts.insert(line.to_owned(), 0);
        }
        let count = counts.get_mut(line)?;
        if *count >= TIMES {
            return None;
        }
        *count += 1;
        Some(if *count == TIMES {
            format!("{line} (seen {TIMES} times, not logged again)")
        } else {
            line.to_owned()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_that_repeats_is_written_five_times() {
        let repeats = Repeats::default();
        let written: Vec<_> = (0..1000)
            .filter_map(|_| repeats.admit("no timer"))
            .collect();
        assert_eq!(written.len(), 5);
        assert!(written[..4].iter().all(|line| line == "no timer"));
        assert_eq!(written[4], "no timer (seen 5 times, not logged again)");
        // Another one has its own count.
        assert_eq!(repeats.admit("no menu").as_deref(), Some("no menu"));
    }

    #[test]
    fn lines_that_are_never_the_same_end_as_well() {
        let repeats = Repeats::default();
        let written = (0..10_000).filter_map(|number| repeats.admit(&format!("failure {number}")));
        assert_eq!(written.count(), 200);
        assert!(repeats.admit("failure 1").is_some());
    }
}
