//! Select and Menu on a card of a page that times them itself: a short press opens the card, a held one, or Menu, asks
//! what can be done with it (behavior-spec.md PM-ReqList). The drawn page tells how the key goes down and up, and leaves
//! the rest to the page's logic.

use crate::input::Action;

const SPACE: i32 = 32;
const APPLICATION: i32 = 93;
const GAMEPAD_MENU: i32 = 207;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardPress {
    /// Select went down. No other key counts as Select until it is up.
    Down,
    Up,
    /// A direction ended the press before the key was up.
    Off,
    Menu,
}

/// What a key was to a [`CardKeys`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taken {
    /// The page's as ever, after this.
    No(Option<CardPress>),
    /// Used here, with nothing else to come of it but this.
    Yes(Option<CardPress>),
}

#[derive(Debug, Default)]
pub struct CardKeys {
    /// The key that is down as Select.
    held: Option<i32>,
}

impl CardKeys {
    /// `is_on_card`: a card has focus, not a button or nothing.
    pub fn key(&mut self, key: i32, is_down: bool, is_repeat: bool, is_on_card: bool) -> Taken {
        if !is_down {
            return match self.held.take_if(|held| *held == key) {
                Some(_) => Taken::Yes(Some(CardPress::Up)),
                None => Taken::No(None),
            };
        }
        match Action::from_key(key) {
            Some(Action::Up | Action::Down | Action::Left | Action::Right) => {
                Taken::No(self.held.take().map(|_| CardPress::Off))
            }
            _ if !is_on_card => Taken::No(None),
            _ if matches!(key, APPLICATION | GAMEPAD_MENU) => {
                Taken::Yes((!is_repeat).then_some(CardPress::Menu))
            }
            action if action == Some(Action::Select) || key == SPACE => {
                let begins = !is_repeat && self.held.is_none();
                if begins {
                    self.held = Some(key);
                }
                Taken::Yes(begins.then_some(CardPress::Down))
            }
            _ => Taken::No(None),
        }
    }

    /// The host's focus left the page: the key comes up elsewhere.
    pub fn forget(&mut self) {
        self.held = None;
    }
}

/// The keys of a drawn page's cards. Until the page times them, they are the drawn page's.
#[derive(Debug, Default)]
pub struct TimedCards(Option<CardKeys>);

impl TimedCards {
    /// From now on Select and Menu on a card are told as they are pressed, and open nothing.
    pub fn start(&mut self) {
        self.0 = Some(CardKeys::default());
    }

    /// Before the drawn page has the key: whether nothing else is to be done with it, and what the page hears.
    pub fn key(
        &mut self,
        key: i32,
        is_down: bool,
        is_repeat: bool,
        is_on_card: bool,
    ) -> (bool, Option<CardPress>) {
        let Some(keys) = &mut self.0 else {
            return (false, None);
        };
        match keys.key(key, is_down, is_repeat, is_on_card) {
            Taken::No(press) => (false, press),
            Taken::Yes(press) => (true, press),
        }
    }

    /// [`CardKeys::forget`]
    pub fn forget(&mut self) {
        if let Some(keys) = &mut self.0 {
            keys.forget();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENTER: i32 = 13;
    const GAMEPAD_A: i32 = 195;
    const LEFT: i32 = 37;
    const ESCAPE: i32 = 27;

    fn down(keys: &mut CardKeys, key: i32) -> Taken {
        keys.key(key, true, false, true)
    }

    fn repeat(keys: &mut CardKeys, key: i32) -> Taken {
        keys.key(key, true, true, true)
    }

    fn up(keys: &mut CardKeys, key: i32) -> Taken {
        keys.key(key, false, false, true)
    }

    #[test]
    fn select_is_told_as_it_goes_down_and_up() {
        for key in [ENTER, SPACE, GAMEPAD_A] {
            let mut keys = CardKeys::default();
            assert_eq!(down(&mut keys, key), Taken::Yes(Some(CardPress::Down)));
            assert_eq!(repeat(&mut keys, key), Taken::Yes(None));
            assert_eq!(up(&mut keys, key), Taken::Yes(Some(CardPress::Up)));
            assert_eq!(up(&mut keys, key), Taken::No(None));
        }
    }

    #[test]
    fn one_select_counts_at_a_time() {
        let mut keys = CardKeys::default();
        down(&mut keys, ENTER);
        assert_eq!(down(&mut keys, GAMEPAD_A), Taken::Yes(None));
        assert_eq!(up(&mut keys, GAMEPAD_A), Taken::No(None));
        assert_eq!(up(&mut keys, ENTER), Taken::Yes(Some(CardPress::Up)));
    }

    #[test]
    fn a_select_held_since_the_page_before_is_no_press() {
        let mut keys = CardKeys::default();
        assert_eq!(repeat(&mut keys, ENTER), Taken::Yes(None));
        assert_eq!(up(&mut keys, ENTER), Taken::No(None));
    }

    #[test]
    fn a_direction_ends_the_press_and_moves_focus() {
        let mut keys = CardKeys::default();
        assert_eq!(down(&mut keys, LEFT), Taken::No(None));
        down(&mut keys, ENTER);
        assert_eq!(down(&mut keys, LEFT), Taken::No(Some(CardPress::Off)));
        // The key is still down, and does nothing more.
        assert_eq!(repeat(&mut keys, ENTER), Taken::Yes(None));
        assert_eq!(up(&mut keys, ENTER), Taken::No(None));
        assert_eq!(down(&mut keys, ENTER), Taken::Yes(Some(CardPress::Down)));
    }

    #[test]
    fn menu_asks_once() {
        for key in [APPLICATION, GAMEPAD_MENU] {
            let mut keys = CardKeys::default();
            assert_eq!(down(&mut keys, key), Taken::Yes(Some(CardPress::Menu)));
            assert_eq!(repeat(&mut keys, key), Taken::Yes(None));
            assert_eq!(up(&mut keys, key), Taken::No(None));
        }
    }

    #[test]
    fn without_a_card_the_keys_are_the_pages() {
        let mut keys = CardKeys::default();
        for key in [ENTER, SPACE, GAMEPAD_A, GAMEPAD_MENU] {
            assert_eq!(keys.key(key, true, false, false), Taken::No(None));
        }
        assert_eq!(down(&mut keys, ESCAPE), Taken::No(None));
    }

    #[test]
    fn cards_that_no_page_times_keep_their_keys() {
        let mut cards = TimedCards::default();
        assert_eq!(cards.key(ENTER, true, false, true), (false, None));
        cards.forget();
        cards.start();
        let down = Some(CardPress::Down);
        assert_eq!(cards.key(ENTER, true, false, true), (true, down));
        assert_eq!(
            cards.key(LEFT, true, false, true),
            (false, Some(CardPress::Off))
        );
        cards.key(ENTER, true, false, true);
        cards.forget();
        assert_eq!(cards.key(ENTER, false, false, true), (false, None));
    }

    #[test]
    fn a_page_without_focus_waits_for_no_release() {
        let mut keys = CardKeys::default();
        down(&mut keys, ENTER);
        keys.forget();
        assert_eq!(up(&mut keys, ENTER), Taken::No(None));
        assert_eq!(down(&mut keys, ENTER), Taken::Yes(Some(CardPress::Down)));
    }
}
