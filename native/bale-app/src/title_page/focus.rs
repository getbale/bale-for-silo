//! Focus on a title's page, and what comes once it has rested somewhere.

use std::time::Duration;

use bale_core::catalog::title_json::SectionKind;
use bale_core::title_calls::TitleArguments;
use bale_core::title_page::{self, CardFacts, CardSpot, Spot};
use ui::detail_event::{About, Subject};
use ui::detail_page::ActionKind;

use super::{Step, TitlePage, drawing};
use crate::card_menu::flags::HasFlagMenu;
use crate::host::{Request, place_in_rows};
use crate::page::REST;

/// How long a season's tab keeps focus before the page shows the season (PM-Series-2, TM-10).
const DWELL: Duration = Duration::from_millis(70);

/// How long a screen reader's viewer waits for the episode in Play's name (SR-4).
const NAME_WAIT: Duration = Duration::from_secs(1);

/// The page's timers.
pub(super) const REST_TIMER: u8 = 0;
pub(super) const DWELL_TIMER: u8 = 1;
pub(super) const NAME_TIMER: u8 = 2;

/// What a screen reader hears of it.
pub fn focus_on_page(subject: &Subject) -> Request {
    // The first of all is above the sections: `Subject::first`.
    const HIGHEST: i32 = -5;
    let number = |place: i32| usize::try_from(place).unwrap_or_default();
    let place = place_in_rows(number(subject.first - HIGHEST), number(subject.second));
    let name = subject.name.clone();
    match subject.in_row.clone() {
        Some(in_row) => Request::FocusedCard {
            place,
            name,
            in_row,
        },
        None => Request::Focused {
            index: Some(place),
            name,
        },
    }
}

impl TitlePage {
    pub(super) fn on_focus(&mut self, subject: Subject) {
        self.tell_reader(&subject);
        self.tell(title_page::Event::Focus(spot(&subject)));
        (self.rest, self.dwell) = (None, None);
        match &subject.about {
            About::Card { item: Some(_), .. } => {
                let ticket = self.tickets.issue();
                self.rest = Some(ticket);
                self.wait(REST_TIMER, ticket, REST);
            }
            // PM-Series-2: a season's tab shows its season once focus has rested on it.
            About::Tab(tab) => {
                let ticket = self.tickets.issue();
                self.dwell = Some((ticket, *tab));
                self.wait(DWELL_TIMER, ticket, DWELL);
            }
            _ => {}
        }
        self.focused = Some(subject);
    }

    /// SR-4: Play is heard once, with the episode in its name.
    fn tell_reader(&mut self, subject: &Subject) {
        let is_play = subject.about == About::Action(ActionKind::Play.name());
        if !is_play || !self.title.awaits_episode() {
            self.unnamed = None;
            self.ask(focus_on_page(subject));
        } else if self.unnamed.is_none() {
            let ticket = self.tickets.issue();
            self.unnamed = Some(ticket);
            self.wait(NAME_TIMER, ticket, NAME_WAIT);
        }
    }

    pub(super) fn on_time_up(&mut self, timer: u8, ticket: u64) {
        if self.hold_is_over(timer, ticket) {
            return;
        }
        match timer {
            DWELL_TIMER => {
                let dwell = self.dwell.take_if(|(waits_for, _)| *waits_for == ticket);
                if let Some((_, tab)) = dwell {
                    self.tell(title_page::Event::Rested { tab });
                }
            }
            NAME_TIMER => {
                let waits = self.unnamed.take_if(|unnamed| *unnamed == ticket);
                let play = waits.and(self.focused.as_ref()).map(focus_on_page);
                self.steps.extend(play.map(Step::Ask));
            }
            _ => {
                if self.rest.take_if(|rest| *rest == ticket).is_some() {
                    self.read_ahead();
                }
            }
        }
    }

    /// PM-Grid-4: focus has rested on a card. The page itself reads the title of an episode it rests on.
    fn read_ahead(&mut self) {
        if let Some(CardFacts::Title { card, .. }) = self.focused_card()
            && card.collection.is_none()
        {
            let title = TitleArguments::for_page(card.content_id.clone(), None);
            self.steps.push(Step::ReadAhead(title));
        }
    }

    pub(super) fn focused_card(&self) -> Option<CardFacts<'_>> {
        let (row, item) = card_of(self.focused.as_ref()?)?;
        self.title.card(row, item)
    }
}

/// The row and the id of a card.
pub(super) fn card_of(subject: &Subject) -> Option<(SectionKind, &str)> {
    match &subject.about {
        About::Card {
            row: Some(row),
            item: Some(item),
            ..
        } => Some((drawing::row_named(row)?, item)),
        _ => None,
    }
}

/// Where focus is, as bale-core's page has it; None on the error's button.
fn spot(subject: &Subject) -> Option<Spot> {
    Some(match &subject.about {
        About::Card {
            row,
            item,
            column,
            slot,
        } => Spot::Card(CardSpot {
            row: drawing::row_named(row.as_deref()?)?,
            // The facts have none.
            item: item.clone().unwrap_or_default(),
            column: *column,
            slot: *slot,
        }),
        About::Action(kind) => Spot::Action((*kind).to_owned()),
        About::Tab(tab) => Spot::Tab(*tab),
        About::Synopsis => Spot::Synopsis,
        About::Nothing => return None,
    })
}
