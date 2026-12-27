//! What a grid page asks the server.

use bale_core::api::{Api, ApiError};
use bale_core::catalog::grid_list::{Ask, Read};
use bale_core::grid_calls::{self, Cards, FacetArguments, Facets};
use bale_core::session_memory::Memory;
use bale_core::title_calls::{TitleMemory, Write};

use crate::card_grid::Draw;
use crate::card_menu::flags::{CardAnswer, CardCall};
use crate::page;

pub type Event = page::Event<ui::grid_content::Event, Call>;
pub type Step = page::Step<Draw, Call>;

#[derive(Debug, PartialEq)]
pub enum Call {
    /// The next cards of the list with this number.
    Cards { serial: u64, cards: Cards, ask: Ask },
    /// The values the Filter menu offers.
    Facets {
        ticket: u64,
        arguments: FacetArguments,
    },
    /// The flags set on a title's page are saved.
    Settle,
    /// Of a card's menu.
    Card(CardCall),
}

#[derive(Debug)]
pub enum Answer {
    Cards(Read),
    Facets(Facets),
    Settled,
    Card(CardAnswer),
}

impl page::Call for Call {
    type Answer = Answer;

    fn name(&self) -> &'static str {
        match self {
            Self::Cards { .. } => "a page of cards",
            Self::Facets { .. } => "the filters",
            Self::Settle => "the writes before a return",
            Self::Card(call) => call.name(),
        }
    }

    fn make(&self, api: Api, memory: &Memory) -> Result<Answer, ApiError> {
        match self {
            Self::Cards { cards, ask, .. } => grid_calls::read(api, cards, ask).map(Answer::Cards),
            Self::Facets { arguments, .. } => {
                grid_calls::facets(api, arguments).map(Answer::Facets)
            }
            Self::Settle => {
                memory.titles.settle();
                Ok(Answer::Settled)
            }
            Self::Card(call) => call.make(api, memory).map(Answer::Card),
        }
    }

    fn begin_write(&self, titles: &TitleMemory) -> Option<Write> {
        match self {
            Self::Card(call) => call.begin_write(titles),
            _ => None,
        }
    }

    fn outlives_the_visit(&self) -> bool {
        matches!(self, Self::Card(call) if call.is_change())
    }
}
