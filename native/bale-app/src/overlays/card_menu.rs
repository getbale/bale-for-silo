//! The menu of the card with focus ([`Request::CardMenu`]), beside the card. It has one level, and closes on every answer: the
//! page hears what was chosen when it has the focus again.
//!
//! [`Request::CardMenu`]: crate::host::Request::CardMenu

use ui::input::Press;

use super::menu::{self, OpenMenu};
use super::menu_places::Spot;
use super::open::{Asker, What, is_back};
use super::{Overlays, Step};
use crate::card_menu::Entry;
use crate::host::Told;

/// A menu that will follow, or whose card is being found ([`Step::FindCard`]).
pub struct Coming {
    number: u64,
    asker: Asker,
    /// Beside the card that had focus when the menu was asked for: focus may move while the page reads what is in it.
    spot: Option<Spot>,
    entries: Option<Vec<Entry>>,
}

impl Coming {
    pub(super) fn is_of(&self, asker: Asker) -> bool {
        self.asker == asker
    }
}

/// Back, and the button that opens the menu.
pub fn closes_card_menu(key: i32) -> bool {
    const APPLICATION: i32 = 93;
    const GAMEPAD_MENU: i32 = 207;
    is_back(key) || matches!(key, APPLICATION | GAMEPAD_MENU)
}

impl Overlays {
    pub(super) fn card_menu_comes(&mut self, number: u64, asker: Asker) -> Vec<Step> {
        self.find_card(number, asker, None)
    }

    pub(super) fn show_card_menu(
        &mut self,
        number: u64,
        asker: Asker,
        entries: Vec<Entry>,
    ) -> Vec<Step> {
        let coming = self.coming_card.take_if(|coming| coming.is_of(asker));
        match coming.and_then(|coming| coming.spot) {
            Some(spot) => self.open_card_menu(number, asker, &entries, spot),
            None => self.find_card(number, asker, Some(entries)),
        }
    }

    fn find_card(&mut self, number: u64, asker: Asker, entries: Option<Vec<Entry>>) -> Vec<Step> {
        self.coming_card = Some(Coming {
            number,
            asker,
            spot: None,
            entries,
        });
        vec![Step::FindCard { number }]
    }

    /// The page whose card [`Step::FindCard`] is about.
    pub fn asker_of_card(&self, number: u64) -> Option<u64> {
        let coming = self.coming_card.as_ref()?;
        match coming.asker {
            Asker::Page(app) if coming.number == number => Some(app),
            _ => None,
        }
    }

    /// [`Step::FindCard`]'s answer. A page without a place for the card has the menu at its left edge, as wide as the window.
    pub(super) fn card_found(&mut self, number: u64, art: Option<[f32; 4]>) -> Vec<Step> {
        let Some(window) = self.window else {
            return Vec::new();
        };
        let [left, top, width, _] = art.unwrap_or([0.0, 0.0, window.width, 0.0]);
        let spot = Spot::Card { left, top, width };
        let Some(coming) = self
            .coming_card
            .as_mut()
            .filter(|coming| coming.number == number)
        else {
            return Vec::new();
        };
        coming.spot = Some(spot);
        let (asker, entries) = (coming.asker, coming.entries.take());
        let Some(entries) = entries else {
            return Vec::new();
        };
        self.coming_card = None;
        self.open_card_menu(number, asker, &entries, spot)
    }

    /// What was said of the last menu goes.
    fn open_card_menu(
        &mut self,
        number: u64,
        asker: Asker,
        entries: &[Entry],
        spot: Spot,
    ) -> Vec<Step> {
        let mut steps = self.status.clear();
        let menu = What::Menu(OpenMenu::of_card(entries, spot));
        steps.extend(self.show(number, asker, menu));
        steps
    }

    pub(super) fn is_card_menu_open(&self) -> bool {
        let open = self.open.as_ref();
        open.is_some_and(|open| matches!(&open.what, What::Menu(menu) if menu.is_of_card()))
    }

    /// It closes as the key goes down.
    pub(super) fn card_menu_key(&mut self, press: Press) -> Vec<Step> {
        if press.is_down && !press.is_repeat {
            self.leave_card_menu()
        } else {
            Vec::new()
        }
    }

    pub(super) fn leave_card_menu(&mut self) -> Vec<Step> {
        let Some(asker) = self.open.as_ref().map(|open| open.asker) else {
            return Vec::new();
        };
        let mut steps = self.close();
        steps.extend(menu::tell(asker, Told::CardMenuLeft));
        steps
    }

    /// Back while the page still reads what is in the menu. None: no menu is on its way.
    pub(super) fn leave_coming_menu(&mut self) -> Option<Vec<Step>> {
        let coming = self.coming_card.take()?;
        Some(menu::tell(coming.asker, Told::CardMenuLeft))
    }

    /// A key while the page has the focus. True: it is for a menu that is on its way, and the page doesn't get it.
    pub fn key_of_page(&mut self, press: Press) -> (bool, Vec<Step>) {
        if self.coming_card.is_none() || !is_back(press.key) || !press.is_down {
            return (false, Vec::new());
        }
        let left = (!press.is_repeat).then(|| self.leave_coming_menu());
        (true, left.flatten().unwrap_or_default())
    }
}
