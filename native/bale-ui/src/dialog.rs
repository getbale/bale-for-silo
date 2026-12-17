//! The modal dialog's focus model (ui-components.md B.4; SkylineModalDialog): one row of buttons under the title and
//! the message. Left/Right move between the buttons and stop at the ends; Up/Down do nothing (the focus stays in the
//! dialog); Select chooses the focused button; Back is the host's (it dismisses on release). The host says which
//! button focus starts on: the safe one on a dialog that destroys something.

use crate::input::Action;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Button {
    pub label: String,
    pub destructive: bool,
    pub enabled: bool,
}

/// LayoutTokens, in epx: the dialog's width, its inner width, a button's width (DialogButtonWidth for the count) and
/// corner radius.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Places {
    pub width: f32,
    pub inner: f32,
    pub button_width: f32,
    pub button_radius: f32,
}

/// The link dialog's body (LinkQrDialog): the QR code as an SVG (dark modules on a clear field) in a white frame, the
/// address under it. SkylineLinkQr*: the frame's side, corner radius and padding, the address's width at most, the gap.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Qr {
    pub svg: String,
    pub address: String,
    pub frame: f32,
    pub radius: f32,
    pub pad: f32,
    pub address_width: f32,
    pub gap: f32,
}

/// The PIN pad (ProfilePinDialog) at the places the host's own card measured, in epx from the window's top left: the
/// card, the name's, the status's, the dots' and the keypad's tops. The picture uses the host's measured bounds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pin {
    pub name: String,
    pub status: String,
    pub error: bool,
    pub digits: usize,
    pub card: [f32; 4],
    pub picture: Option<[f32; 4]>,
    pub avatar: crate::profiles::AvatarPicture,
    pub name_top: f32,
    pub status_top: f32,
    pub dots_top: f32,
    pub keypad_top: f32,
    /// ProfilesLayout: the dot's size, gap and stroke, the keys' gap; the panel's radius; the keys' rest fill.
    pub dot: (f32, f32, f32),
    pub key_gap: f32,
    pub radius: f32,
    pub key_fill: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reader {
    pub facts: Option<String>,
    pub tagline: Option<String>,
    pub synopsis: Option<String>,
}

#[derive(Default)]
pub struct ReaderScroll {
    target: f32,
    limit: f32,
}

impl ReaderScroll {
    pub fn resize(&mut self, text_height: f32, viewport: f32) {
        self.limit = (text_height - viewport).max(0.0);
        self.target = self.target.min(self.limit);
    }

    pub fn target(&self) -> f32 {
        self.target
    }

    pub fn limit(&self) -> f32 {
        self.limit
    }

    /// A vertical key moves three body lines from the last destination.
    pub fn step(&mut self, action: Action, line: f32) -> Option<f32> {
        let delta = match action {
            Action::Up => -3.0 * line,
            Action::Down => 3.0 * line,
            _ => return None,
        };
        let target = (self.target + delta).clamp(0.0, self.limit);
        if target == self.target {
            return None;
        }
        self.target = target;
        Some(target)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Content {
    pub title: String,
    pub message: Option<String>,
    pub buttons: Vec<Button>,
    /// The button focus starts on.
    pub focus: usize,
    pub places: Places,
    pub qr: Option<Qr>,
    pub reader: Option<Reader>,
    /// The PIN pad instead of a dialog: no title, message or buttons.
    pub pin: Option<Pin>,
}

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

/// The PIN pad's keys (ProfilePinDialog): 1–9 in three rows, then an empty cell, 0 and Backspace. Focus starts on 5;
/// directions move one key and stop at the edges and at the empty cell, never diagonally; Select chooses the key
/// (0–9 a digit, [`BACKSPACE`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keypad {
    at: (usize, usize),
}

pub const BACKSPACE: usize = 10;

impl Default for Keypad {
    fn default() -> Self {
        Self { at: (1, 1) }
    }
}

impl Keypad {
    /// The key in row `row`, column `column`; none for the empty cell or outside.
    pub fn key(row: usize, column: usize) -> Option<usize> {
        match (row, column) {
            (0..=2, 0..=2) => Some(row * 3 + column + 1),
            (3, 1) => Some(0),
            (3, 2) => Some(BACKSPACE),
            _ => None,
        }
    }

    pub fn at(&self) -> (usize, usize) {
        self.at
    }

    pub fn focused(&self) -> usize {
        Self::key(self.at.0, self.at.1).unwrap_or(5)
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn apply(&mut self, action: Action) -> Move {
        let (row, column) = self.at;
        let target = match action {
            Action::Up => row.checked_sub(1).map(|r| (r, column)),
            Action::Down => Some((row + 1, column)),
            Action::Left => column.checked_sub(1).map(|c| (row, c)),
            Action::Right => Some((row, column + 1)),
            Action::Select => return Move::Choose(self.focused()),
            Action::Back => return Move::Back,
        };
        match target {
            Some((r, c)) if Self::key(r, c).is_some() => {
                self.at = (r, c);
                Move::Moved
            }
            _ => Move::Nothing,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keypad_starts_on_five_and_stops_at_edges_and_the_empty_cell() {
        let mut k = Keypad::default();
        assert_eq!(k.focused(), 5);
        assert_eq!(k.apply(Action::Down), Move::Moved);
        assert_eq!(k.apply(Action::Down), Move::Moved);
        assert_eq!(k.focused(), 0);
        assert_eq!(k.apply(Action::Left), Move::Nothing);
        assert_eq!(k.apply(Action::Down), Move::Nothing);
        assert_eq!(k.apply(Action::Right), Move::Moved);
        assert_eq!(k.focused(), BACKSPACE);
        assert_eq!(k.apply(Action::Right), Move::Nothing);
        assert_eq!(k.apply(Action::Select), Move::Choose(BACKSPACE));
        k.reset();
        assert_eq!(k.apply(Action::Up), Move::Moved);
        assert_eq!(k.apply(Action::Up), Move::Nothing);
        assert_eq!(k.focused(), 2);
        assert_eq!(k.apply(Action::Left), Move::Moved);
        assert_eq!(k.apply(Action::Left), Move::Nothing);
        assert_eq!(k.apply(Action::Select), Move::Choose(1));
    }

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

#[cfg(test)]
mod reader_tests {
    use super::*;

    #[test]
    fn reader_moves_from_the_previous_target_and_stops_at_both_ends() {
        let mut scroll = ReaderScroll::default();
        scroll.resize(300.0, 200.0);
        assert_eq!(scroll.step(Action::Up, 14.0), None);
        assert_eq!(scroll.step(Action::Down, 14.0), Some(42.0));
        assert_eq!(scroll.step(Action::Down, 14.0), Some(84.0));
        assert_eq!(scroll.step(Action::Down, 14.0), Some(100.0));
        assert_eq!(scroll.step(Action::Down, 14.0), None);
        assert_eq!(scroll.step(Action::Up, 14.0), Some(58.0));
        scroll.resize(215.0, 200.0);
        assert_eq!(scroll.target(), 15.0);
        scroll.resize(100.0, 200.0);
        assert_eq!(scroll.target(), 0.0);
    }
}
