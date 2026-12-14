//! Customize Home's focus model (ui-pages.md B.2 item 8, Home sections; HomeSectionsPage): the pills Add row,
//! Options and Done on the title line over one column of row cards. At rest Up/Down move between rows (Up from the
//! first row to the pill last focused), Select grabs a row, Right opens its options; on the pills Left/Right move,
//! Down returns to the row last focused and Up leaves (the Back bar). Grabbed, Up/Down ask the host to move the row
//! one place and Select places it; nothing moves sideways. The host keeps the rows and their order: it answers a step
//! by sending the rows again with focus on the moved row.

use crate::input::Action;

/// Host file deliveries are keyed by artwork. Worker completions have a unique
/// request ID and may still arrive after their old thumbnail size was discarded.
#[cfg(any(windows, test))]
#[derive(Default)]
pub(crate) struct ThumbnailRequests {
    pub asked: std::collections::HashSet<String>,
    pub decoding: std::collections::HashMap<u64, String>,
}

#[cfg(any(windows, test))]
impl ThumbnailRequests {
    pub fn reset(&mut self) -> impl Iterator<Item = u64> {
        self.asked.clear();
        std::mem::take(&mut self.decoding).into_keys()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum At {
    Pill(usize),
    Row(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Nothing,
    Moved,
    /// A pill was chosen.
    Pill(usize),
    /// Select on a row: grab it, place it, or (a hidden row) its options; the host decides.
    Select(usize),
    /// Right on a row: its options.
    Options(usize),
    /// Grabbed: move the row this many places.
    Step(i32),
    LeaveUp,
    Back,
}

pub const PILLS: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sections {
    at: At,
    rows: usize,
    grabbed: bool,
    last_pill: usize,
    last_row: usize,
}

impl Default for Sections {
    fn default() -> Self {
        Self {
            at: At::Pill(PILLS - 1),
            rows: 0,
            grabbed: false,
            last_pill: PILLS - 1,
            last_row: 0,
        }
    }
}

impl Sections {
    pub fn at(&self) -> At {
        self.at
    }

    /// The rows there are now and whether the focused one is grabbed.
    pub fn set(&mut self, rows: usize, grabbed: bool) {
        self.rows = rows;
        self.grabbed = grabbed && matches!(self.at, At::Row(_));
        if let At::Row(i) = self.at
            && i >= rows
        {
            self.at = if rows == 0 {
                At::Pill(self.last_pill)
            } else {
                At::Row(rows - 1)
            };
        }
        self.last_row = self.last_row.min(rows.saturating_sub(1));
    }

    pub fn grabbed(&self) -> bool {
        self.grabbed
    }

    /// Focus on `at` (as far as it exists). True when it changed.
    pub fn focus(&mut self, at: At) -> bool {
        let at = match at {
            At::Pill(p) => At::Pill(p.min(PILLS - 1)),
            At::Row(_) if self.rows == 0 => At::Pill(self.last_pill),
            At::Row(i) => At::Row(i.min(self.rows - 1)),
        };
        let changed = at != self.at;
        self.go(at);
        changed
    }

    fn go(&mut self, at: At) {
        match at {
            At::Pill(p) => self.last_pill = p,
            At::Row(i) => self.last_row = i,
        }
        self.at = at;
    }

    fn moved(&mut self, at: At) -> Move {
        self.go(at);
        Move::Moved
    }

    pub fn apply(&mut self, action: Action) -> Move {
        if action == Action::Back {
            return Move::Back;
        }
        match self.at {
            At::Row(i) if self.grabbed => match action {
                Action::Up => Move::Step(-1),
                Action::Down => Move::Step(1),
                Action::Select => Move::Select(i),
                _ => Move::Nothing,
            },
            At::Row(i) => match action {
                Action::Up if i == 0 => self.moved(At::Pill(self.last_pill)),
                Action::Up => self.moved(At::Row(i - 1)),
                Action::Down if i + 1 < self.rows => self.moved(At::Row(i + 1)),
                Action::Right => Move::Options(i),
                Action::Select => Move::Select(i),
                _ => Move::Nothing,
            },
            At::Pill(p) => match action {
                Action::Left if p > 0 => self.moved(At::Pill(p - 1)),
                Action::Right if p + 1 < PILLS => self.moved(At::Pill(p + 1)),
                Action::Up => Move::LeaveUp,
                Action::Down if self.rows > 0 => self.moved(At::Row(self.last_row)),
                Action::Select => Move::Pill(p),
                _ => Move::Nothing,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resize_reasks_for_files_and_ignores_old_decode_completions() {
        let mut requests = ThumbnailRequests::default();
        requests.asked.insert("pending".into());
        requests.decoding.insert(1, "ready".into());
        assert_eq!(requests.reset().collect::<Vec<_>>(), [1]);
        assert!(requests.asked.insert("pending".into()));
        requests.decoding.insert(2, "ready".into());
        assert!(requests.decoding.remove(&1).is_none());
        assert_eq!(requests.decoding.remove(&2).as_deref(), Some("ready"));
    }

    #[test]
    fn rows_and_pills() {
        let mut s = Sections::default();
        s.set(3, false);
        assert!(s.focus(At::Row(0)));
        assert_eq!(s.apply(Action::Down), Move::Moved);
        assert_eq!(s.apply(Action::Down), Move::Moved);
        assert_eq!(s.apply(Action::Down), Move::Nothing);
        assert_eq!(s.apply(Action::Left), Move::Nothing);
        assert_eq!(s.apply(Action::Right), Move::Options(2));
        assert_eq!(s.apply(Action::Select), Move::Select(2));
        s.focus(At::Row(0));
        assert_eq!(s.apply(Action::Up), Move::Moved);
        assert_eq!(s.at(), At::Pill(2));
        assert_eq!(s.apply(Action::Right), Move::Nothing);
        assert_eq!(s.apply(Action::Left), Move::Moved);
        assert_eq!(s.apply(Action::Select), Move::Pill(1));
        assert_eq!(s.apply(Action::Up), Move::LeaveUp);
        assert_eq!(s.apply(Action::Down), Move::Moved);
        assert_eq!(s.at(), At::Row(0));
        assert_eq!(s.apply(Action::Back), Move::Back);
    }

    #[test]
    fn grabbed_moves_vertically_only() {
        let mut s = Sections::default();
        s.set(4, false);
        s.focus(At::Row(1));
        s.set(4, true);
        assert_eq!(s.apply(Action::Up), Move::Step(-1));
        assert_eq!(s.apply(Action::Down), Move::Step(1));
        assert_eq!(s.apply(Action::Left), Move::Nothing);
        assert_eq!(s.apply(Action::Right), Move::Nothing);
        assert_eq!(s.apply(Action::Select), Move::Select(1));
        assert_eq!(s.at(), At::Row(1));
    }

    #[test]
    fn rows_going_away_keep_focus_inside() {
        let mut s = Sections::default();
        s.set(3, false);
        s.focus(At::Row(2));
        s.set(1, false);
        assert_eq!(s.at(), At::Row(0));
        s.set(0, false);
        assert_eq!(s.at(), At::Pill(2));
        assert!(!s.focus(At::Row(0)));
        assert_eq!(s.apply(Action::Down), Move::Nothing);
    }
}
