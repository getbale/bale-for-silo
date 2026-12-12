//! The player controls' focus model (PlayerPage.Controls.cs OnControlsKeyDown, TvPlayerTransportCluster.kt): the
//! timeline bar over a row of buttons. On the bar Left and Right move the scrub preview, Down goes to Play/Pause, Up
//! leaves (the host's skip pill, if any). On the buttons Left and Right move along the row and stop at its ends, Up goes
//! to the bar. Select chooses; Back is the host's.

use crate::input::Action;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum At {
    Bar,
    Button(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Nothing,
    Moved,
    /// The scrub preview moves back (false) or forward (true).
    Nudge(bool),
    Chosen(At),
    LeaveUp,
    Back,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Controls {
    buttons: usize,
    /// Play/Pause: where Down from the bar lands.
    primary: usize,
    at: At,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            buttons: 0,
            primary: 0,
            at: At::Bar,
        }
    }
}

impl Controls {
    pub fn set(&mut self, buttons: usize, primary: usize) {
        self.buttons = buttons;
        self.primary = primary.min(buttons.saturating_sub(1));
        if let At::Button(i) = self.at
            && i >= buttons
        {
            self.at = if buttons > 0 {
                At::Button(buttons - 1)
            } else {
                At::Bar
            };
        }
    }

    pub fn at(&self) -> At {
        self.at
    }

    pub fn focus(&mut self, at: At) -> bool {
        match at {
            At::Button(i) if i >= self.buttons => false,
            _ => {
                self.at = at;
                true
            }
        }
    }

    pub fn apply(&mut self, action: Action) -> Move {
        match (self.at, action) {
            (at, Action::Select) => Move::Chosen(at),
            (_, Action::Back) => Move::Back,
            (At::Bar, Action::Left) => Move::Nudge(false),
            (At::Bar, Action::Right) => Move::Nudge(true),
            (At::Bar, Action::Up) => Move::LeaveUp,
            (At::Bar, Action::Down) if self.buttons > 0 => {
                self.at = At::Button(self.primary);
                Move::Moved
            }
            (At::Button(_), Action::Up) => {
                self.at = At::Bar;
                Move::Moved
            }
            (At::Button(i), Action::Left) if i > 0 => {
                self.at = At::Button(i - 1);
                Move::Moved
            }
            (At::Button(i), Action::Right) if i + 1 < self.buttons => {
                self.at = At::Button(i + 1);
                Move::Moved
            }
            _ => Move::Nothing,
        }
    }
}

/// A track menu's first focus: the selected enabled row, else the first enabled one (PlaybackSelectorNavigation).
pub fn menu_initial(rows: &[(bool, bool)]) -> Option<usize> {
    rows.iter()
        .position(|&(selected, enabled)| selected && enabled)
        .or_else(|| rows.iter().position(|&(_, enabled)| enabled))
}

/// The next enabled row past `from`, without wrapping: a disabled row is out of the D-pad's path.
pub fn menu_next(enabled: &[bool], from: usize, forward: bool) -> Option<usize> {
    if forward {
        (from + 1..enabled.len()).find(|&i| enabled[i])
    } else {
        (0..from.min(enabled.len())).rev().find(|&i| enabled[i])
    }
}

/// The list's scroll that brings a row into a viewport (PlaybackSelectorNavigation.ScrollTarget).
pub fn menu_scroll(scroll: f32, top: f32, height: f32, viewport: f32, max: f32) -> f32 {
    if viewport <= 0.0 || height <= 0.0 {
        return scroll;
    }
    let target = if top < scroll {
        top
    } else if top + height > scroll + viewport {
        top + height - viewport
    } else {
        scroll
    };
    target.clamp(0.0, max.max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_rows_skip_disabled_ones_and_stop_at_the_ends() {
        let rows = [(false, false), (true, false), (false, true), (true, true)];
        assert_eq!(menu_initial(&rows), Some(3));
        assert_eq!(menu_initial(&[(true, false), (false, true)]), Some(1));
        assert_eq!(menu_initial(&[(true, false)]), None);
        let enabled = [true, false, true, true];
        assert_eq!(menu_next(&enabled, 0, true), Some(2));
        assert_eq!(menu_next(&enabled, 2, false), Some(0));
        assert_eq!(menu_next(&enabled, 3, true), None);
        assert_eq!(menu_next(&enabled, 0, false), None);
        assert_eq!(menu_scroll(0.0, 300.0, 36.0, 270.0, 200.0), 66.0);
        assert_eq!(menu_scroll(66.0, 10.0, 36.0, 270.0, 200.0), 10.0);
        assert_eq!(menu_scroll(10.0, 40.0, 36.0, 270.0, 200.0), 10.0);
    }

    #[test]
    fn bar_and_buttons_move_as_the_xaml_controls() {
        let mut c = Controls::default();
        // Skip back, Play/Pause, Skip forward, Audio, Subtitles, Options, Close.
        c.set(7, 1);
        assert_eq!(c.at(), At::Bar);
        assert_eq!(c.apply(Action::Right), Move::Nudge(true));
        assert_eq!(c.apply(Action::Left), Move::Nudge(false));
        assert_eq!(c.apply(Action::Up), Move::LeaveUp);
        assert_eq!(c.apply(Action::Down), Move::Moved);
        assert_eq!(c.at(), At::Button(1));
        assert_eq!(c.apply(Action::Down), Move::Nothing);
        assert_eq!(c.apply(Action::Left), Move::Moved);
        assert_eq!(c.apply(Action::Left), Move::Nothing);
        c.focus(At::Button(6));
        assert_eq!(c.apply(Action::Right), Move::Nothing);
        assert_eq!(c.apply(Action::Select), Move::Chosen(At::Button(6)));
        assert_eq!(c.apply(Action::Up), Move::Moved);
        assert_eq!(c.at(), At::Bar);
        assert_eq!(c.apply(Action::Select), Move::Chosen(At::Bar));
        assert_eq!(c.apply(Action::Back), Move::Back);
        // Up Next goes away while focused on the last button.
        c.focus(At::Button(6));
        c.set(6, 1);
        assert_eq!(c.at(), At::Button(5));
    }
}
