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

/// The PIN pad (ProfilePinDialog). The pad lays itself out (`pin_places`): the card `width` across, centred in the
/// window, the picture `picture` square at its top, then the name, the status, the dots and the keypad.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pin {
    pub name: String,
    pub status: String,
    pub error: bool,
    pub digits: usize,
    /// ProfilesLayout: the card's width, the picture's side; LayoutTokens.Unit (the gap above the status).
    pub width: f32,
    pub picture: f32,
    pub unit: f32,
    pub avatar: crate::profiles::AvatarPicture,
    /// ProfilesLayout: the dot's size, gap and stroke, the keys' gap; the panel's radius; the keys' rest fill.
    pub dot: (f32, f32, f32),
    pub key_gap: f32,
    pub radius: f32,
    pub key_fill: u32,
}

/// Where the PIN pad's parts go, in epx from the window's top left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PinPlaces {
    pub card: [f32; 4],
    pub picture: [f32; 4],
    pub name_top: f32,
    pub status_top: f32,
    pub dots_top: f32,
    pub keypad_top: f32,
}

/// The PIN pad's stack (ui-pages.md B.2 item 10): L padding all round; the picture; S, the name (a heading line,
/// left out with its gap when empty); a unit, the status (`status_height` high, its wrapped lines); M, the dots; L,
/// four rows of round keys a button high, `key_gap` apart. The card is centred in the `window`; all in epx.
pub fn pin_places(
    layout: &crate::layout::Layout,
    window: (f32, f32),
    pin: &Pin,
    status_height: f32,
) -> PinPlaces {
    let pad = layout.gap_l;
    let mut y = pad;
    let picture_top = y;
    y += pin.picture;
    if !pin.name.is_empty() {
        y += layout.gap_s;
    }
    let name_top = y;
    if !pin.name.is_empty() {
        y += layout.heading.line;
    }
    y += pin.unit;
    let status_top = y;
    y += status_height;
    y += layout.gap_m;
    let dots_top = y;
    y += pin.dot.0 + layout.gap_l;
    let keypad_top = y;
    y += 4.0 * layout.button_height + 3.0 * pin.key_gap + pad;
    let (x0, y0) = (
        ((window.0 - pin.width) / 2.0).round(),
        ((window.1 - y) / 2.0).round(),
    );
    PinPlaces {
        card: [x0, y0, pin.width, y],
        picture: [
            x0 + ((pin.width - pin.picture) / 2.0).round(),
            y0 + picture_top,
            pin.picture,
            pin.picture,
        ],
        name_top: y0 + name_top,
        status_top: y0 + status_top,
        dots_top: y0 + dots_top,
        keypad_top: y0 + keypad_top,
    }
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
    /// The message scrolls with Up/Down in a viewport bounded by the dialog's inner height, as the reader's
    /// synopsis does, instead of stopping at its last line that fits (a long list, e.g. Remove server's accounts).
    pub scroll: bool,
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
mod pin_tests {
    use super::*;
    use crate::layout::{Layout, XBOX};

    fn pad(name: &str) -> Pin {
        Pin {
            name: name.into(),
            width: 200.0,
            picture: 14.0,
            unit: 0.5,
            dot: (3.0, 3.5, 0.5),
            key_gap: 5.0,
            ..Pin::default()
        }
    }

    #[test]
    fn pin_pad_stacks_its_parts_and_centres_the_card() {
        let layout = Layout::new(XBOX);
        let places = pin_places(&layout, (960.0, 540.0), &pad("Kid"), 10.0);
        let [x, y, w, h] = places.card;
        assert_eq!(w, 200.0);
        assert_eq!(x, 380.0);
        assert_eq!(y, ((540.0 - h) / 2.0_f32).round());
        assert_eq!(places.picture, [x + 93.0, y + layout.gap_l, 14.0, 14.0]);
        assert_eq!(places.name_top, y + layout.gap_l + 14.0 + layout.gap_s);
        assert_eq!(
            places.status_top,
            places.name_top + layout.heading.line + 0.5
        );
        assert_eq!(places.dots_top, places.status_top + 10.0 + layout.gap_m);
        assert_eq!(places.keypad_top, places.dots_top + 3.0 + layout.gap_l);
        assert_eq!(
            y + h,
            places.keypad_top + 4.0 * layout.button_height + 15.0 + layout.gap_l
        );
    }

    #[test]
    fn pin_pad_without_a_name_drops_its_line_and_gap() {
        let layout = Layout::new(XBOX);
        let named = pin_places(&layout, (960.0, 540.0), &pad("Kid"), 10.0);
        let plain = pin_places(&layout, (960.0, 540.0), &pad(""), 10.0);
        assert_eq!(
            named.card[3] - plain.card[3],
            layout.gap_s + layout.heading.line
        );
        assert_eq!(plain.status_top - plain.picture[1], 14.0 + 0.5);
    }

    #[test]
    fn a_wrapped_status_pushes_the_dots_and_keys_down() {
        let layout = Layout::new(XBOX);
        let one = pin_places(&layout, (960.0, 540.0), &pad("Kid"), 10.0);
        let two = pin_places(&layout, (960.0, 540.0), &pad("Kid"), 20.0);
        assert_eq!(two.card[3] - one.card[3], 10.0);
        assert_eq!(
            (two.keypad_top - two.card[1]) - (one.keypad_top - one.card[1]),
            10.0
        );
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
