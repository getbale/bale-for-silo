//! What the page asks the server.

use bale_core::api::{Api, ApiError};
use bale_core::request_calls::{
    self, CreateArguments, FollowArguments, Followed, Outcome, RequestArguments, RequestedTitle,
    TitleArguments,
};
use bale_core::session_memory::Memory;

use crate::page;

pub enum Call {
    Title {
        ticket: u64,
        arguments: TitleArguments,
    },
    Create {
        ticket: u64,
        arguments: CreateArguments,
    },
    Cancel {
        ticket: u64,
        arguments: RequestArguments,
    },
    Follow {
        ticket: u64,
        arguments: FollowArguments,
    },
}

pub enum Answer {
    Title(Box<RequestedTitle>),
    /// To a request, or to its cancellation.
    Written(Outcome),
    Followed(Followed),
}

impl page::Call for Call {
    type Answer = Answer;

    fn name(&self) -> &'static str {
        match self {
            Self::Title { .. } => "a requested title",
            Self::Create { .. } => "a request",
            Self::Cancel { .. } => "a cancellation",
            Self::Follow { .. } => "a notification",
        }
    }

    fn make(&self, api: Api, memory: &Memory) -> Result<Answer, ApiError> {
        let memory = &memory.requests;
        match self {
            Self::Title { arguments, .. } => {
                let title = request_calls::title(api, memory, arguments)?;
                Ok(Answer::Title(Box::new(title)))
            }
            Self::Create { arguments, .. } => {
                request_calls::create(api, memory, arguments).map(Answer::Written)
            }
            Self::Cancel { arguments, .. } => {
                request_calls::cancel(api, memory, arguments).map(Answer::Written)
            }
            Self::Follow { arguments, .. } => {
                request_calls::follow(api, memory, arguments).map(Answer::Followed)
            }
        }
    }

    fn outlives_the_visit(&self) -> bool {
        !matches!(self, Self::Title { .. })
    }
}
