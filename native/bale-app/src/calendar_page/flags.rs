//! What the card menu shows and sets of a release. The cards themselves show none of it.

use bale_core::calendar_calls;
use bale_core::catalog::edits::{Flags, Restore};

use super::{Answer, CalendarPage, Call, Draw, Step};
use crate::card_menu::flags::{CardAnswer, CardCall, FlagMenu, HasFlagMenu, Kind, Subject};

/// What the card menu shows of a title.
#[derive(Clone, Copy, Default)]
struct CardFlags {
    in_watchlist: bool,
    favorite: bool,
    played: bool,
}

/// The flags the card menu set, and those from before, for when the server refuses them.
pub struct SetFlags {
    now: CardFlags,
    before: CardFlags,
}

impl CalendarPage {
    /// The flags of a title: what the menu set, else what the calendar says.
    fn flags_of(&self, card: &calendar_calls::Card) -> CardFlags {
        let set = self.flags.get(card.id());
        set.map_or_else(
            || CardFlags {
                played: card.is_played(),
                ..CardFlags::default()
            },
            |set| set.now,
        )
    }
}

impl HasFlagMenu for CalendarPage {
    fn flag_menu(&mut self) -> &mut FlagMenu {
        &mut self.card_menu
    }

    fn menu_subject(&self) -> Option<Subject> {
        // Nothing under the picker has one.
        let index = self.card.filter(|_| self.picker.is_none())?;
        let release = self.shown_cards().get(index)?;
        let set = self.flags_of(release);
        Some(Subject {
            kind: Kind::Release,
            flags: Flags {
                content_id: release.id().to_owned(),
                in_watchlist: set.in_watchlist,
                favorite: set.favorite,
                played: set.played,
                clear_progress: false,
            },
        })
    }

    fn press_card() -> Draw {
        Draw::PressCard
    }

    fn card_call(call: CardCall) -> Call {
        Call::Card(call)
    }

    fn card_answer(answer: Answer) -> Option<CardAnswer> {
        match answer {
            Answer::Card(answer) => Some(answer),
            _ => None,
        }
    }

    /// The cards look the same with any flags: only the menu shows them.
    fn set_flags(&mut self, flags: Flags) {
        let id = flags.content_id;
        let now = CardFlags {
            in_watchlist: flags.in_watchlist,
            favorite: flags.favorite,
            played: flags.played,
        };
        let mut cards = self.shown_cards().iter();
        let Some(card) = cards.find(|card| card.id() == id) else {
            return;
        };
        let before = self.flags_of(card);
        self.flags.insert(id, SetFlags { now, before });
    }

    /// The server refused the last ones.
    fn restore_flags(&mut self, restore: Restore) {
        if let Some(set) = self.flags.get_mut(&restore.content_id) {
            set.now = set.before;
        }
    }

    fn push(&mut self, step: Step) {
        self.steps.push(step);
    }
}
