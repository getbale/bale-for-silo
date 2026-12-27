//! What the Calendar asks the server.

use std::sync::Arc;

use bale_core::api::{Api, ApiError, Stop};
use bale_core::calendar_calls::{self, ArtArguments, CardArt, Month, MonthArguments, MonthFacts};
use bale_core::dotnet::is_blank;
use bale_core::http_request::Failure;
use bale_core::session_memory::Memory;

use crate::page;

/// Tells a month that was asked for from the same month asked for again.
pub type MonthId = u64;

pub enum Call {
    Month {
        id: MonthId,
        arguments: Box<MonthArguments>,
        /// Ends every month's call at once: another filter, or the page left the screen.
        stop: Arc<Stop>,
    },
    /// The art of one card of a day of the month.
    Art {
        month: MonthId,
        day: i32,
        /// The showing of the day that asked.
        showing: u64,
        arguments: Box<ArtArguments>,
    },
}

pub enum Answer {
    Month(MonthFacts, Month),
    Art(CardArt),
}

impl page::Call for Call {
    type Answer = Answer;

    fn name(&self) -> &'static str {
        match self {
            Self::Month { .. } => "a month of the calendar",
            Self::Art { .. } => "a calendar card's art",
        }
    }

    fn make(&self, api: Api, memory: &Memory) -> Result<Answer, ApiError> {
        let art = &memory.calendar_art;
        match self {
            Self::Month { arguments, .. } => {
                let read = calendar_calls::month(api, &memory.settings_contract, art, arguments);
                read.map(|(facts, month)| Answer::Month(facts, month))
            }
            Self::Art { arguments, .. } => {
                calendar_calls::art(api, art, arguments).map(Answer::Art)
            }
        }
    }

    /// Art runs to its end: the session remembers what it finds for the next visit.
    fn outlives_the_visit(&self) -> bool {
        matches!(self, Self::Art { .. })
    }

    fn stop(&self) -> Option<&Arc<Stop>> {
        match self {
            Self::Month { stop, .. } => Some(stop),
            Self::Art { .. } => None,
        }
    }
}

/// ApiResult.errorMessage: the server's own explanation, else the TV's words for the network.
pub fn error_text(error: &ApiError) -> String {
    const OWN: &str = "Failed to load calendar";
    let text = match error {
        ApiError::Refused(refusal) => {
            let detail = refusal.problem.detail.as_deref();
            detail
                .filter(|detail| !is_blank(Some(detail)))
                .unwrap_or(OWN)
        }
        ApiError::NoAnswer(Failure::Timeout) => "The server took too long to respond. Try again.",
        ApiError::NoAnswer(_) => "Network error. Check your connection.",
        ApiError::Stopped | ApiError::Unreadable | ApiError::Invalid(_) | ApiError::OtherQuery => {
            OWN
        }
    };
    text.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::failure_text::refused;

    #[test]
    fn an_error_uses_the_servers_detail_and_the_tvs_words_for_the_network() {
        let text = |title, detail| error_text(&refused(500, title, detail));
        assert_eq!(
            text(None, Some("Calendar unavailable")),
            "Calendar unavailable"
        );
        assert_eq!(text(Some("Title"), Some(" ")), "Failed to load calendar");
        assert_eq!(text(Some("Title"), None), "Failed to load calendar");
        for error in [ApiError::Unreadable, ApiError::Invalid("incomplete")] {
            assert_eq!(error_text(&error), "Failed to load calendar");
        }
        let late = error_text(&ApiError::NoAnswer(Failure::Timeout));
        assert_eq!(late, "The server took too long to respond. Try again.");
        for failure in [
            Failure::ConnectTimeout,
            Failure::HostNotFound,
            Failure::Refused,
            Failure::Unreachable,
            Failure::Tls,
            Failure::Lost,
            Failure::TooLarge,
            Failure::Other,
        ] {
            let text = error_text(&ApiError::NoAnswer(failure));
            assert_eq!(text, "Network error. Check your connection.");
        }
    }
}
