//! Who's watching's focus model (ui-pages.md B.2 item 10; ProfilesPage.OnPickerPreviewKeyDown): rows of at most
//! six pictures, centred, and a row of buttons under them. Left and Right stay in a row; Up and Down go to the
//! nearest picture of the next row by its centre; Down from the last row goes to the buttons (the last one focused
//! there, else the first), Up from the buttons back to the last picture; Up from the first row leaves (the host's
//! Back bar).

use crate::input::Action;

/// Pictures per row.
pub const COLUMNS: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum At {
    Tile(usize),
    Button(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Nothing,
    Moved,
    Chosen(At),
    LeaveUp,
    Back,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picker {
    tiles: usize,
    buttons: usize,
    at: At,
    last_tile: usize,
    last_button: usize,
}

impl Default for Picker {
    fn default() -> Self {
        Self {
            tiles: 0,
            buttons: 0,
            at: At::Tile(0),
            last_tile: 0,
            last_button: 0,
        }
    }
}

/// A tile's row, and its centre in columns from the row's middle.
fn place(tiles: usize, index: usize) -> (usize, f32) {
    let row = index / COLUMNS;
    let start = row * COLUMNS;
    let length = (tiles - start).min(COLUMNS);
    (row, (index - start) as f32 - (length as f32 - 1.0) / 2.0)
}

impl Picker {
    /// The counts as they are now; focus keeps its place as far as it still exists.
    pub fn set(&mut self, tiles: usize, buttons: usize) {
        self.tiles = tiles;
        self.buttons = buttons;
        self.last_tile = self.last_tile.min(tiles.saturating_sub(1));
        self.last_button = self.last_button.min(buttons.saturating_sub(1));
        self.at = match self.at {
            At::Tile(_) if tiles > 0 => At::Tile(self.last_tile),
            At::Button(_) if buttons > 0 => At::Button(self.last_button),
            _ if tiles > 0 => At::Tile(self.last_tile),
            _ => At::Button(self.last_button),
        };
    }

    pub fn at(&self) -> At {
        self.at
    }

    /// Focus on a tile or a button, as the host restores it.
    pub fn focus(&mut self, at: At) -> bool {
        match at {
            At::Tile(i) if i < self.tiles => self.last_tile = i,
            At::Button(j) if j < self.buttons => self.last_button = j,
            _ => return false,
        }
        self.at = at;
        true
    }

    /// The picture Up from the buttons returns to (ProfilesPage's last profile), without moving focus.
    pub fn remember_tile(&mut self, tile: usize) {
        if tile < self.tiles {
            self.last_tile = tile;
        }
    }

    pub fn apply(&mut self, action: Action) -> Move {
        match (self.at, action) {
            (at, Action::Select) => Move::Chosen(at),
            (_, Action::Back) => Move::Back,
            (At::Tile(i), Action::Left | Action::Right) => {
                let next = if action == Action::Left {
                    i.checked_sub(1)
                } else {
                    Some(i + 1)
                };
                match next {
                    Some(n) if n < self.tiles && n / COLUMNS == i / COLUMNS => self.go(At::Tile(n)),
                    _ => Move::Nothing,
                }
            }
            (At::Tile(i), Action::Up | Action::Down) => {
                let (row, centre) = place(self.tiles, i);
                let target = if action == Action::Up {
                    row.checked_sub(1)
                } else {
                    Some(row + 1)
                };
                let nearest = target.and_then(|r| {
                    (r * COLUMNS..((r + 1) * COLUMNS).min(self.tiles)).min_by(|&a, &b| {
                        let (da, db) = (
                            (place(self.tiles, a).1 - centre).abs(),
                            (place(self.tiles, b).1 - centre).abs(),
                        );
                        da.total_cmp(&db)
                    })
                });
                match (nearest, action) {
                    (Some(n), _) => self.go(At::Tile(n)),
                    (None, Action::Down) if self.buttons > 0 => {
                        self.go(At::Button(self.last_button))
                    }
                    (None, Action::Up) => Move::LeaveUp,
                    _ => Move::Nothing,
                }
            }
            (At::Button(j), Action::Left) if j > 0 => self.go(At::Button(j - 1)),
            (At::Button(j), Action::Right) if j + 1 < self.buttons => self.go(At::Button(j + 1)),
            (At::Button(_), Action::Up) if self.tiles > 0 => self.go(At::Tile(self.last_tile)),
            (At::Button(_), Action::Up) => Move::LeaveUp,
            _ => Move::Nothing,
        }
    }

    fn go(&mut self, at: At) -> Move {
        self.focus(at);
        Move::Moved
    }
}

/// One file can supply several picture sizes and repeated slots. Read it lazily once per
/// batch and remember missing or undecodable pictures as well as successful results.
#[cfg(any(windows, test))]
pub(crate) fn prepare_sizes<T>(
    cache: &mut std::collections::HashMap<u32, Option<T>>,
    sizes: impl Iterator<Item = u32>,
    read: impl FnOnce() -> Option<Vec<u8>>,
    decode: impl Fn(&[u8], u32) -> Option<T>,
) {
    let bytes = std::cell::LazyCell::new(read);
    for side in sizes {
        cache
            .entry(side)
            .or_insert_with(|| decode(bytes.as_deref()?, side));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_read_and_one_decode_per_size_including_failures() {
        let mut cache = std::collections::HashMap::new();
        let reads = std::cell::Cell::new(0);
        let decodes = std::cell::Cell::new(0);
        for _ in 0..2 {
            prepare_sizes(
                &mut cache,
                [64, 128, 64].into_iter(),
                || {
                    reads.set(reads.get() + 1);
                    Some(vec![1])
                },
                |_, side| {
                    decodes.set(decodes.get() + 1);
                    (side == 64).then_some(side)
                },
            );
        }
        assert_eq!((reads.get(), decodes.get()), (1, 2));
        assert_eq!(cache[&64], Some(64));
        assert_eq!(cache[&128], None);
    }

    #[test]
    fn rows_move_by_centre_and_reach_the_buttons() {
        let mut p = Picker::default();
        // Seven tiles: six, then one centred under the third and fourth.
        p.set(7, 3);
        p.focus(At::Tile(0));
        assert_eq!(p.apply(Action::Left), Move::Nothing);
        assert_eq!(p.apply(Action::Up), Move::LeaveUp);
        p.focus(At::Tile(5));
        assert_eq!(p.apply(Action::Right), Move::Nothing);
        assert_eq!(p.apply(Action::Down), Move::Moved);
        assert_eq!(p.at(), At::Tile(6));
        assert_eq!(p.apply(Action::Up), Move::Moved);
        // The lone tile's centre (0) is as near to the third (-0.5) as the fourth (0.5): the first found wins.
        assert_eq!(p.at(), At::Tile(2));
        p.focus(At::Tile(6));
        assert_eq!(p.apply(Action::Down), Move::Moved);
        assert_eq!(p.at(), At::Button(0));
        assert_eq!(p.apply(Action::Right), Move::Moved);
        assert_eq!(p.apply(Action::Right), Move::Moved);
        assert_eq!(p.apply(Action::Right), Move::Nothing);
        assert_eq!(p.apply(Action::Down), Move::Nothing);
        assert_eq!(p.apply(Action::Up), Move::Moved);
        assert_eq!(p.at(), At::Tile(6));
        assert_eq!(p.apply(Action::Down), Move::Moved);
        assert_eq!(p.at(), At::Button(2));
        assert_eq!(p.apply(Action::Select), Move::Chosen(At::Button(2)));
        assert_eq!(p.apply(Action::Back), Move::Back);
    }

    #[test]
    fn up_from_the_buttons_returns_to_the_remembered_picture() {
        let mut p = Picker::default();
        p.set(3, 2);
        // The host restores focus on Sign out after a dialog, with the last profile it had.
        p.remember_tile(2);
        p.focus(At::Button(1));
        assert_eq!(p.apply(Action::Up), Move::Moved);
        assert_eq!(p.at(), At::Tile(2));
        p.remember_tile(9);
        assert_eq!(p.apply(Action::Down), Move::Moved);
        assert_eq!(p.apply(Action::Up), Move::Moved);
        assert_eq!(p.at(), At::Tile(2));
    }

    #[test]
    fn no_tiles_keeps_focus_on_the_buttons() {
        let mut p = Picker::default();
        p.set(0, 1);
        assert_eq!(p.at(), At::Button(0));
        assert_eq!(p.apply(Action::Up), Move::LeaveUp);
    }
}

/// The layers of a round XAML ProfilePicture, from back to front.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AvatarPicture {
    pub tint: u32,
    pub fill: String,
    pub initial: String,
    pub path: String,
}
