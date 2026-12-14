//! The Calendar's header focus model (ui-pages.md B.2 item 6; behavior-spec PM-Cal-1 to PM-Cal-3): the button line
//! (the month button, then the filter) over the day strip. The strip keeps its selected day in the middle slot, so
//! Left and Right on it ask the host for the day before or after; Down or Select enter the day's grid, which the host
//! keeps. Up from the strip goes to the month button; Down from the button line returns to the strip; Up from the
//! button line leaves (the top bar). The day grid under the strip is the view's: the header only knows focus is there.

use crate::input::Action;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum At {
    Month,
    Filter,
    Strip,
    /// The day's grid (or its Retry): the view's grid model takes the keys.
    Grid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Nothing,
    Moved,
    /// The month button or the filter was chosen.
    Chosen(At),
    /// The selection moves this many days (-1 or 1).
    Step(i32),
    /// Down or Select on the strip: the host loads the day now if it waits and focuses its first card.
    Enter,
    LeaveUp,
    Back,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    at: At,
}

impl Default for Header {
    fn default() -> Self {
        Self { at: At::Strip }
    }
}

impl Header {
    pub fn at(&self) -> At {
        self.at
    }

    pub fn focus(&mut self, at: At) -> bool {
        let changed = at != self.at;
        self.at = at;
        changed
    }

    pub fn apply(&mut self, action: Action) -> Move {
        match (self.at, action) {
            (_, Action::Back) => Move::Back,
            (At::Strip, Action::Left) => Move::Step(-1),
            (At::Strip, Action::Right) => Move::Step(1),
            (At::Strip, Action::Down | Action::Select) => Move::Enter,
            (At::Strip, Action::Up) => self.go(At::Month),
            (At::Month, Action::Right) => self.go(At::Filter),
            (At::Filter, Action::Left) => self.go(At::Month),
            (At::Month | At::Filter, Action::Down) => self.go(At::Strip),
            (At::Month | At::Filter, Action::Up) => Move::LeaveUp,
            (at @ (At::Month | At::Filter), Action::Select) => Move::Chosen(at),
            _ => Move::Nothing,
        }
    }

    fn go(&mut self, at: At) -> Move {
        self.at = at;
        Move::Moved
    }
}

/// A day refreshed under focus may have gained or lost earlier releases.
pub fn release_index<'a>(
    index: usize,
    id: Option<&str>,
    mut ids: impl Iterator<Item = &'a str>,
) -> usize {
    id.and_then(|old| ids.position(|new| old == new))
        .unwrap_or(index)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follow_a_release_across_a_refresh_or_keep_the_slot_if_removed() {
        let ids = ["a", "b", "c"];
        assert_eq!(release_index(1, Some("c"), ids.into_iter()), 2);
        assert_eq!(release_index(1, Some("d"), ids.into_iter()), 1);
    }

    #[test]
    fn strip_steps_and_enters() {
        let mut header = Header::default();
        assert_eq!(header.apply(Action::Left), Move::Step(-1));
        assert_eq!(header.apply(Action::Right), Move::Step(1));
        assert_eq!(header.apply(Action::Down), Move::Enter);
        assert_eq!(header.apply(Action::Select), Move::Enter);
        assert_eq!(header.at(), At::Strip);
    }

    #[test]
    fn button_line_round_trip() {
        let mut header = Header::default();
        assert_eq!(header.apply(Action::Up), Move::Moved);
        assert_eq!(header.at(), At::Month);
        assert_eq!(header.apply(Action::Left), Move::Nothing);
        assert_eq!(header.apply(Action::Right), Move::Moved);
        assert_eq!(header.at(), At::Filter);
        assert_eq!(header.apply(Action::Right), Move::Nothing);
        assert_eq!(header.apply(Action::Select), Move::Chosen(At::Filter));
        assert_eq!(header.apply(Action::Up), Move::LeaveUp);
        assert_eq!(header.apply(Action::Down), Move::Moved);
        assert_eq!(header.at(), At::Strip);
        assert_eq!(header.apply(Action::Back), Move::Back);
    }
}
