//! The card menu of the pages whose cards have nothing but the viewer's flags in it: the grids, a person's page, Search, the
//! Calendar and the title pages. A page says which card has focus, and changes what it shows; the rest is here, once for all
//! of them.

use std::collections::HashSet;

use bale_core::api::{Api, ApiError};
use bale_core::catalog::card::Card;
use bale_core::catalog::edits::{Flags, Restore};
use bale_core::catalog::title::Flag;
use bale_core::session_memory::Memory;
use bale_core::title_calls::{
    self, FavoriteArguments, FlagArguments, TitleArguments, TitleMemory, Write,
};
use ui::card_press::CardPress;

use super::hold::{self, CardHold, HOLD_TIMER, Meant};
use super::{CardAction, Entry, flag_entries, flags_of, toggled};
use crate::failure_text::failure_text;
use crate::host::{Request, Told};
use crate::page::{self, Page, Step, Tickets};

/// What a card stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Title,
    /// Of the Calendar, which says no more of it than whether it was watched.
    Release,
    /// Of a season, whose list doesn't say whether it is a favourite. It has no row for the Watchlist
    /// (TvDetailEpisodeRail.kt).
    Episode,
}

/// The card that a menu is about, as it was when the menu was asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct Subject {
    pub kind: Kind,
    pub flags: Flags,
}

impl Subject {
    /// None: a collection's card has no menu.
    pub fn title(card: &Card) -> Option<Self> {
        card.collection.is_none().then(|| Self {
            kind: Kind::Title,
            flags: flags_of(card),
        })
    }

    pub fn episode(content_id: &str, played: bool) -> Self {
        Self {
            kind: Kind::Episode,
            flags: Flags {
                content_id: content_id.to_owned(),
                in_watchlist: false,
                favorite: false,
                played,
                clear_progress: false,
            },
        }
    }

    fn id(&self) -> &str {
        &self.flags.content_id
    }

    fn entries(&self) -> Vec<Entry> {
        let entries = flag_entries(&self.flags).into_iter();
        let has_watchlist = self.kind != Kind::Episode;
        entries
            .filter(|entry| has_watchlist || entry.action != CardAction::Watchlist)
            .collect()
    }
}

/// What the menu asks the server.
#[derive(Clone, Debug, PartialEq)]
pub enum CardCall {
    /// The flags that the page doesn't have.
    Read { ticket: u64, subject: Subject },
    Change {
        subject: Subject,
        flag: FlagArguments,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CardAnswer {
    Flags { in_watchlist: bool, favorite: bool },
    Written,
}

impl CardCall {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Read { .. } => "a card's flags",
            Self::Change { .. } => "a card's change",
        }
    }

    pub fn make(&self, api: Api, memory: &Memory) -> Result<CardAnswer, ApiError> {
        match self {
            Self::Read { subject, .. } => read_flags(api, memory, subject),
            Self::Change { flag, .. } => {
                title_calls::set_flag(api, flag).map(|()| CardAnswer::Written)
            }
        }
    }

    pub fn begin_write(&self, titles: &TitleMemory) -> Option<Write> {
        self.is_change().then(|| titles.begin_flag())
    }

    /// A change goes on when the viewer leaves, and the page takes how it ends.
    pub fn is_change(&self) -> bool {
        matches!(self, Self::Change { .. })
    }
}

fn read_flags(api: Api, memory: &Memory, subject: &Subject) -> Result<CardAnswer, ApiError> {
    let id = subject.id().to_owned();
    if subject.kind == Kind::Episode {
        let favorite = title_calls::is_favorite(api, &FavoriteArguments { id })?;
        let in_watchlist = false;
        return Ok(CardAnswer::Flags {
            in_watchlist,
            favorite,
        });
    }
    let title = memory
        .titles
        .title(api, &TitleArguments::for_page(id, None))?;
    Ok(CardAnswer::Flags {
        in_watchlist: title.flags.in_watchlist,
        favorite: title.flags.is_favorite,
    })
}

/// A page's menu and the changes made in it.
#[derive(Debug, Default)]
pub struct FlagMenu {
    hold: CardHold<String>,
    /// It opens once this card's flags are read.
    coming: Option<(u64, String)>,
    /// It is open, about this card.
    open: Option<Subject>,
    /// The titles whose change is on its way: their menu doesn't open meanwhile.
    changing: HashSet<String>,
    tickets: Tickets,
}

impl FlagMenu {
    /// The host's focus left the page.
    pub fn lose_focus(&mut self) {
        self.hold.forget();
    }

    /// The page left the screen, and its menu with it. A change goes on.
    pub fn leave(&mut self) {
        self.hold.forget();
        self.coming = None;
        self.open = None;
    }
}

/// A page with such a menu.
pub trait HasFlagMenu: Page {
    fn flag_menu(&mut self) -> &mut FlagMenu;

    /// The card with focus; None: it has no menu, or no card has focus.
    fn menu_subject(&self) -> Option<Subject>;

    /// The change of the drawn page that opens the card with focus.
    fn press_card() -> Self::Draw;

    fn card_call(call: CardCall) -> Self::Call;

    /// None: it is the answer to a call of the page's own.
    fn card_answer(answer: <Self::Call as page::Call>::Answer) -> Option<CardAnswer>;

    /// Every card of the title shows these, and is drawn again if it is on screen.
    fn set_flags(&mut self, flags: Flags);

    /// The server refused the last ones.
    fn restore_flags(&mut self, restore: Restore);

    /// The server took it that this episode was watched, or not.
    fn episode_watched(&mut self, _content_id: String) {}

    fn push(&mut self, step: Step<Self::Draw, Self::Call>);

    // ---- The same for every page

    fn card_pressed(&mut self, press: CardPress) {
        // A menu that is on its way goes with a second Menu, and Select is the card's again.
        let is_coming = self.flag_menu().coming.is_some();
        if is_coming && press == CardPress::Menu {
            self.flag_menu().coming = None;
            return self.push(Step::Ask(Request::CloseMenu));
        }
        let card = self.menu_subject().filter(|_| !is_coming);
        let card = card.map(|subject| subject.flags.content_id);
        let meant = self.flag_menu().hold.press(press, card);
        self.do_what_is_meant(meant);
    }

    /// False: it was another timer.
    fn hold_is_over(&mut self, timer: u8, ticket: u64) -> bool {
        if timer != HOLD_TIMER {
            return false;
        }
        let card = self.menu_subject().map(|subject| subject.flags.content_id);
        let meant = self.flag_menu().hold.time_up(ticket, card);
        self.do_what_is_meant(meant);
        true
    }

    fn do_what_is_meant(&mut self, meant: Meant) {
        match meant {
            Meant::Nothing => {}
            Meant::Wait(ticket) => self.push(hold::wait(ticket)),
            Meant::OpenCard => self.push(Step::Draw(Self::press_card())),
            Meant::OfferMenu => self.offer_menu(),
        }
    }

    fn offer_menu(&mut self) {
        let Some(subject) = self.menu_subject() else {
            return;
        };
        let menu = self.flag_menu();
        if menu.coming.is_some() || menu.changing.contains(subject.id()) {
            return;
        }
        if subject.kind == Kind::Title {
            return self.open_menu(subject);
        }
        let ticket = menu.tickets.issue();
        menu.coming = Some((ticket, subject.id().to_owned()));
        self.push(Step::Ask(Request::CardMenuComes));
        let call = CardCall::Read { ticket, subject };
        self.push(Step::Call(Self::card_call(call)));
    }

    fn open_menu(&mut self, subject: Subject) {
        let entries = subject.entries();
        self.flag_menu().open = Some(subject);
        self.push(Step::Ask(Request::CardMenu { entries }));
    }

    /// False: it is something else.
    fn told_of_menu(&mut self, told: &Told) -> bool {
        match told {
            Told::CardChosen { action } => {
                if let Some(subject) = self.flag_menu().open.take() {
                    self.change(subject, *action);
                }
            }
            Told::CardMenuLeft => {
                let menu = self.flag_menu();
                (menu.coming, menu.open) = (None, None);
            }
            _ => return false,
        }
        true
    }

    /// Every card of the title takes the change at once.
    fn change(&mut self, subject: Subject, action: CardAction) {
        let flag = match action {
            CardAction::Watched => Flag::Watched,
            CardAction::Favorite => Flag::Favorite,
            CardAction::Watchlist => Flag::Watchlist,
            // Of a landing.
            CardAction::Play | CardAction::Details | CardAction::RemoveFromHome => return,
        };
        let id = subject.id().to_owned();
        if !self.flag_menu().changing.insert(id.clone()) {
            return;
        }
        let (flags, on) = toggled(&subject.flags, flag);
        self.set_flags(flags);
        let flag = FlagArguments { id, flag, on };
        let call = CardCall::Change { subject, flag };
        self.push(Step::Call(Self::card_call(call)));
    }

    fn card_answered(
        &mut self,
        call: CardCall,
        answer: Result<<Self::Call as page::Call>::Answer, ApiError>,
    ) {
        let answer = answer.and_then(|answer| {
            let answer = Self::card_answer(answer);
            answer.ok_or(ApiError::Unreadable)
        });
        match call {
            CardCall::Read { ticket, subject } => self.on_flags_read(ticket, subject, answer),
            CardCall::Change { subject, flag } => self.on_changed(&subject, flag.flag, answer),
        }
    }

    fn on_flags_read(
        &mut self,
        ticket: u64,
        mut subject: Subject,
        answer: Result<CardAnswer, ApiError>,
    ) {
        let coming = &mut self.flag_menu().coming;
        if coming
            .take_if(|(waits_for, _)| *waits_for == ticket)
            .is_none()
        {
            return;
        }
        if let Ok(CardAnswer::Flags {
            in_watchlist,
            favorite,
        }) = answer
        {
            (subject.flags.in_watchlist, subject.flags.favorite) = (in_watchlist, favorite);
            return self.open_menu(subject);
        }
        self.push(Step::Ask(Request::CloseMenu));
        // Stopped: another viewer came, whose page this isn't.
        if !matches!(answer, Err(ApiError::Stopped)) {
            self.say("Couldn't load card actions. Try again.".to_owned());
        }
    }

    fn on_changed(&mut self, subject: &Subject, flag: Flag, answer: Result<CardAnswer, ApiError>) {
        let content_id = subject.id().to_owned();
        self.flag_menu().changing.remove(&content_id);
        match answer {
            Ok(_) => {
                if subject.kind == Kind::Episode && flag == Flag::Watched {
                    self.episode_watched(content_id);
                }
            }
            Err(ApiError::Stopped) => {}
            Err(error) => {
                self.restore_flags(Restore { content_id });
                let why = failure_text(&error, "Try again.");
                self.say(format!("Couldn't update. {why}"));
            }
        }
    }

    fn say(&mut self, text: String) {
        self.push(Step::Ask(Request::MenuStatus { text: text.into() }));
    }
}

#[cfg(test)]
mod tests;
