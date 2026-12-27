//! What the card menu shows and sets of a release. The cards themselves show none of it.

use bale_core::calendar_calls;
use bale_core::catalog::card::Card;
use bale_core::catalog::edits::{Flags, Restore};

use super::CalendarPage;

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

    /// The card with focus, as its menu takes it. Nothing under the picker has one.
    pub(super) fn card_with_focus(&self) -> Option<Card> {
        let index = self.card.filter(|_| self.picker.is_none())?;
        let release = self.shown_cards().get(index)?;
        let flags = self.flags_of(release);
        Some(Card {
            content_id: release.id().to_owned(),
            kind: release.kind().to_owned(),
            title: release.title().to_owned(),
            in_watchlist: flags.in_watchlist,
            favorite: flags.favorite,
            played: flags.played,
            ..Card::default()
        })
    }

    /// The cards look the same with any flags: only the menu shows them.
    pub(super) fn set_flags(&mut self, flags: Flags) {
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
    pub(super) fn restore_flags(&mut self, restore: &Restore) {
        if let Some(set) = self.flags.get_mut(&restore.content_id) {
            set.now = set.before;
        }
    }
}
