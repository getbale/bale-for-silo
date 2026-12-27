//! Select and Menu on the cards of a drawn page, and the menu they open.

use bale_core::api::ApiError;
use bale_core::catalog::edits::Flags;
use ui::card_press::CardPress;
use ui::{calendar_content, detail_content, grid_content, landing_content};

use super::{Library, Screen, Visit};
use crate::card_menu::CardAction;
use crate::card_menu::flags::HasFlagMenu;
use crate::card_menu::hold::HOLD_TIMER;
use crate::host::{Request, Told};
use crate::page::{self, Call, Page};

/// What a drawn page with cards tells of a press.
pub trait Pressed {
    fn press(press: CardPress) -> Self;
}

macro_rules! pressed {
    ($($page:ident)*) => {
        $(impl Pressed for $page::Event {
            fn press(press: CardPress) -> Self {
                Self::Press(press)
            }
        })*
    };
}

pressed!(calendar_content detail_content grid_content landing_content);

impl<P: Page, S: Screen<Draw = P::Draw, Told = P::Drawn>, L: Library> Visit<P, S, L>
where
    P::Drawn: Pressed,
{
    pub fn press_card(&mut self, press: CardPress) {
        assert!(self.screen.times_cards(), "the drawn page has the keys");
        self.drawn(P::Drawn::press(press));
    }

    /// The card with focus is held for its menu.
    pub fn hold_card(&mut self) {
        self.press_card(CardPress::Down);
        self.time_up_of(HOLD_TIMER);
    }

    /// The rows of the menu that the page asks for last; None: it closed or isn't there.
    pub fn card_menu(&self) -> Option<Vec<&'static str>> {
        let mut requests = self.asked.iter().rev();
        requests.find_map(|request| match request {
            Request::CardMenu { entries } => {
                Some(Some(entries.iter().map(|entry| entry.label).collect()))
            }
            Request::CloseMenu => Some(None),
            _ => None,
        })?
    }

    /// What Menu offers for the card with focus; it is left again.
    pub fn offered(&mut self) -> Option<Vec<&'static str>> {
        self.asked.clear();
        self.press_card(CardPress::Menu);
        let rows = self.card_menu();
        self.asked.clear();
        self.told(Told::CardMenuLeft);
        rows
    }

    /// Chooses a row of the open menu: the menu had the focus, and the page gets it back before it hears of the choice.
    pub fn choose_action(&mut self, action: CardAction) {
        assert!(self.card_menu().is_some(), "{:?}", self.asked);
        self.asked.clear();
        self.step(page::Event::HostFocus(false));
        self.step(page::Event::HostFocus(true));
        self.told(Told::CardChosen { action });
    }

    /// Opens the menu of the card with focus and chooses this.
    pub fn change_card(&mut self, action: CardAction) {
        self.press_card(CardPress::Menu);
        self.choose_action(action);
    }

    /// What the page said last about a card's menu.
    pub fn menu_status(&self) -> Option<&str> {
        let mut requests = self.asked.iter().rev();
        requests.find_map(|request| match request {
            Request::MenuStatus { text } => Some(&**text),
            _ => None,
        })
    }

    /// The change of a card that waits for the server gets this answer.
    pub fn fail_change(&mut self, error: ApiError) {
        let mut waiting = self.waiting.iter();
        let index = waiting.position(|call| call.name() == "a card's change");
        self.fail_at(index.expect("a change is on its way"), error);
    }
}

impl<P: HasFlagMenu, S, L> Visit<P, S, L> {
    /// The flags of the card with focus, as its menu would have them; None: it has no menu.
    pub fn card_flags(&self) -> Option<Flags> {
        Some(self.page.menu_subject()?.flags)
    }
}
