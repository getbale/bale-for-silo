//! Select on a card: a short press opens the card as the key goes up, and one that is held offers what can be done with it,
//! as Menu does at once.

use std::time::Duration;

use ui::card_press::CardPress;

use crate::page::{Step, Tickets};

/// The timer of a card that is held, beside a page's own.
pub const HOLD_TIMER: u8 = u8::MAX;
/// How long a Select is held for the menu.
const HOLD: Duration = Duration::from_millis(500);

/// What a page is to do about a press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Meant {
    Nothing,
    /// Time the press ([`wait`]).
    Wait(u64),
    OpenCard,
    OfferMenu,
}

/// `K`: by what the page knows a card again when what it shows has changed.
#[derive(Debug)]
pub struct CardHold<K> {
    press: Option<Press<K>>,
    tickets: Tickets,
}

#[derive(Debug)]
struct Press<K> {
    card: K,
    /// Of the time it is held; None once that is over.
    hold: Option<u64>,
}

impl<K> Default for CardHold<K> {
    fn default() -> Self {
        Self {
            press: None,
            tickets: Tickets::default(),
        }
    }
}

impl<K: PartialEq> CardHold<K> {
    /// `card`: the one with focus. None: it has no menu, and opens as the key goes down.
    pub fn press(&mut self, press: CardPress, card: Option<K>) -> Meant {
        match (press, card) {
            (CardPress::Down, None) => Meant::OpenCard,
            (CardPress::Down, Some(card)) => {
                let ticket = self.tickets.issue();
                let hold = Some(ticket);
                self.press = Some(Press { card, hold });
                Meant::Wait(ticket)
            }
            (CardPress::Up, card) => {
                let press = self.press.take().filter(|press| press.hold.is_some());
                if press.is_some_and(|press| card == Some(press.card)) {
                    Meant::OpenCard
                } else {
                    Meant::Nothing
                }
            }
            (CardPress::Off, _) => {
                self.forget();
                Meant::Nothing
            }
            (CardPress::Menu, _) => Meant::OfferMenu,
        }
    }

    /// The time of [`wait`] is over.
    pub fn time_up(&mut self, ticket: u64, card: Option<K>) -> Meant {
        let Some(press) = &mut self.press else {
            return Meant::Nothing;
        };
        let is_held = press.hold.take_if(|hold| *hold == ticket).is_some();
        if is_held && card.as_ref() == Some(&press.card) {
            Meant::OfferMenu
        } else {
            Meant::Nothing
        }
    }

    /// The page has no focus any more: the key comes up elsewhere.
    pub fn forget(&mut self) {
        self.press = None;
    }
}

pub fn wait<Draw, C>(ticket: u64) -> Step<Draw, C> {
    Step::Wait {
        timer: HOLD_TIMER,
        ticket,
        after: HOLD,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CARD: Option<&str> = Some("a");

    fn held() -> (CardHold<&'static str>, u64) {
        let mut hold = CardHold::default();
        let Meant::Wait(ticket) = hold.press(CardPress::Down, CARD) else {
            panic!("a press is timed");
        };
        (hold, ticket)
    }

    #[test]
    fn a_short_press_opens_the_card_as_the_key_goes_up() {
        let (mut hold, ticket) = held();
        assert_eq!(hold.press(CardPress::Up, CARD), Meant::OpenCard);
        // Its time is over later.
        assert_eq!(hold.time_up(ticket, CARD), Meant::Nothing);
        assert_eq!(hold.press(CardPress::Up, CARD), Meant::Nothing);
    }

    #[test]
    fn a_held_press_offers_the_menu_and_its_release_does_nothing() {
        let (mut hold, ticket) = held();
        assert_eq!(hold.time_up(ticket, CARD), Meant::OfferMenu);
        assert_eq!(hold.time_up(ticket, CARD), Meant::Nothing);
        assert_eq!(hold.press(CardPress::Up, CARD), Meant::Nothing);
    }

    #[test]
    fn the_time_of_an_earlier_press_is_not_this_ones() {
        let (mut hold, first) = held();
        hold.press(CardPress::Up, CARD);
        hold.press(CardPress::Down, CARD);
        assert_eq!(hold.time_up(first, CARD), Meant::Nothing);
        assert_eq!(hold.press(CardPress::Up, CARD), Meant::OpenCard);
    }

    #[test]
    fn a_direction_or_the_loss_of_focus_ends_the_press() {
        let end: [fn(&mut CardHold<&'static str>); 2] = [
            |hold| assert_eq!(hold.press(CardPress::Off, CARD), Meant::Nothing),
            CardHold::forget,
        ];
        for end in end {
            let (mut hold, ticket) = held();
            end(&mut hold);
            assert_eq!(hold.time_up(ticket, CARD), Meant::Nothing);
            assert_eq!(hold.press(CardPress::Up, CARD), Meant::Nothing);
        }
    }

    #[test]
    fn a_press_is_for_the_card_it_began_on() {
        for other in [None, Some("b")] {
            let (mut hold, ticket) = held();
            assert_eq!(hold.time_up(ticket, other), Meant::Nothing);
            let (mut hold, _) = held();
            assert_eq!(hold.press(CardPress::Up, other), Meant::Nothing);
        }
    }

    #[test]
    fn a_card_without_a_menu_opens_as_the_key_goes_down() {
        let mut hold = CardHold::<&str>::default();
        assert_eq!(hold.press(CardPress::Down, None), Meant::OpenCard);
        assert_eq!(hold.press(CardPress::Up, None), Meant::Nothing);
    }

    #[test]
    fn menu_offers_at_once() {
        let mut hold = CardHold::default();
        assert_eq!(hold.press(CardPress::Menu, CARD), Meant::OfferMenu);
    }

    #[test]
    fn a_press_is_held_for_half_a_second() {
        let step: Step<(), ()> = wait(3);
        let after = Duration::from_millis(500);
        let (timer, ticket) = (HOLD_TIMER, 3);
        assert_eq!(
            step,
            Step::Wait {
                timer,
                ticket,
                after
            }
        );
    }
}
