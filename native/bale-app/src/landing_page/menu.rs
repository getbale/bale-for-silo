//! The menu of the card with focus, and what its rows do.

use std::sync::Arc;

use bale_core::api::ApiError;
use bale_core::catalog::card::Card;
use bale_core::catalog::edits::{self, Restore};
use bale_core::catalog::landing::Position;
use bale_core::catalog::landing_detail::card_reader;
use bale_core::catalog::rows::Row;
use bale_core::catalog::title::Flag;
use bale_core::title_calls::{FlagArguments, TitleArguments};
use ui::card_press::CardPress;

use super::calls::{Answer, Call, Pressed};
use super::{Feed, LandingPage};
use crate::card_menu::hold::{self, Meant};
use crate::card_menu::{
    CardAction, Entry, dismissal, flag_entries, flags_of, play_entry, play_target, toggled,
};
use crate::host::Request;
use crate::landing_cards::Draw;

impl LandingPage {
    /// The title with focus. A collection's card and Explore all have no menu.
    fn focused_title(&self) -> Option<(&Row, &Arc<Card>, Position)> {
        let (row, column) = self.focused?;
        let section = self.rows().get(row).filter(|row| !row.is_collections())?;
        let card = section.cards.get(column)?;
        Some((section, card, Position::new(row, column)))
    }

    // ---- Select and Menu on a card

    pub(super) fn on_press(&mut self, press: CardPress) {
        let card = self.focused_id();
        let meant = self.hold.press(press, card);
        self.do_what_is_meant(meant);
    }

    pub(super) fn on_hold_over(&mut self, ticket: u64) {
        let card = self.focused_id();
        let meant = self.hold.time_up(ticket, card);
        self.do_what_is_meant(meant);
    }

    /// Of the title with focus.
    fn focused_id(&self) -> Option<String> {
        Some(self.focused_title()?.1.content_id.clone())
    }

    fn do_what_is_meant(&mut self, meant: Meant) {
        match meant {
            Meant::Nothing => {}
            Meant::Wait(ticket) => self.steps.push(hold::wait(ticket)),
            Meant::OpenCard => self.draw(Draw::PressCard),
            Meant::OfferMenu => self.offer_menu(),
        }
    }

    /// The menu is about this card, wherever focus and the rows go meanwhile. A title with a change on its way has none.
    fn offer_menu(&mut self) {
        let Some((row, card, _)) = self.focused_title() else {
            return;
        };
        if self.changing.contains(&card.content_id) {
            return;
        }
        let entries = self.entries(row, card);
        self.pressed = self.pressed();
        self.ask(Request::CardMenu { entries });
    }

    /// In the order of TvMediaCardActions.kt. Only the server's own sections have Play and a dismissal: For You's rows
    /// aren't.
    fn entries(&self, row: &Row, card: &Card) -> Vec<Entry> {
        let is_section = !matches!(self.feed, Feed::ForYou);
        let play = play_entry(card).filter(|_| is_section && row.is_continue_watching());
        let details = Entry {
            action: CardAction::Details,
            label: "Details",
        };
        let dismissal = dismissal(card).filter(|_| is_section && row.is_progress());
        let mut entries = Vec::from_iter(play);
        entries.extend(flag_entries(&flags_of(card)));
        entries.push(details);
        entries.extend(dismissal.map(|(entry, _)| entry));
        entries
    }

    fn pressed(&self) -> Option<Pressed> {
        let (row, card, at) = self.focused_title()?;
        Some(Pressed {
            card: Arc::clone(card),
            landing: Arc::clone(self.landing()?),
            at,
            library: row.library_id.clone(),
        })
    }

    pub(super) fn on_chosen(&mut self, action: CardAction) {
        let Some(pressed) = self.pressed.take() else {
            return;
        };
        match action {
            CardAction::Play => self.ask(Request::Play {
                content_id: play_target(&pressed.card).to_owned(),
                library: pressed.library,
            }),
            CardAction::Details => self.read_details(pressed),
            CardAction::Watched => self.change(pressed, Flag::Watched),
            CardAction::Favorite => self.change(pressed, Flag::Favorite),
            CardAction::Watchlist => self.change(pressed, Flag::Watchlist),
            CardAction::RemoveFromHome => self.dismiss(pressed),
        }
    }

    // ---- Changes

    /// Every card of the title takes the change at once.
    fn change(&mut self, pressed: Pressed, flag: Flag) {
        if !self.begin_change(&pressed) {
            return;
        }
        let (flags, on) = toggled(&flags_of(&pressed.card), flag);
        self.edit(|rows| edits::flags(rows, &flags));
        let id = flags.content_id;
        self.call(Call::Flag {
            pressed,
            flag: FlagArguments { id, flag, on },
        });
    }

    /// HomeViewModel.kt: the card goes once the server took it.
    fn dismiss(&mut self, pressed: Pressed) {
        let Some((_, dismissal)) = dismissal(&pressed.card) else {
            return;
        };
        if self.begin_change(&pressed) {
            self.call(Call::Dismiss { pressed, dismissal });
        }
    }

    /// False: another change of this title is on its way.
    fn begin_change(&mut self, pressed: &Pressed) -> bool {
        let is_first = self.changing.insert(pressed.card.content_id.clone());
        if is_first {
            self.reads.begin_change();
        }
        is_first
    }

    pub(super) fn on_flag_written(
        &mut self,
        pressed: &Pressed,
        flag: Flag,
        answer: Result<Answer, ApiError>,
    ) {
        let is_done = answer.is_ok();
        // Stopped: another viewer came, whose page this isn't.
        if !matches!(answer, Ok(_) | Err(ApiError::Stopped)) {
            let restore = Restore {
                content_id: pressed.card.content_id.clone(),
            };
            self.edit(|rows| edits::restore(rows, &pressed.landing.rows, &restore));
            self.say("Couldn't update that. Try again.");
        }
        self.end_change(pressed, is_done && flag == Flag::Watched);
    }

    pub(super) fn on_dismissed(&mut self, pressed: &Pressed, answer: Result<Answer, ApiError>) {
        let is_done = answer.is_ok();
        match answer {
            Ok(_) => {
                self.edit(|rows| edits::dismiss(rows, &pressed.landing.rows, pressed.at));
                if self.is_open && !self.has_rows() {
                    self.show(false);
                }
            }
            Err(ApiError::Stopped) => {}
            Err(_) => self.say("Couldn't remove that. Try again."),
        }
        self.end_change(pressed, is_done);
    }

    /// `moves_cards`: a library's rows may be others now. Home hears of it from the server.
    fn end_change(&mut self, pressed: &Pressed, moves_cards: bool) {
        self.changing.remove(&pressed.card.content_id);
        let is_library = matches!(self.feed, Feed::Library { .. });
        if self.reads.end_change(moves_cards && is_library) {
            self.read(true);
        }
    }

    fn edit(&mut self, change: impl FnOnce(&[Row]) -> Vec<Row>) {
        let Some(content) = &mut self.content else {
            return;
        };
        let rows = change(&content.landing.rows);
        content.landing = Arc::new(content.landing.with_rows(rows));
        // They aren't an answer's any more: the next one is drawn, whatever it is.
        content.digest = None;
        if self.is_open && self.has_rows() {
            self.show_rows();
        }
    }

    fn say(&mut self, text: &'static str) {
        self.ask(Request::MenuStatus { text: text.into() });
    }

    // ---- Details

    /// The card's own words at once, then its title's with them.
    fn read_details(&mut self, pressed: Pressed) {
        let card = card_reader(&pressed.card, None);
        self.ask(Request::Reader {
            title: card.title,
            facts: card.facts,
            tagline: None,
            text: "Loading details…".to_owned(),
        });
        let ticket = self.tickets.issue();
        self.details = Some(ticket);
        let title = TitleArguments::for_page(pressed.card.content_id.clone(), pressed.library);
        self.call(Call::Details {
            ticket,
            card: pressed.card,
            title,
        });
    }

    pub(super) fn on_details(
        &mut self,
        ticket: u64,
        card: &Card,
        answer: Result<Answer, ApiError>,
    ) {
        if self.details.take_if(|details| *details == ticket).is_none() {
            return;
        }
        let (reader, own) = match answer {
            Ok(Answer::Title(title)) => (card_reader(card, Some(&title)), ""),
            _ => (card_reader(card, None), "Couldn't load details. Try again."),
        };
        self.ask(Request::UpdateReader {
            title: reader.title,
            facts: reader.facts,
            tagline: reader.tagline,
            text: reader.synopsis.unwrap_or_else(|| own.to_owned()),
        });
    }
}
