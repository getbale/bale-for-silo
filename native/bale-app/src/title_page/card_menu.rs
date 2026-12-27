//! The menu of a card on a title's page: of an episode, or of another title.

use bale_core::catalog::edits::{Flags, Restore};
use bale_core::title_page::{self, CardFacts};

use super::{Answer, Call, Step, TitlePage};
use crate::card_menu::flags::{CardAnswer, CardCall, FlagMenu, HasFlagMenu, Subject};
use crate::detail_cards::Draw;

impl HasFlagMenu for TitlePage {
    fn flag_menu(&mut self) -> &mut FlagMenu {
        &mut self.card_menu
    }

    fn menu_subject(&self) -> Option<Subject> {
        match self.focused_card()? {
            CardFacts::Title { card, .. } => Subject::title(card),
            CardFacts::Episode(episode) => {
                Some(Subject::episode(&episode.content_id, episode.played))
            }
            _ => None,
        }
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

    fn set_flags(&mut self, flags: Flags) {
        self.tell(title_page::Event::CardFlags {
            id: flags.content_id,
            watchlist: flags.in_watchlist,
            favorite: flags.favorite,
            played: flags.played,
            clear_progress: flags.clear_progress,
        });
    }

    fn restore_flags(&mut self, restore: Restore) {
        self.tell(title_page::Event::CardRestore {
            id: restore.content_id,
        });
    }

    fn episode_watched(&mut self, content_id: String) {
        self.tell(title_page::Event::CardWatched { id: content_id });
    }

    fn push(&mut self, step: Step) {
        self.steps.push(step);
    }
}
