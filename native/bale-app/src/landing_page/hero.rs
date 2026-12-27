//! The hero of the card that focus rests on: its title's scores and credit, an episode's from its series.

use std::sync::Arc;

use bale_core::api::ApiError;
use bale_core::catalog::card::Card;
use bale_core::catalog::landing::Position;
use bale_core::catalog::landing_detail;
use bale_core::catalog::title::Title;
use bale_core::title_calls::TitleArguments;

use super::calls::{Answer, Call};
use super::{LandingPage, Step};
use crate::landing_cards::{Draw, HeroUpdate};

/// What is being read for the hero.
pub(super) struct Hero {
    ticket: u64,
    card: Arc<Card>,
    library: Option<String>,
    /// The card's own title once it is here: then its series is being read.
    episode: Option<Arc<Title>>,
}

impl LandingPage {
    /// The card's title is read, and with it those around: their heroes come next, and a press opens their pages.
    pub(super) fn read_hero(&mut self, row: usize, column: usize, id: &str) {
        let at = Position::new(row, column);
        let Some(landing) = self.landing().cloned() else {
            return;
        };
        let Some(section) = landing.rows.get(row) else {
            return;
        };
        let card = section.cards.get(column);
        let Some(card) = card.filter(|card| card.content_id == id) else {
            return;
        };
        let library = &section.library_id;
        self.steps.extend(
            landing.around(at).into_iter().map(|id| {
                Step::ReadAhead(TitleArguments::for_page(id.to_owned(), library.clone()))
            }),
        );
        self.hero = None;
        if card.collection.is_none() {
            self.read_title(card.content_id.clone(), card.clone(), library.clone(), None);
        }
    }

    fn read_title(
        &mut self,
        id: String,
        card: Arc<Card>,
        library: Option<String>,
        episode: Option<Arc<Title>>,
    ) {
        let ticket = self.tickets.issue();
        let title = TitleArguments::for_page(id, library.clone());
        self.hero = Some(Hero {
            ticket,
            card,
            library,
            episode,
        });
        self.call(Call::Title { ticket, title });
    }

    /// Without an answer the hero keeps what the card says.
    pub(super) fn on_hero_title(&mut self, ticket: u64, answer: Result<Answer, ApiError>) {
        let (Some(hero), Ok(Answer::Title(title))) =
            (self.hero.take_if(|hero| hero.ticket == ticket), answer)
        else {
            return;
        };
        if let Some(episode) = &hero.episode {
            if title.is_series() {
                self.add_to_hero(&hero.card, episode, Some(&title));
            }
            return;
        }
        self.add_to_hero(&hero.card, &title, None);
        if let Some(series) = title.series_entry() {
            let id = series.series_id.to_owned();
            self.read_title(id, hero.card, hero.library, Some(title));
        }
    }

    fn add_to_hero(&mut self, card: &Card, title: &Title, series: Option<&Title>) {
        let additions = landing_detail::additions(card, title, series);
        let update = HeroUpdate::of_title(&card.content_id, additions);
        self.draw(Draw::Hero(update));
    }
}
