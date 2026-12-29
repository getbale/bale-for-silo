//! `stats`: the rows of the film that plays (`crate::player_stats::debug_rows`), with a mark at those that the pane on screen
//! leaves out (`stats_rows.rs`).

use super::Around;
use super::answer::Answer;
use super::playing::NO_PAGE;
use super::stats_rows::HiddenRows;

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

    #[test]
    fn every_row_has_one_line() {
        let hidden = HiddenRows::new();
        hidden.hide("Audio");
        let rows = [("Video", "a\r\nb"), ("Audio", ""), ("CPU", "1")];
        let rows = rows.map(|(label, value)| (label.to_owned(), value.to_owned()));
        let text = "Video: a\\r\\nb\nAudio:  [hidden]\nCPU: 1\n";
        assert_eq!(describe(&rows, &hidden), text);
        assert_eq!(describe(&[], &hidden), "");
    }
}
