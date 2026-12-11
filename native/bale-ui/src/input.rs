//! Keys to actions, and the pace of a held direction.

use crate::layout::timing::HOLD_PACE;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Up,
    Down,
    Left,
    Right,
    Select,
    Back,
}

impl Action {
    /// The action of a `Windows.System.VirtualKey`: keyboard, D-pad or left stick.
    pub fn from_key(key: i32) -> Option<Self> {
        Some(match key {
            38 | 203 | 211 => Self::Up,
            40 | 204 | 212 => Self::Down,
            37 | 205 | 214 => Self::Left,
            39 | 206 | 213 => Self::Right,
            13 | 195 => Self::Select,
            27 | 196 => Self::Back,
            _ => return None,
        })
    }

    /// A debug command's name for a key, as the virtual key it stands for.
    pub fn key_named(name: &str) -> Option<i32> {
        Some(match name {
            "up" => 38,
            "down" => 40,
            "left" => 37,
            "right" => 39,
            "enter" => 13,
            "escape" => 27,
            _ => return None,
        })
    }

    fn is_direction(self) -> bool {
        !matches!(self, Self::Select | Self::Back)
    }
}

/// Lets a press through at once and a held direction's repeats at the pace of TM-3; Select and Back never repeat.
#[derive(Debug, Default)]
pub struct HoldGate {
    last: Option<u64>,
}

impl HoldGate {
    pub fn accept(&mut self, action: Action, repeat: bool, now_ms: u64) -> bool {
        let accepted = !repeat
            || (action.is_direction()
                && self
                    .last
                    .is_none_or(|last| now_ms.saturating_sub(last) >= HOLD_PACE));
        if accepted {
            self.last = Some(now_ms);
        }
        accepted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_keyboard_dpad_and_stick() {
        for (keys, action) in [
            ([38, 203, 211], Action::Up),
            ([40, 204, 212], Action::Down),
            ([37, 205, 214], Action::Left),
            ([39, 206, 213], Action::Right),
        ] {
            for key in keys {
                assert_eq!(Action::from_key(key), Some(action));
            }
        }
        assert_eq!(Action::from_key(195), Some(Action::Select));
        assert_eq!(Action::from_key(196), Some(Action::Back));
        assert_eq!(Action::from_key(65), None);
    }

    #[test]
    fn debug_names_are_keys() {
        for name in ["up", "down", "left", "right", "enter", "escape"] {
            assert!(Action::from_key(Action::key_named(name).unwrap()).is_some());
        }
        assert_eq!(Action::key_named("x"), None);
    }

    #[test]
    fn presses_pass_and_repeats_are_paced() {
        let mut gate = HoldGate::default();
        assert!(gate.accept(Action::Right, false, 1000));
        assert!(!gate.accept(Action::Right, true, 1100));
        assert!(gate.accept(Action::Right, true, 1250));
        assert!(!gate.accept(Action::Right, true, 1490));
        assert!(gate.accept(Action::Left, false, 1500));
        assert!(!gate.accept(Action::Select, true, 9000));
        assert!(!gate.accept(Action::Back, true, 9000));
    }
}
