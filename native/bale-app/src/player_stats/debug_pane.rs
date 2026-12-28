//! What a debug build's pane of figures shows: the rows as they were read last, without those that `stats-rows` hides.

use super::debug_rows::DebugRow;

pub type Rows = Vec<(String, String)>;

#[derive(Debug, Default)]
pub struct Pane {
    is_up: bool,
    /// As they were read last.
    rows: Rows,
    /// What the pane has.
    shown: Rows,
}

impl Pane {
    pub fn rows(&self) -> &Rows {
        &self.rows
    }

    /// It came up or went away. What it is to show, if that is something new.
    pub fn is_put_up(&mut self, is_up: bool, hides: impl Fn(&str) -> bool) -> Option<Rows> {
        self.is_up = is_up;
        self.shown.clear();
        self.fill(hides)
    }

    /// The rows were read.
    pub fn take(&mut self, rows: &[DebugRow], hides: impl Fn(&str) -> bool) -> Option<Rows> {
        let owned = |row: &DebugRow| (row.0.to_owned(), row.1.clone());
        self.rows = rows.iter().map(owned).collect();
        self.fill(hides)
    }

    /// Others are hidden, perhaps.
    pub fn fill(&mut self, hides: impl Fn(&str) -> bool) -> Option<Rows> {
        if !self.is_up {
            return None;
        }
        let visible = self.rows.iter().filter(|(label, _)| !hides(label));
        let visible: Rows = visible.cloned().collect();
        if visible == self.shown {
            return None;
        }
        self.shown.clone_from(&visible);
        Some(visible)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(values: &[(&'static str, &str)]) -> Vec<DebugRow> {
        let row = |(label, value): &(&'static str, &str)| DebugRow(label, (*value).to_owned());
        values.iter().map(row).collect()
    }

    fn shown(rows: Option<Rows>) -> Option<Vec<String>> {
        let line = |(label, value): (String, String)| format!("{label}={value}");
        rows.map(|rows| rows.into_iter().map(line).collect())
    }

    #[test]
    fn a_pane_that_is_up_gets_the_rows_that_are_new() {
        let mut pane = Pane::default();
        let none = |_: &str| false;
        assert_eq!(pane.take(&rows(&[("A", "1"), ("B", "2")]), none), None);
        assert_eq!(pane.rows().len(), 2);
        let up = shown(pane.is_put_up(true, none));
        assert_eq!(up, Some(vec!["A=1".to_owned(), "B=2".to_owned()]));
        assert_eq!(pane.take(&rows(&[("A", "1"), ("B", "2")]), none), None);
        let new = shown(pane.take(&rows(&[("A", "3")]), none));
        assert_eq!(new, Some(vec!["A=3".to_owned()]));
        // It has nothing any more once it comes back.
        assert_eq!(pane.is_put_up(false, none), None);
        assert_eq!(pane.take(&rows(&[("A", "4")]), none), None);
        let back = shown(pane.is_put_up(true, none));
        assert_eq!(back, Some(vec!["A=4".to_owned()]));
    }

    #[test]
    fn a_hidden_row_is_read_and_not_shown() {
        let mut pane = Pane::default();
        let hides = |label: &str| label == "B";
        assert_eq!(pane.is_put_up(true, hides), None);
        let new = shown(pane.take(&rows(&[("A", "1"), ("B", "2")]), hides));
        assert_eq!(new, Some(vec!["A=1".to_owned()]));
        assert_eq!(pane.rows().len(), 2);
        // Only what is hidden has changed.
        assert_eq!(pane.take(&rows(&[("A", "1"), ("B", "3")]), hides), None);
        let all = shown(pane.fill(|_| false));
        assert_eq!(all, Some(vec!["A=1".to_owned(), "B=3".to_owned()]));
        assert_eq!(shown(pane.fill(|_| true)), Some(Vec::new()));
    }
}
