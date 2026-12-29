//! Which of the buttons over the film has the focus. The controls and the shelf keep their own, under [`Focus::None`].

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Focus {
    #[default]
    None,
    SkipPill,
    /// Of the buffering pill.
    Primary,
    Keep,
    /// Of the Up Next card.
    PlayNext,
    Hide,
}

impl Focus {
    pub fn is_on_quality_pill(self) -> bool {
        matches!(self, Self::Primary | Self::Keep)
    }

    pub fn is_on_card(self) -> bool {
        matches!(self, Self::PlayNext | Self::Hide)
    }
}

/// A key that moves or presses, wherever it comes from: a keyboard, the D-pad or the left stick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Left,
    Right,
    Up,
    Down,
    Choose,
}

impl Move {
    /// By the number that Windows has for the key. 142 is "navigation accept", as a remote's Select can come.
    pub fn of(key: i32) -> Option<Self> {
        Some(match key {
            13 | 32 | 142 | 195 => Self::Choose,
            37 | 205 | 214 => Self::Left,
            38 | 203 | 211 => Self::Up,
            39 | 206 | 213 => Self::Right,
            40 | 204 | 212 => Self::Down,
            _ => return None,
        })
    }
}
