//! Choose a picture's focus model (ui-pages.md B.2 item 10; ProfilePicturePage.OnPreviewKeyDown): a row of style pills
//! (Shuffle last) over a grid of pictures, six to a row. In the grid Left and Right stay in a row, Up from the first
//! row goes to the active style, Down goes a row down. On the pills Left and Right move along them, Down goes to the
//! last picture focused, Up leaves (the host's Back bar).

use crate::input::Action;

pub const COLUMNS: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum At {
    Pill(usize),
    Picture(usize),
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
pub struct Chooser {
    pills: usize,
    pictures: usize,
    active: usize,
    at: At,
    last_picture: usize,
}

impl Default for Chooser {
    fn default() -> Self {
        Self {
            pills: 0,
            pictures: 0,
            active: 0,
            at: At::Pill(0),
            last_picture: 0,
        }
    }
}

impl Chooser {
    /// The counts as they are now (pills with Shuffle, if shown; no pictures for Initials) and the active style.
    pub fn set(&mut self, pills: usize, pictures: usize, active: usize) {
        self.pills = pills;
        self.pictures = pictures;
        self.active = active.min(pills.saturating_sub(1));
        self.last_picture = self.last_picture.min(pictures.saturating_sub(1));
        self.at = match self.at {
            At::Picture(i) if i < pictures => At::Picture(i),
            At::Picture(_) if pictures > 0 => At::Picture(self.last_picture),
            At::Pill(i) if i < pills => At::Pill(i),
            _ => At::Pill(self.active),
        };
    }

    pub fn at(&self) -> At {
        self.at
    }

    /// Where Down from the pills lands (the host's current picture after a new batch).
    pub fn remember_picture(&mut self, index: usize) {
        if index < self.pictures {
            self.last_picture = index;
        }
    }

    pub fn focus(&mut self, at: At) -> bool {
        match at {
            At::Pill(i) if i < self.pills => {}
            At::Picture(i) if i < self.pictures => self.last_picture = i,
            _ => return false,
        }
        self.at = at;
        true
    }

    pub fn apply(&mut self, action: Action) -> Move {
        let go = |this: &mut Self, at: At| {
            this.focus(at);
            Move::Moved
        };
        match (self.at, action) {
            (at, Action::Select) => Move::Chosen(at),
            (_, Action::Back) => Move::Back,
            (At::Picture(i), Action::Left) if i % COLUMNS > 0 => go(self, At::Picture(i - 1)),
            (At::Picture(i), Action::Right)
                if i % COLUMNS + 1 < COLUMNS && i + 1 < self.pictures =>
            {
                go(self, At::Picture(i + 1))
            }
            (At::Picture(i), Action::Up) if i < COLUMNS => go(self, At::Pill(self.active)),
            (At::Picture(i), Action::Up) => go(self, At::Picture(i - COLUMNS)),
            (At::Picture(i), Action::Down) if i + COLUMNS < self.pictures => {
                go(self, At::Picture(i + COLUMNS))
            }
            (At::Pill(i), Action::Left) if i > 0 => go(self, At::Pill(i - 1)),
            (At::Pill(i), Action::Right) if i + 1 < self.pills => go(self, At::Pill(i + 1)),
            (At::Pill(_), Action::Up) => Move::LeaveUp,
            (At::Pill(_), Action::Down) if self.pictures > 0 => {
                go(self, At::Picture(self.last_picture))
            }
            _ => Move::Nothing,
        }
    }
}

/// Reveal a style pill without moving the strip unnecessarily. Shuffle is outside the strip.
pub fn reveal(scroll: f32, viewport: f32, total: f32, target: Option<(f32, f32)>) -> f32 {
    let offset = target.map_or(scroll, |(left, width)| {
        scroll.max(left + width - viewport).min(left)
    });
    offset.clamp(0.0, (total - viewport).max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reveal_only_scrolls_to_hidden_styles_and_clamps_after_layout() {
        assert_eq!(reveal(0., 100., 300., Some((90., 40.))), 30.);
        assert_eq!(reveal(30., 100., 300., Some((40., 40.))), 30.);
        assert_eq!(reveal(30., 100., 300., Some((10., 40.))), 10.);
        assert_eq!(reveal(30., 100., 90., None), 0.);
    }

    #[test]
    fn pills_and_pictures_move_as_the_xaml_page() {
        let mut c = Chooser::default();
        // Five styles and Shuffle, 18 pictures, the second style active.
        c.set(6, 18, 1);
        assert_eq!(c.at(), At::Pill(0));
        assert_eq!(c.apply(Action::Up), Move::LeaveUp);
        c.remember_picture(7);
        assert_eq!(c.apply(Action::Down), Move::Moved);
        assert_eq!(c.at(), At::Picture(7));
        assert_eq!(c.apply(Action::Down), Move::Moved);
        assert_eq!(c.apply(Action::Down), Move::Nothing);
        assert_eq!(c.at(), At::Picture(13));
        assert_eq!(c.apply(Action::Up), Move::Moved);
        assert_eq!(c.apply(Action::Up), Move::Moved);
        assert_eq!(c.apply(Action::Up), Move::Moved);
        // Up from the first row: the active style, not the pill last focused.
        assert_eq!(c.at(), At::Pill(1));
        c.focus(At::Picture(5));
        assert_eq!(c.apply(Action::Right), Move::Nothing);
        c.focus(At::Picture(6));
        assert_eq!(c.apply(Action::Left), Move::Nothing);
        assert_eq!(c.apply(Action::Select), Move::Chosen(At::Picture(6)));
        // Initials: no pictures, no Shuffle; Down stays.
        c.set(5, 0, 4);
        assert_eq!(c.at(), At::Pill(4));
        assert_eq!(c.apply(Action::Down), Move::Nothing);
    }
}
