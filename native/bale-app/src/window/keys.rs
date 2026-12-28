//! For whom a key is. The host says of each key what it is and what it stands for: XAML reads a controller's A as Space and
//! its D-pad as arrows.

use std::collections::HashSet;

use ui::input::{Action, Press};

use super::host::Holder;

/// A system Back this soon after a Back key closed something is the same press, in milliseconds.
const SAME_PRESS: u64 = 500;

const ENTER: i32 = 13;
const ESCAPE: i32 = 27;
const SPACE: i32 = 32;
const GAMEPAD_B: i32 = 196;
/// `Application` and `GamepadMenu`.
const MENU: [i32; 2] = [93, 207];
/// `GamepadRightShoulder` and `GamepadLeftShoulder`.
const SHOULDERS: [i32; 2] = [199, 200];

/// A `Windows.System.VirtualKey` as the system reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    /// What it stands for.
    pub key: i32,
    /// The key itself.
    pub original: i32,
    pub is_down: bool,
    pub is_repeat: bool,
}

impl Key {
    fn press(self, key: i32) -> Press {
        Press {
            key,
            is_down: self.is_down,
            is_repeat: self.is_repeat,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goes {
    /// To whoever has the focus.
    To(Press),
    /// To nobody: the page has no use for a release whose press went elsewhere. Back's would leave it a second time.
    PressedElsewhere,
    /// The bar has no use for it, and doesn't hear of it. Back comes to it without a key.
    NotTheBars,
}

/// What the keys of the page on screen have done so far.
#[derive(Debug, Default)]
pub struct Keys {
    pressed: HashSet<i32>,
    /// The page has no more use for Back: this press belongs to Bale to its end.
    is_leaving: bool,
    used_back_at: Option<u64>,
    /// When a Back key closed what was open over the pages, as it went down.
    closed_layer_at: Option<u64>,
}

impl Keys {
    /// Another page is on screen. A key that is held then was pressed on the page before.
    pub fn page_comes(&mut self) {
        *self = Self {
            closed_layer_at: self.closed_layer_at,
            ..Self::default()
        };
    }

    pub fn route(&mut self, key: Key, holder: Holder) -> Goes {
        if key.is_down && !key.is_repeat && is_back(key.key) {
            // Back without a key belongs to this press from now on, however soon it is after the one before.
            self.used_back_at = None;
            self.closed_layer_at = None;
        }
        match holder {
            Holder::Layer => Goes::To(key.press(key.original)),
            Holder::Bar => of_bar(key),
            Holder::Page => self.of_page(key),
        }
    }

    fn of_page(&mut self, key: Key) -> Goes {
        if key.is_down {
            self.is_leaving = false;
            self.pressed.insert(key.original);
        } else if self.is_leaving || !self.pressed.remove(&key.original) {
            return Goes::PressedElsewhere;
        }
        Goes::To(key.press(key.original))
    }

    /// What the page made of a key that went down. `is_taken` false: it has no more use for Back.
    pub fn page_did(&mut self, press: Press, is_taken: bool, now: u64) {
        if !press.is_down || !is_back(press.key) {
            return;
        }
        if is_taken {
            self.used_back_at = Some(now);
        } else {
            self.is_leaving = true;
        }
    }

    /// The layer took a key, and nothing of it is open any more.
    pub fn layer_closed(&mut self, press: Press, now: u64) {
        if press.is_down && is_back(press.key) {
            self.closed_layer_at = Some(now);
        }
    }

    /// Back without a key is that of a press which the page took.
    pub fn page_used_back(&self, now: u64) -> bool {
        is_same_press(self.used_back_at, now)
    }

    /// The same of what was open over it.
    pub fn layer_used_back(&self, now: u64) -> bool {
        is_same_press(self.closed_layer_at, now)
    }

    /// Back is on its way to the page before.
    pub fn is_leaving(&self) -> bool {
        self.is_leaving
    }
}

fn of_bar(key: Key) -> Goes {
    let stands_for = if key.key == SPACE { ENTER } else { key.key };
    let action = Action::from_key(stands_for);
    let is_the_bars =
        action.is_some_and(|action| action != Action::Back) || MENU.contains(&stands_for);
    if key.is_down && is_the_bars {
        Goes::To(key.press(stands_for))
    } else {
        Goes::NotTheBars
    }
}

fn is_back(key: i32) -> bool {
    matches!(key, ESCAPE | GAMEPAD_B)
}

fn is_same_press(at: Option<u64>, now: u64) -> bool {
    at.is_some_and(|at| now.saturating_sub(at) < SAME_PRESS)
}

/// LB and RB are the page's own keys. It has them also when they do nothing there: they never page a list.
pub fn is_shoulder(key: i32) -> bool {
    SHOULDERS.contains(&key)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAMEPAD_A: i32 = 195;
    const DOWN: i32 = 40;
    const DPAD_DOWN: i32 = 204;

    /// A controller's key, which XAML reads as another one.
    fn down(key: i32, original: i32) -> Key {
        Key {
            key,
            original,
            is_down: true,
            is_repeat: false,
        }
    }

    fn up(key: Key) -> Key {
        Key {
            is_down: false,
            ..key
        }
    }

    #[test]
    fn a_page_gets_the_key_itself() {
        let mut keys = Keys::default();
        let key = down(DOWN, DPAD_DOWN);
        let press = key.press(DPAD_DOWN);
        assert_eq!(keys.route(key, Holder::Page), Goes::To(press));
        let release = up(key);
        assert_eq!(
            keys.route(release, Holder::Page),
            Goes::To(release.press(DPAD_DOWN))
        );
    }

    #[test]
    fn a_release_whose_press_went_elsewhere_is_dropped() {
        let mut keys = Keys::default();
        let key = down(ESCAPE, GAMEPAD_B);
        assert!(matches!(keys.route(key, Holder::Layer), Goes::To(_)));
        assert_eq!(keys.route(up(key), Holder::Page), Goes::PressedElsewhere);
        // Nor does the next page hear that it was let go.
        keys.route(key, Holder::Page);
        keys.page_comes();
        assert_eq!(keys.route(up(key), Holder::Page), Goes::PressedElsewhere);
    }

    #[test]
    fn a_back_that_leaves_the_page_is_not_its_own_to_the_end() {
        let mut keys = Keys::default();
        let key = down(ESCAPE, GAMEPAD_B);
        let Goes::To(press) = keys.route(key, Holder::Page) else {
            panic!("the page gets it");
        };
        keys.page_did(press, false, 1000);
        assert!(keys.is_leaving() && !keys.page_used_back(1000));
        assert_eq!(keys.route(up(key), Holder::Page), Goes::PressedElsewhere);
        // Nothing was behind it: the next key is the page's again.
        keys.route(key, Holder::Page);
        assert!(!keys.is_leaving());
    }

    #[test]
    fn a_system_back_right_after_the_pages_own_is_the_same_press() {
        let mut keys = Keys::default();
        let press = down(ESCAPE, GAMEPAD_B).press(GAMEPAD_B);
        keys.page_did(press, true, 1000);
        assert!(keys.page_used_back(1499) && !keys.page_used_back(1500));
        assert!(!keys.layer_used_back(1000));
        keys.layer_closed(press, 2000);
        keys.page_comes();
        assert!(keys.layer_used_back(2100) && !keys.page_used_back(1100));
    }

    #[test]
    fn a_second_back_right_after_the_first_is_another_press() {
        let mut keys = Keys::default();
        let key = down(ESCAPE, GAMEPAD_B);
        let press = key.press(GAMEPAD_B);
        for holder in [Holder::Page, Holder::Bar] {
            // The first closes something of the page's, the second is for what is behind the page.
            keys.route(key, Holder::Page);
            keys.page_did(press, true, 1000);
            keys.route(up(key), Holder::Page);
            assert!(keys.page_used_back(1200));
            keys.route(key, holder);
            assert!(!keys.page_used_back(1200));
            // The same after what was open over the page.
            keys.route(key, Holder::Layer);
            keys.layer_closed(press, 2000);
            keys.route(up(key), holder);
            assert!(keys.layer_used_back(2200));
            keys.route(key, holder);
            assert!(!keys.layer_used_back(2200));
        }
        // One that is held is still the same.
        keys.page_did(press, true, 3000);
        let held = Key {
            is_repeat: true,
            ..key
        };
        keys.route(held, Holder::Page);
        assert!(keys.page_used_back(3200));
    }

    #[test]
    fn other_keys_say_nothing_of_back() {
        let mut keys = Keys::default();
        let press = down(DOWN, DPAD_DOWN).press(DPAD_DOWN);
        keys.page_did(press, true, 10);
        keys.page_did(press, false, 10);
        keys.layer_closed(press, 10);
        assert!(!keys.page_used_back(10) && !keys.layer_used_back(10) && !keys.is_leaving());
    }

    #[test]
    fn the_bar_gets_what_the_key_stands_for() {
        let mut keys = Keys::default();
        let mut bar = |key| match keys.route(key, Holder::Bar) {
            Goes::To(press) => Some(press.key),
            _ => None,
        };
        // Space is Select, whether from a keyboard or a controller's A.
        assert_eq!(bar(down(SPACE, GAMEPAD_A)), Some(ENTER));
        assert_eq!(bar(down(DOWN, DPAD_DOWN)), Some(DOWN));
        assert_eq!(bar(down(MENU[1], MENU[1])), Some(MENU[1]));
        assert_eq!(bar(down(ESCAPE, GAMEPAD_B)), None);
        assert_eq!(bar(down(65, 65)), None);
        assert_eq!(bar(up(down(DOWN, DPAD_DOWN))), None);
    }

    #[test]
    fn the_shoulders_are_the_pages() {
        assert!(is_shoulder(199) && is_shoulder(200) && !is_shoulder(201));
    }
}
