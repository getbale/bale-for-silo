//! What the page asks the server.

use bale_core::api::{Api, ApiError};
use bale_core::request_calls::{
    self, LoadedTitle, Outcome, RequestArguments, RequestList, TitleArguments, ViewerArguments,
};
use bale_core::session_memory::Memory;
use bale_core::title_calls;

use crate::page;

pub enum Call {
    List {
        ticket: u64,
        arguments: ViewerArguments,
    },
    /// Built-in rows.
    #[cfg(any(test, feature = "debug-probes"))]
    Sample {
        ticket: u64,
    },
    /// What a card's title says, for the hero.
    Title {
        ticket: u64,
        arguments: TitleArguments,
        /// Its id in the library, where its logo comes from.
        library: Option<String>,
    },
    Cancel(RequestArguments),
    Remove(RequestArguments),
}

pub enum Answer {
    List(RequestList),
    Title(Box<LoadedTitle>),
    Written(Outcome),
}

impl page::Call for Call {
    type Answer = Answer;

    fn name(&self) -> &'static str {
        match self {
            Self::List { .. } => "the requests",
            #[cfg(any(test, feature = "debug-probes"))]
            Self::Sample { .. } => "the sample requests",
            Self::Title { .. } => "a card's title",
            Self::Cancel(_) => "a cancellation",
            Self::Remove(_) => "a removal",
        }
    }

    fn make(&self, api: Api, memory: &Memory) -> Result<Answer, ApiError> {
        let titles = &memory.titles;
        let memory = &memory.requests;
        match self {
            Self::List { arguments, .. } => {
                request_calls::list(api, memory, arguments).map(Answer::List)
            }
            #[cfg(any(test, feature = "debug-probes"))]
            Self::Sample { .. } => request_calls::sample().map(Answer::List),
            Self::Title {
                arguments, library, ..
            } => {
                let title = request_calls::title(api, memory, arguments)?;
                // One without a logo, or whose logo can't be had, has the rest all the same.
                let logo = library.as_ref().and_then(|id| {
                    let id = title_calls::TitleArguments::for_page(id.clone(), None);
                    titles.title(api, &id).ok()?.logo_url.clone()
                });
                Ok(Answer::Title(Box::new(title.loaded_title(logo))))
            }
            Self::Cancel(request) => {
                request_calls::cancel(api, memory, request).map(Answer::Written)
            }
            Self::Remove(request) => {
                request_calls::remove(api, memory, request).map(Answer::Written)
            }
        }
    }

    fn outlives_the_visit(&self) -> bool {
        matches!(self, Self::Cancel(_) | Self::Remove(_))
    }

    #[cfg(any(test, feature = "debug-probes"))]
    fn empty_answer(&self) -> Option<Answer> {
        let is_list = matches!(self, Self::List { .. });
        is_list.then(|| Answer::List(RequestList::default()))
    }
}
