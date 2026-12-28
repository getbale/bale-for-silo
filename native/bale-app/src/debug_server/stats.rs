//! `stats`: the rows of the film that plays (`crate::player_stats::debug_rows`), and which of them the pane on screen leaves out.
//! The host's `stats-rows` says which.

use std::sync::{Mutex, MutexGuard, PoisonError};

use super::Around;
use super::answer::Answer;
use super::playing::NO_PAGE;

/// The rows that the pane leaves out. Whatever plays, and until the program ends.
#[derive(Debug, Default)]
pub struct HiddenRows(Mutex<Hidden>);

#[derive(Debug, Default)]
struct Hidden {
    /// The labels are those that are shown, so that a row that comes later stays hidden too.
    is_only: bool,
    labels: Vec<String>,
}

impl HiddenRows {
    pub const fn new() -> Self {
        Self(Mutex::new(Hidden {
            is_only: false,
            labels: Vec::new(),
        }))
    }

    fn lock(&self) -> MutexGuard<'_, Hidden> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `is_only`: these are shown, and no others.
    pub fn set(&self, is_only: bool, labels: Vec<String>) {
        *self.lock() = Hidden { is_only, labels };
    }

    pub fn hides(&self, label: &str) -> bool {
        let hidden = self.lock();
        let mut labels = hidden.labels.iter();
        labels.any(|named| named.eq_ignore_ascii_case(label)) != hidden.is_only
    }
}

/// Every row, hidden or not.
pub fn answer(around: &impl Around) -> Answer {
    match around.player_rows() {
        Ok(Some(rows)) => Answer::ok(describe(&rows, around.media().hidden_rows())),
        Ok(None) => Answer::conflict(NO_PAGE),
        Err(refused) => refused,
    }
}

fn describe(rows: &[(String, String)], hidden: &HiddenRows) -> String {
    let line = |(label, value): &(String, String)| {
        let value = value.replace('\r', "\\r").replace('\n', "\\n");
        let mark = if hidden.hides(label) { " [hidden]" } else { "" };
        format!("{label}: {value}{mark}\n")
    };
    rows.iter().map(line).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(labels: &[&str]) -> Vec<String> {
        labels.iter().map(|label| (*label).to_owned()).collect()
    }

    #[test]
    fn a_row_is_hidden_by_its_label_in_whatever_letters() {
        let hidden = HiddenRows::new();
        assert!(!hidden.hides("Video"));
        hidden.set(false, names(&["read-AHEAD"]));
        assert!(hidden.hides("Read-ahead") && !hidden.hides("Read"));
        hidden.set(true, names(&["Video", "CPU"]));
        assert!(!hidden.hides("video") && hidden.hides("Read-ahead"));
        // The rows of a later build too.
        assert!(hidden.hides("Future (decoder)"));
        hidden.set(true, Vec::new());
        assert!(hidden.hides("Video"));
    }

    #[test]
    fn every_row_has_one_line() {
        let hidden = HiddenRows::new();
        hidden.set(false, names(&["Audio"]));
        let rows = [("Video", "a\r\nb"), ("Audio", ""), ("CPU", "1")];
        let rows = rows.map(|(label, value)| (label.to_owned(), value.to_owned()));
        let text = "Video: a\\r\\nb\nAudio:  [hidden]\nCPU: 1\n";
        assert_eq!(describe(&rows, &hidden), text);
        assert_eq!(describe(&[], &hidden), "");
    }
}
