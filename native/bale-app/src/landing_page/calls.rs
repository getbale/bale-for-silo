//! What the page asks the server.

use std::sync::Arc;

use bale_core::api::{Api, ApiError};
use bale_core::catalog::card::Card;
use bale_core::catalog::landing::{Landing, Position};
use bale_core::catalog::title::Title;
use bale_core::landing_calls::{
    self, DismissArguments, ForYouArguments, HomeArguments, LandingAnswer, LibraryArguments,
};
use bale_core::session_memory::Memory;
use bale_core::title_calls::{self, FlagArguments, TitleArguments, TitleMemory, Write};

use super::home_reads::Read;
use crate::page;

/// The card a menu was opened on. The rows are those it was in then: a change starts from its place in them, and a refused
/// one goes back to them.
#[derive(Clone, Debug)]
pub struct Pressed {
    pub card: Arc<Card>,
    pub landing: Arc<Landing>,
    pub at: Position,
    /// The library its row opens titles in.
    pub library: Option<String>,
}

#[derive(Debug)]
pub enum Call {
    Home {
        read: Read,
        home: HomeArguments,
    },
    Library(LibraryArguments),
    ForYou(ForYouArguments),
    /// What a card's title says, for its hero.
    Title {
        ticket: u64,
        title: TitleArguments,
    },
    /// The same for the reader over the page.
    Details {
        ticket: u64,
        card: Arc<Card>,
        title: TitleArguments,
    },
    Flag {
        pressed: Pressed,
        flag: FlagArguments,
    },
    Dismiss {
        pressed: Pressed,
        dismissal: DismissArguments,
    },
}

#[derive(Debug)]
pub enum Answer {
    Rows(LandingAnswer),
    Title(Arc<Title>),
    Written,
}

impl page::Call for Call {
    type Answer = Answer;

    fn name(&self) -> &'static str {
        match self {
            Self::Home { .. } => "Home's rows",
            Self::Library(_) => "a library's rows",
            Self::ForYou(_) => "the recommendations",
            Self::Title { .. } => "a card's title",
            Self::Details { .. } => "a card's details",
            Self::Flag { .. } => "a card's change",
            Self::Dismiss { .. } => "a dismissal",
        }
    }

    fn make(&self, api: Api, memory: &Memory) -> Result<Answer, ApiError> {
        match self {
            Self::Home { home, .. } => {
                let Memory {
                    settings_contract,
                    item_limit,
                    ..
                } = memory;
                landing_calls::home(api, settings_contract, item_limit, home).map(Answer::Rows)
            }
            Self::Library(library) => {
                landing_calls::library(api, &memory.item_limit, library).map(Answer::Rows)
            }
            Self::ForYou(for_you) => landing_calls::for_you(api, for_you).map(Answer::Rows),
            Self::Title { title, .. } | Self::Details { title, .. } => {
                memory.titles.title(api, title).map(Answer::Title)
            }
            Self::Flag { flag, .. } => title_calls::set_flag(api, flag).map(|()| Answer::Written),
            Self::Dismiss { dismissal, .. } => {
                landing_calls::dismiss(api, dismissal).map(|()| Answer::Written)
            }
        }
    }

    fn begin_write(&self, titles: &TitleMemory) -> Option<Write> {
        matches!(self, Self::Flag { .. }).then(|| titles.begin_flag())
    }

    fn outlives_the_visit(&self) -> bool {
        match self {
            Self::Home { read, .. } => !read.is_quiet,
            _ => matches!(self, Self::Flag { .. } | Self::Dismiss { .. }),
        }
    }

    #[cfg(any(test, feature = "debug-probes"))]
    fn empty_answer(&self) -> Option<Answer> {
        let is_feed = matches!(self, Self::Home { .. } | Self::Library(_) | Self::ForYou(_));
        is_feed.then(|| Answer::Rows(LandingAnswer::empty()))
    }
}
