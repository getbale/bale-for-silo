//! The modal dialog's focus model (ui-components.md B.4; SkylineModalDialog): one row of buttons under the title and
//! the message. Left/Right move between the buttons and stop at the ends; Up/Down do nothing (the focus stays in the
//! dialog); Select chooses the focused button; Back is the host's (it dismisses on release). The host says which
//! button focus starts on: the safe one on a dialog that destroys something.

use crate::input::Action;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Nothing,
    Moved,
    Choose(usize),
    Back,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Buttons {
    count: usize,
    at: usize,
}

impl Buttons {
    /// `count` buttons, focus on `at` (clamped).
    pub fn set(&mut self, count: usize, at: usize) {
        self.count = count;
        self.at = at.min(count.saturating_sub(1));
    }

    pub fn at(&self) -> usize {
        self.at
    }

    pub fn apply(&mut self, action: Action) -> Move {
        match action {
            Action::Left if self.at > 0 => {
                self.at -= 1;
                Move::Moved
            }
            Action::Right if self.at + 1 < self.count => {
                self.at += 1;
                Move::Moved
            }
            Action::Select if self.count > 0 => Move::Choose(self.at),
            Action::Back => Move::Back,
            _ => Move::Nothing,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_between_buttons_and_stops_at_the_ends() {
        let mut b = Buttons::default();
        b.set(2, 0);
        assert_eq!(b.apply(Action::Left), Move::Nothing);
        assert_eq!(b.apply(Action::Right), Move::Moved);
        assert_eq!(b.at(), 1);
        assert_eq!(b.apply(Action::Right), Move::Nothing);
        assert_eq!(b.apply(Action::Up), Move::Nothing);
        assert_eq!(b.apply(Action::Down), Move::Nothing);
        assert_eq!(b.at(), 1);
        assert_eq!(b.apply(Action::Select), Move::Choose(1));
        assert_eq!(b.apply(Action::Back), Move::Back);
    }

    #[test]
    fn starts_where_the_host_says_clamped() {
        let mut b = Buttons::default();
        b.set(3, 1);
        assert_eq!(b.at(), 1);
        b.set(1, 4);
        assert_eq!(b.at(), 0);
        b.set(0, 0);
        assert_eq!(b.apply(Action::Select), Move::Nothing);
    }
}
