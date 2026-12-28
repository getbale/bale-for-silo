//! The newest lines, in memory, for a debug build's `/log`. Each has a number, so that a reader can ask for what is new.

use std::collections::VecDeque;

pub const KEEPS: usize = 2000;

#[derive(Default)]
pub struct Recent {
    lines: VecDeque<String>,
    /// The newest line's number. The first line is 1.
    newest: i64,
}

impl Recent {
    pub fn push(&mut self, line: String) {
        self.newest += 1;
        self.lines.push_back(line);
        if self.lines.len() > KEEPS {
            self.lines.pop_front();
        }
    }

    /// The lines after number `since`, and the number to ask from next.
    pub fn since(&self, since: i64) -> (Vec<String>, i64) {
        let oldest = self.newest - self.lines.len() as i64 + 1;
        let skipped = since.saturating_add(1).saturating_sub(oldest);
        let skipped = usize::try_from(skipped).unwrap_or(0);
        let lines = self.lines.iter().skip(skipped).cloned().collect();
        (lines, self.newest)
    }
}
